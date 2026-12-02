//! Three agent modes, reviewed scopes and private proposals. The common tool
//! host enforces permissions even when these controls are bypassed.
use super::{ai::History, VernonApp};
use crate::{registry::build_registry, theme};
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use vernon_agent::{
    AgentConfig, AgentEvent, AgentOutcome, ClientConfig, ModelScope, OpenAiClient, ScopedModel,
    StopReason, ToolLogEntry,
};
use vernon_agent_tools::{
    compatible_suggestions, safe_for_apply, AgentMode, Authorization, GraphToolHost, PlannedCall,
    ReviewedPlan, Scope, ToolHost,
};
use vernon_graph::Graph;

enum Line {
    User(String),
    Assistant(String),
    Tool(ToolLogEntry),
    Status { text: String, error: bool },
}
enum Msg {
    Reviewed(Result<Review, String>),
    ApplyReady(Result<Proposal, String>),
    Event(AgentEvent),
    Done {
        outcome: AgentOutcome,
        graph_json: String,
        planning: bool,
    },
}
#[derive(Clone)]
struct Review {
    mode: AgentMode,
    goal: String,
    connection: ModelScope,
    plan: ReviewedPlan,
    graph: Graph,
    work_root: Option<PathBuf>,
    path: Option<PathBuf>,
    /// D's document identity at review time; New/Open replaces it.
    identity: String,
    trusted: bool,
    planned: bool,
}
struct Proposal {
    json: String,
    review: Review,
}

pub struct AgentChat {
    url: String,
    model: String,
    /// Session-only secret: never exposed by getters, Debug or persistence.
    key: String,
    input: String,
    settings_open: bool,
    mode: AgentMode,
    lines: Vec<Line>,
    rx: Option<Receiver<Msg>>,
    cancel: Arc<AtomicBool>,
    review: Option<Review>,
    active: Option<Review>,
    proposal: Option<Proposal>,
    validated: Option<Proposal>,
    applied: Option<(String, u64)>,
    history: History,
    history_root: Option<PathBuf>,
    history_error: bool,
    protected_sources: Vec<PathBuf>,
}
impl AgentChat {
    pub fn new() -> Self {
        let c = ClientConfig::from_env();
        let key = c.api_key.unwrap_or_default();
        let url = if vernon_agent::http::parse_url(&c.base_url).is_ok()
            && (key.is_empty() || !c.base_url.contains(&key))
        {
            c.base_url
        } else {
            ClientConfig::default().base_url
        };
        let model = if !key.is_empty() && c.model.contains(&key) {
            String::new()
        } else {
            c.model
        };
        Self {
            settings_open: model.is_empty(),
            url,
            model,
            key,
            input: String::new(),
            mode: AgentMode::Conversation,
            lines: Vec::new(),
            rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            review: None,
            active: None,
            proposal: None,
            validated: None,
            applied: None,
            history: History::default(),
            history_root: None,
            history_error: false,
            protected_sources: Vec::new(),
        }
    }
    pub fn endpoint(&self) -> &str {
        if !self.key.is_empty() && self.url.contains(&self.key) {
            ""
        } else {
            &self.url
        }
    }
    pub fn model(&self) -> &str {
        if !self.key.is_empty() && self.model.contains(&self.key) {
            ""
        } else {
            &self.model
        }
    }
    pub fn set_connection(&mut self, endpoint: String, model: String) -> Result<(), String> {
        if self.running() {
            return Err("Connection changes are unavailable during a run".into());
        }
        vernon_agent::http::parse_url(&endpoint)?;
        if endpoint.len() > 2048
            || model.len() > 256
            || model.chars().any(char::is_control)
            || !self.key.is_empty() && (endpoint.contains(&self.key) || model.contains(&self.key))
        {
            return Err("Invalid connection setting".into());
        }
        self.url = endpoint;
        self.model = model;
        self.review = None;
        self.proposal = None;
        Ok(())
    }
    pub fn panel(app: &mut VernonApp, ui: &mut egui::Ui) {
        panel(app, ui);
    }
    fn running(&self) -> bool {
        self.rx.is_some()
    }
    fn line(&mut self, line: Line) {
        match &line {
            Line::User(t) => self.history.record("user", t, true),
            Line::Assistant(t) => self.history.record("assistant", t, true),
            Line::Tool(t) => self.history.record("tool", &t.name, t.ok),
            Line::Status { error, .. } => self.history.record("status", "", !*error),
        }
        self.lines.push(line);
        if self.lines.len() > 400 {
            self.lines.drain(..self.lines.len() - 400);
        }
        if let Some(root) = &self.history_root {
            self.history_error = self.history.save(root, &self.protected_sources).is_err();
        }
    }
    fn status(&mut self, text: impl Into<String>, error: bool) {
        self.line(Line::Status {
            text: text.into(),
            error,
        });
    }
    fn sync_history(&mut self, root: Option<PathBuf>) {
        if self.running() || self.history_root == root {
            return;
        }
        self.history_root = root;
        self.lines.clear();
        self.review = None;
        self.proposal = None;
        self.applied = None;
        if let Some(root) = &self.history_root {
            match History::load(root) {
                Ok(history) => {
                    self.lines = history
                        .summaries()
                        .into_iter()
                        .map(|text| Line::Status { text, error: false })
                        .collect();
                    self.history = history;
                    self.history_error = false;
                }
                Err(_) => {
                    self.history = History::default();
                    self.history_error = true;
                }
            }
        } else {
            self.history = History::default();
        }
    }
    fn prepare_review(
        &mut self,
        graph: Graph,
        revision: u64,
        assets: Vec<String>,
        path: Option<PathBuf>,
        identity: String,
        trusted: bool,
    ) {
        let goal = self.input.trim().to_string();
        let mode = self.mode;
        let connection = ModelScope {
            endpoint: self.url.clone(),
            model: self.model.clone(),
            max_calls: 12,
            max_request_chars: 1_048_576,
            max_elapsed_ms: 60_000,
        };
        self.review = None;
        self.proposal = None;
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let mut scope = Scope::graph_edits(assets);
            scope.max_nodes = if mode == AgentMode::Conversation {
                256
            } else {
                64
            };
            let snapshot = if mode == AgentMode::Conversation {
                scope.assets.clear();
                scope.max_new_nodes = 0;
                ReviewedPlan::metadata_snapshot(&graph, revision, scope)
            } else {
                ReviewedPlan::capture(&graph, &build_registry(), revision, scope, Vec::new())
            };
            let result = snapshot.and_then(|plan| {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Review cancelled".into());
                }
                Ok(Review {
                    mode,
                    goal,
                    connection,
                    plan,
                    work_root: graph.work_root.clone(),
                    graph,
                    path,
                    identity,
                    trusted,
                    planned: false,
                })
            });
            let _ = tx.send(Msg::Reviewed(result));
        });
    }
    fn validate_apply(&mut self, proposal: Proposal) {
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let reg = build_registry();
            let result = proposal
                .review
                .plan
                .matches_base(
                    &proposal.review.graph,
                    &reg,
                    proposal.review.plan.base_revision(),
                )
                .and_then(|()| {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Apply cancelled".into());
                    }
                    Ok(proposal)
                });
            let _ = tx.send(Msg::ApplyReady(result));
        });
    }
    fn start(&mut self, review: Review) {
        let planning = review.mode == AgentMode::Copilot && !review.planned;
        self.line(Line::User(review.goal.clone()));
        self.proposal = None;
        self.applied = None;
        self.active = Some(review.clone());
        self.review = None;
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let key = self.key.clone();
        std::thread::spawn(move || {
            // Each run owns a fresh work directory. Source resolution remains
            // that of the reviewed graph; no shared temporary output root.
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let root = review
                .work_root
                .clone()
                .unwrap_or_else(|| std::env::temp_dir().join("vernon-agent"));
            let work_dir = root.join(format!("agent-run-{}-{nonce}", std::process::id()));
            let mut host =
                GraphToolHost::with_graph(build_registry(), review.graph.clone(), work_dir);
            let auth = match review.mode {
                AgentMode::Copilot if review.planned => Authorization::copilot(review.plan.clone()),
                AgentMode::BoundedAgent => Authorization::bounded_review(review.plan.clone()),
                _ => Authorization::conversation(),
            };
            let mut log = Vec::new();
            let outcome = match host.authorize(auth) {
                Err(e) => AgentOutcome {
                    final_text: String::new(),
                    steps: 0,
                    log,
                    stop: StopReason::ModelError(e),
                },
                Ok(()) if review.mode == AgentMode::Copilot && review.planned => {
                    let mut stop = StopReason::Done;
                    for call in review.plan.calls() {
                        if cancel.load(Ordering::Relaxed) {
                            stop = StopReason::Cancelled;
                            break;
                        }
                        let result = host.call(&call.tool, call.arguments.clone());
                        let entry = ToolLogEntry {
                            name: call.tool.clone(),
                            args: vernon_agent::agent::clip(&call.arguments.to_string(), 120),
                            ok: result.is_ok(),
                            summary: vernon_agent::agent::clip(
                                &match &result {
                                    Ok(v) => v.to_string(),
                                    Err(e) => e.clone(),
                                },
                                160,
                            ),
                        };
                        let _ = tx.send(Msg::Event(AgentEvent::Tool(entry.clone())));
                        log.push(entry);
                        if result.is_err() {
                            stop = StopReason::Stuck;
                            break;
                        }
                    }
                    AgentOutcome {final_text:"Reviewed graph edits finished; no node execution or validation was performed.".into(),steps:log.len(),log,stop}
                }
                Ok(()) => {
                    let config = ClientConfig {
                        base_url: review.connection.endpoint.clone(),
                        model: review.connection.model.clone(),
                        api_key: Some(key).filter(|s| !s.is_empty()),
                        timeout: std::time::Duration::from_secs(30),
                    };
                    match ScopedModel::new(OpenAiClient::new(config), review.connection.clone()) {
                        Err(e) => AgentOutcome {
                            final_text: String::new(),
                            steps: 0,
                            log,
                            stop: StopReason::ModelError(e),
                        },
                        Ok(mut model) => {
                            let goal = if planning {
                                format!("Propose graph edits only. Inspect metadata with read tools if necessary, then return ONLY a JSON array of objects {{\"tool\":\"add_node\",\"arguments\":{{...}}}}. Do not call mutation tools. Available execution tools after review: {}. Existing editable assets: {}. Every new node must have an explicit unique name. No cook, report, measurement, file, process, action or node-network effects are authorized. Goal: {}",review.plan.scope().tools.iter().cloned().collect::<Vec<_>>().join(", "),review.plan.scope().assets.iter().cloned().collect::<Vec<_>>().join(", "),review.goal)
                            } else {
                                review.goal.clone()
                            };
                            let cfg = AgentConfig {
                                max_steps: 12,
                                system_prompt: vernon_agent::load_system_prompt(
                                    std::env::current_dir().ok().as_deref(),
                                ),
                                ..Default::default()
                            };
                            vernon_agent::run_agent(
                                &mut model,
                                &mut host,
                                &goal,
                                &cfg,
                                &cancel,
                                &mut |event| {
                                    let _ = tx.send(Msg::Event(event));
                                },
                            )
                        }
                    }
                }
            };
            let _ = tx.send(Msg::Done {
                outcome,
                graph_json: host.graph().to_json(),
                planning,
            });
        });
    }
    fn poll(&mut self) {
        loop {
            let Some(rx) = &self.rx else { return };
            match rx.try_recv() {
                Ok(Msg::Reviewed(result)) => {
                    self.rx = None;
                    match result {
                        Ok(review) => {
                            self.review = Some(review);
                            self.status(
                                "Source review ready; no model request has been sent.",
                                false,
                            );
                        }
                        Err(error) => self.status(error, true),
                    }
                }
                Ok(Msg::ApplyReady(result)) => {
                    self.rx = None;
                    match result {
                        Ok(proposal) => self.validated = Some(proposal),
                        Err(error) => self.status(error, true),
                    }
                }
                Ok(Msg::Event(AgentEvent::Assistant(text))) => self.line(Line::Assistant(text)),
                Ok(Msg::Event(AgentEvent::Tool(tool))) => self.line(Line::Tool(tool)),
                Ok(Msg::Done {
                    outcome,
                    graph_json,
                    planning,
                }) => {
                    self.rx = None;
                    let Some(mut review) = self.active.take() else {
                        return;
                    };
                    match &outcome.stop {
                        StopReason::Done=>self.status(format!("Finished: {} model/plan steps, {} tool calls. Node validation was not performed.",outcome.steps,outcome.log.len()),false),
                        StopReason::Cancelled=>self.status("Cancellation confirmed between calls. Any partial graph remains a proposal.",true),
                        StopReason::StepLimit=>self.status("Step budget reached. Any partial graph remains a proposal.",true),
                        StopReason::Stuck=>self.status("Stopped after refused, failed or repeated calls. Inspect the log.",true),
                        StopReason::ModelError(error)=>self.status(format!("Request stopped: {error}"),true),
                    }
                    if planning && outcome.stop == StopReason::Done {
                        let text = outcome
                            .final_text
                            .trim()
                            .trim_start_matches("```json")
                            .trim_start_matches("```")
                            .trim_end_matches("```")
                            .trim();
                        let calls = serde_json::from_str::<Vec<PlannedCall>>(text).map_err(|_| {
                            "The reply was not a valid typed call array; revise the request"
                                .to_string()
                        });
                        match calls.and_then(|calls| review.plan.with_calls(calls)) {
                            Ok(plan) => {
                                review.plan = plan;
                                review.planned = true;
                                self.review = Some(review);
                                self.status(
                                    "Plan ready for review. Run executes only these exact calls.",
                                    false,
                                );
                            }
                            Err(error) => self.status(error, true),
                        }
                    } else if review.mode != AgentMode::Conversation
                        && graph_json != review.plan.base_json()
                    {
                        self.proposal = Some(Proposal {
                            json: graph_json,
                            review,
                        });
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.active = None;
                    self.status("Worker disconnected; no result was applied.", true);
                    return;
                }
            }
        }
    }
}

fn update_protected_sources(app: &mut VernonApp) {
    let mut protected = app.agent.protected_sources.clone();
    for node in app.st.graph.nodes.values() {
        let Some(info) = app.st.registry.info(&node.type_id) else {
            continue;
        };
        for spec in &info.params {
            if !matches!(spec.kind, vernon_graph::ParamKind::Path { save: false, .. }) {
                continue;
            }
            if let Some(vernon_graph::ParamValue::Str(path)) = node.params.get(&spec.name) {
                if !path.is_empty() {
                    protected.push(PathBuf::from(app.st.graph.resolve_path(path, false)));
                }
            }
        }
    }
    protected.sort();
    protected.dedup();
    app.agent.protected_sources = protected;
}
pub fn show(app: &mut VernonApp, ctx: &egui::Context) {
    update_protected_sources(app);
    app.agent.poll();
    if app.agent.running() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    if !app.show.agent {
        return;
    }
    egui::SidePanel::right("agent_chat")
        .resizable(true)
        .default_width(340.0)
        .width_range(280.0..=640.0)
        .show(ctx, |ui| AgentChat::panel(app, ui));
}
pub fn panel(app: &mut VernonApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .id_salt("agent_panel_content")
        .show(ui, |ui| panel_content(app, ui));
}
fn panel_content(app: &mut VernonApp, ui: &mut egui::Ui) {
    update_protected_sources(app);
    app.agent.poll();
    app.agent.sync_history(app.st.graph.work_root.clone());
    if let Some(proposal) = app.agent.validated.take() {
        let valid = base_current(app, &proposal.review)
            .and_then(|()| {
                Graph::from_json(&proposal.json).map_err(|_| "Proposal unreadable".to_string())
            })
            .and_then(|graph| safe_for_apply(&graph, &app.st.registry));
        if let Err(error) = valid {
            app.agent.status(error, true);
        } else if app.st.graph.held.is_empty() {
            match promote_validated_proposal(&mut app.st, &proposal) {
                Ok(()) => {
                    app.agent.applied = Some((app.st.graph.to_json(), app.st.document_revision()));
                    app.agent.status(
                        "Graph applied as one undo step. Node validation was not performed.",
                        false,
                    );
                }
                Err(error) => app.agent.status(error, true),
            }
        } else {
            app.agent
                .status("Apply refused: node holds changed during review", true);
        }
    }
    if app.agent.running() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("AI assistant").strong());
        if ui.small_button("Settings").clicked() {
            app.agent.settings_open = !app.agent.settings_open;
        }
    });
    if app.agent.settings_open {
        settings(&mut app.agent, ui);
    }
    let before = app.agent.mode;
    ui.add_enabled_ui(!app.agent.running(), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (AgentMode::Conversation, "Conversation"),
                (AgentMode::Copilot, "Copilot"),
                (AgentMode::BoundedAgent, "Bounded agent"),
            ] {
                ui.selectable_value(&mut app.agent.mode, mode, label);
            }
        });
    });
    if app.agent.mode != before {
        app.agent.review = None;
        app.agent.proposal = None;
    }
    ui.label(
        RichText::new(match app.agent.mode {
            AgentMode::Conversation => "Metadata inspection only. No graph edits or execution.",
            AgentMode::Copilot => "Review exact calls, parameters and base scene before Run.",
            AgentMode::BoundedAgent => {
                "Graph edits within reviewed assets, tools and budgets; private copy."
            }
        })
        .small()
        .color(theme::TEXT_DIM),
    );
    ui.label(RichText::new("Apply supports only the audited native geometry set (64 nodes; integer parameters at most 128). Imported scenes and full pipelines cannot be applied through AI; their manual tools remain available. Source review is limited to regular files of 16 MiB each / 64 MiB total; directories are unavailable.").small().color(theme::TEXT_DIM));
    ui.label(RichText::new("Node cooking, files, processes and node network access are unavailable until their effects can be enforced. Use manual document tools for those operations.").small().color(theme::WARN));
    if let Some(selected) = app.st.current_entry().or_else(|| app.st.primary()) {
        let suggestions = compatible_suggestions(&app.st.registry, &app.st.graph, selected);
        if !suggestions.is_empty() {
            egui::CollapsingHeader::new("Compatible operations for selection").show(ui, |ui| {
                for id in suggestions.iter().take(12) {
                    if ui.small_button(id).clicked() {
                        app.agent.input = format!(
                            "Propose adding {id} after the selected node {}",
                            app.st.name(selected)
                        );
                        app.agent.review = None;
                    }
                }
            });
        }
    }
    input_area(app, ui);
    ui.separator();
    ui.label(RichText::new("Saved history contains activity only. Message text, arguments, results, URLs and scene snapshots stay in memory.").small().color(theme::TEXT_DIM));
    if app.agent.history_error {
        ui.label(
            RichText::new("Activity history unavailable; current session remains in memory.")
                .small()
                .color(theme::WARN),
        );
    }
    egui::ScrollArea::vertical()
        .max_height(ui.available_height().max(120.0))
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for line in &app.agent.lines {
                draw_line(ui, line);
            }
        });
}
fn settings(agent: &mut AgentChat, ui: &mut egui::Ui) {
    let mut endpoint = agent.endpoint().to_string();
    let mut model = agent.model().to_string();
    ui.add_enabled_ui(!agent.running(), |ui| {
        ui.label("Endpoint");
        let a = ui.text_edit_singleline(&mut endpoint).changed();
        ui.label("Model");
        let b = ui.text_edit_singleline(&mut model).changed();
        if a || b {
            if let Err(error) = agent.set_connection(endpoint, model) {
                ui.colored_label(theme::WARN, error);
            }
        }
        ui.label("Session key");
        ui.add(egui::TextEdit::singleline(&mut agent.key).password(true));
    });
    ui.label(RichText::new("Review the exact destination before sending. A local gateway may forward scene metadata. The key is kept only in memory.").small().color(theme::TEXT_DIM));
}
fn base_current(app: &VernonApp, review: &Review) -> Result<(), String> {
    review_current(&app.st, review)
}
fn review_current(st: &crate::state::AppState, review: &Review) -> Result<(), String> {
    if st.path != review.path
        || st.document_identity() != review.identity
        || st.graph.work_root != review.work_root
        || st.trusted != review.trusted
    {
        return Err("Scene identity or trust changed; create a new review".into());
    }
    review.plan.matches_document(&st.graph, st.document_revision())
}
/// Source identity has already been audited on the worker. The final document
/// comparison and one-step promotion happen together on the UI thread.
fn promote_validated_proposal(
    st: &mut crate::state::AppState,
    proposal: &Proposal,
) -> Result<(), String> {
    review_current(st, &proposal.review)?;
    let graph = Graph::from_json(&proposal.json).map_err(|_| "Proposal unreadable")?;
    safe_for_apply(&graph, &st.registry)?;
    if !st.graph.held.is_empty() {
        return Err("Apply refused while nodes are held".into());
    }
    // D's guarded apply: rechecks revision and base graph, refuses enabled
    // external actions, and promotes as one undo step.
    let base_revision = st.document_revision();
    st.apply_agent_proposal(base_revision, &proposal.review.graph.to_json(), &proposal.json)
}
fn input_area(app: &mut VernonApp, ui: &mut egui::Ui) {
    let running = app.agent.running();
    let edit = ui.add_enabled(
        !running,
        egui::TextEdit::multiline(&mut app.agent.input)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text("Describe the goal"),
    );
    if edit.changed() {
        app.agent.review = None;
    }
    let preview_shortcut =
        edit.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
    let ready =
        !running && !app.agent.input.trim().is_empty() && !app.agent.model.trim().is_empty();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(ready, egui::Button::new("Preview request"))
            .clicked()
            || preview_shortcut && ready
        {
            let selected = app
                .st
                .selection
                .iter()
                .filter_map(|id| app.st.graph.nodes.get(id).map(|n| n.name.clone()))
                .collect();
            app.agent.prepare_review(
                app.st.graph.clone(),
                app.st.document_revision(),
                selected,
                app.st.path.clone(),
                app.st.document_identity().to_owned(),
                app.st.trusted,
            );
        }
        if ui
            .add_enabled(running, egui::Button::new("Cancel"))
            .clicked()
        {
            app.agent.cancel.store(true, Ordering::Relaxed);
            app.agent.status(
                "Cancellation requested; waiting for the active call to return.",
                false,
            );
        }
    });
    if let Some(review) = app.agent.review.clone() {
        ui.group(|ui| {
            ui.label(RichText::new("Review before sending / running").strong());
            ui.label(format!("Destination: {}\nModel: {}\nBase edit revision: {}",review.connection.endpoint,review.connection.model,review.plan.base_revision()));
            ui.label(format!("Immutable plan: {} (native graph editor)",review.plan.id()));
            ui.label(format!("Context: {} graph nodes (typed numeric/choice parameters and wiring; free text, paths and credentials withheld), registry metadata. Editable existing assets: {}",review.graph.nodes.len(),if review.plan.scope().assets.is_empty(){"none".into()}else{review.plan.scope().assets.iter().cloned().collect::<Vec<_>>().join(", ")}));
            ui.label(format!("Bounds: {} tool calls, {} new nodes, {} total nodes, {} bytes/call, 60 seconds; 12 model calls, 1,048,576 aggregate request characters.",review.plan.scope().max_calls,review.plan.scope().max_new_nodes,review.plan.scope().max_nodes,review.plan.scope().max_argument_bytes));
            ui.label(format!("Tools: {}",if review.mode==AgentMode::Conversation||review.mode==AgentMode::Copilot&&!review.planned {"list_nodes, describe_node, get_graph".into()}else{review.plan.scope().tools.iter().cloned().collect::<Vec<_>>().join(", ")}));
            ui.label("Node read/write paths: none. External programs: none. Node network destinations: none. Apply requires a separate unchanged-base check; Undo restores graph memory only.");
            ui.label(format!("Goal: {}",review.goal));
            if review.planned {egui::ScrollArea::vertical().max_height(160.0).show(ui,|ui| {for (i,call) in review.plan.calls().iter().enumerate() {ui.monospace(format!("{}. {} {}",i+1,call.tool,call.arguments));
                if call.tool=="set_param" {
                    if let (Some(name),Some(parameter))=(call.arguments["node"].as_str(),call.arguments["param"].as_str()) {
                        if let Some(node)=review.graph.find(name).and_then(|id|review.graph.nodes.get(&id)) {
                            let unit=app.st.registry.info(&node.type_id).and_then(|info|info.params.iter().find(|spec|spec.name==parameter)).and_then(|spec|spec.unit.as_deref()).unwrap_or("");
                            ui.label(format!("Before: {:?}; after: {} {}",node.params.get(parameter),call.arguments["value"],unit));
                        }
                    }
                }}});}
            let current=base_current(app,&review);
            if let Err(error)=&current {ui.colored_label(theme::WARN,error);}
            let label=match review.mode {AgentMode::Conversation=>"Send reviewed request",AgentMode::Copilot if !review.planned=>"Generate plan",_=>"Run reviewed scope"};
            if ui.add_enabled(!running&&current.is_ok(),egui::Button::new(label)).clicked() {app.agent.start(review);}
        });
    }
    if let Some(proposal) = &app.agent.proposal {
        let current = base_current(app, &proposal.review)
            .and_then(|()| {
                Graph::from_json(&proposal.json).map_err(|_| "Proposal is unreadable".to_string())
            })
            .and_then(|graph| safe_for_apply(&graph, &app.st.registry));
        if !app.st.graph.held.is_empty() {
            ui.colored_label(
                theme::WARN,
                "Apply unavailable while scene nodes are held. Review the document trust state.",
            );
        }
        if let Err(error) = &current {
            ui.colored_label(theme::WARN, error);
        }
        if ui
            .add_enabled(
                !running && current.is_ok() && app.st.graph.held.is_empty(),
                egui::Button::new("Apply graph as one undo step"),
            )
            .clicked()
        {
            if let Some(proposal) = app.agent.proposal.take() {
                app.agent.validate_apply(proposal);
            }
        }
    }
    if let Some((json, revision)) = &app.agent.applied {
        let unchanged = app.st.graph.to_json() == *json && app.st.document_revision() == *revision;
        if ui
            .add_enabled(unchanged, egui::Button::new("Undo applied graph"))
            .on_hover_text("After later edits, use the document Undo history")
            .clicked()
        {
            app.st.undo();
            app.agent.applied = None;
        }
    }
}
fn draw_line(ui: &mut egui::Ui, line: &Line) {
    match line {
        Line::User(text) => {
            ui.label(RichText::new(format!("You: {text}")).color(theme::ACCENT));
        }
        Line::Assistant(text) => {
            ui.label(text);
        }
        Line::Tool(tool) => {
            ui.label(
                RichText::new(format!(
                    "{} {} {}",
                    if tool.ok { "ok" } else { "error" },
                    tool.name,
                    tool.args
                ))
                .monospace()
                .small()
                .color(if tool.ok {
                    theme::PASS
                } else {
                    theme::FAIL_TEXT
                }),
            )
            .on_hover_text(&tool.summary);
        }
        Line::Status { text, error } => {
            ui.label(RichText::new(text).small().color(if *error {
                theme::WARN
            } else {
                theme::TEXT_DIM
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vernon_graph::ParamValue;
    fn review(st: &crate::state::AppState) -> Review {
        Review {
            mode: AgentMode::Copilot,
            goal: "fixture".into(),
            connection: ModelScope {
                endpoint: "http://localhost:1/v1".into(),
                model: "fixture".into(),
                max_calls: 1,
                max_request_chars: 1000,
                max_elapsed_ms: 1000,
            },
            plan: ReviewedPlan::capture(
                &st.graph,
                &st.registry,
                st.document_revision(),
                Scope::graph_edits(st.graph.nodes.values().map(|n| n.name.clone())),
                Vec::new(),
            )
            .unwrap(),
            graph: st.graph.clone(),
            work_root: st.graph.work_root.clone(),
            path: st.path.clone(),
            identity: st.document_identity().to_owned(),
            trusted: st.trusted,
            planned: true,
        }
    }
    #[test]
    fn proposal_promotion_is_one_undo_step_and_stale_aba_is_refused() {
        let mut st = crate::state::AppState::new(build_registry());
        let id = st.create("geo.box").unwrap();
        let before = st.graph.to_json();
        let base = review(&st);
        let mut changed = st.graph.clone();
        changed
            .set_param(
                id,
                "size",
                ParamValue::Vec3(vernon_core::DVec3::splat(22.0)),
            )
            .unwrap();
        let proposal = Proposal {
            json: changed.to_json(),
            review: base.clone(),
        };
        promote_validated_proposal(&mut st, &proposal).unwrap();
        assert_eq!(st.graph.to_json(), changed.to_json());
        assert!(st.undo());
        assert_eq!(st.graph.to_json(), before);
        assert!(promote_validated_proposal(&mut st, &proposal).is_err());
        assert_eq!(st.graph.to_json(), before);
    }
    #[test]
    fn settings_do_not_expose_key_and_running_changes_are_refused() {
        let mut agent = AgentChat::new();
        agent.key = "private-session-key".into();
        for endpoint in [
            "http://user:password@localhost/v1",
            "http://localhost/v1?key=secret",
            "http://localhost/v1#secret",
        ] {
            assert!(agent
                .set_connection(endpoint.into(), "fixture".into())
                .is_err());
        }
        assert!(agent
            .set_connection("http://localhost/v1".into(), "private-session-key".into())
            .is_err());
        agent
            .set_connection("http://localhost:1/v1".into(), "fixture".into())
            .unwrap();
        assert_eq!(agent.endpoint(), "http://localhost:1/v1");
        assert_eq!(agent.model(), "fixture");
        agent.key = "fixture".into();
        assert_eq!(agent.model(), "");
        agent.key = "private-session-key".into();
        let (_tx, rx) = channel();
        agent.rx = Some(rx);
        assert!(agent
            .set_connection("http://localhost:2/v1".into(), "other".into())
            .is_err());
    }
    #[test]
    fn source_validation_is_not_performed_by_frame_base_check() {
        let mut st = crate::state::AppState::new(build_registry());
        st.create("geo.box").unwrap();
        let base = review(&st);
        assert!(review_current(&st, &base).is_ok());
        st.trusted = !st.trusted;
        assert!(review_current(&st, &base).is_err());
    }
}
