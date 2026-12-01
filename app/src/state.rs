//! Document state without any GUI: graph, registry, selection, undo (graph
//! JSON snapshots), cook results and the `.vrn` file.
//!
//! An *object* is a node that no other node consumes; its modifier stack is
//! [`Graph::stack`], the chain feeding it through input 0.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use vernon_core::{Geometry, Report};
use vernon_graph::{CookResult, Data, DataKind, Graph, NodeId, NodeTypeInfo, ParamKind, ParamValue, Registry};

#[path = "ops/mod.rs"]
pub mod ops;

pub const UNDO_LIMIT: usize = 200;
const SCHEMA_VERSION: u32 = 1;

/// Per-scene display data saved next to the graph in the `.vrn` file under
/// the key `ui` (the graph loader ignores unknown keys).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneUi {
    pub schema_version: u32,
    pub colors: BTreeMap<NodeId, [u8; 3]>,
    pub hidden: BTreeSet<NodeId>,
    /// Objects that cannot be picked or transformed in the viewports.
    pub locked: BTreeSet<NodeId>,
    /// Preserve Stack Position: the last highlighted entry per stack,
    /// keyed by the stack's base node.
    pub stack_positions: BTreeMap<NodeId, NodeId>,
    /// Originals remain protected after their reader node is removed.
    pub protected_sources: BTreeSet<PathBuf>,
}

/// Length of the recently used modifier list (spec 2.7).
pub const RECENT_MODIFIERS: usize = 20;

#[derive(Debug, Clone)]
pub enum NodeResult {
    Ok(Vec<Data>),
    Err(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub error: bool,
    pub text: String,
}

const PALETTE: [[u8; 3]; 8] = [
    [0x8F, 0xB8, 0xDE],
    [0xE0, 0xA4, 0x58],
    [0x9C, 0xCC, 0x7A],
    [0xD9, 0x86, 0xA8],
    [0x7E, 0xD0, 0xC4],
    [0xC9, 0xB3, 0x7C],
    [0xA9, 0x9B, 0xE0],
    [0xD0, 0xD0, 0xD0],
];

/// What a background cook is doing, shared with its thread.
#[derive(Debug, Clone, Default)]
pub struct CookProgress {
    /// Nodes entered so far (cache hits are not counted; not completions).
    pub cooked: usize,
    /// The node being cooked now.
    pub current: Option<String>,
}

/// Cook state for the status bar.
#[derive(Debug, Clone, Default)]
pub struct CookStatus {
    pub busy: bool,
    /// The results shown are older than the scene.
    pub stale: bool,
    /// The user stopped the cook; nothing restarts it until the next edit.
    pub stopped: bool,
    pub progress: CookProgress,
    pub seconds: f64,
}

type CookOutput = (Graph, Vec<(NodeId, CookResult<Vec<Data>>)>);

/// A cook running on its own thread over a copy of the graph.
struct CookJob {
    document_identity: String,
    run_id: String,
    events: std::sync::mpsc::Receiver<(NodeId, usize)>,
    revision: u64,
    epoch: u64,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<CookProgress>>,
    started: Instant,
    handle: std::thread::JoinHandle<CookOutput>,
}

/// Folder of a scene file, made absolute: relative file parameters of the
/// scene resolve against it.
pub fn scene_dir(path: &Path) -> Option<PathBuf> {
    std::path::absolute(path).ok()?.parent().map(Path::to_path_buf)
}

/// Scratch folder of a saved scene: `<file>.work` next to it.
pub fn scene_work_root(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "scene".into());
    path.with_file_name(format!("{name}.work"))
}

/// Scratch folder of an unsaved scene, unique per scene and process.
fn untitled_work_root() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join("vernon").join(format!("untitled-{}-{n}", std::process::id()))
}

pub struct AppState {
    pub operations: ops::Queue,
    pub operations_error: Option<String>,
    pub show_jobs: bool,
    document_identity: String,
    queue_relocation: Option<PathBuf>,
    /// Consumed one-shot requests cannot be resurrected by graph history.
    consumed_actions: HashSet<(NodeId, String)>,
    pub registry: Registry,
    pub graph: Graph,
    /// Selected nodes in click order; the last one is the primary.
    pub selection: Vec<NodeId>,
    /// Highlighted entry of the primary's modifier stack.
    pub stack_entry: Option<NodeId>,
    /// Show the whole stack (on) or only up to the highlighted entry (off).
    pub show_end_result: bool,
    pub scene: SceneUi,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    undo: Vec<String>,
    redo: Vec<String>,
    last_checkpoint: Option<(String, f64)>,
    /// True inside [`State::as_one_undo_step`]: nested edits add no entries.
    undo_grouped: bool,
    pub results: HashMap<NodeId, NodeResult>,
    revision: u64,
    /// Count of scene edits (parameter, wiring, node changes); unlike
    /// `revision` it does not move when a held-back write or a changed input
    /// file triggers a cook.
    edits: u64,
    cooked_revision: u64,
    pub log: Vec<LogLine>,
    /// Copy of the registry for cook threads.
    shared_registry: Arc<Registry>,
    job: Option<CookJob>,
    /// Bumped when every cached result is dropped, so a cook that was
    /// already running cannot bring them back.
    cache_epoch: u64,
    /// The revision whose cook the user stopped.
    stopped_revision: Option<u64>,
    /// False for a scene read from a file until the user trusts it: its
    /// actions (external programs, uploads) are refused and nodes writing
    /// files at paths the scene chose are held.
    pub trusted: bool,
    /// Ask the user whether to trust the scene.
    pub trust_prompt: bool,
    /// When a parameter was last changed by a drag or a keystroke. While
    /// edits keep coming (see [`EDIT_SETTLE`]), nodes that write files keep
    /// their last result instead of writing on every change.
    last_edit: Option<Instant>,
    /// A cook held writer nodes back; cook again once the edit settles.
    writes_pending: bool,
    /// Size and time stamps of the files the scene reads, and when they
    /// were last looked at: a changed file cooks its readers again.
    files_stamp: u64,
    files_checked: Option<Instant>,
    /// Re-selecting an object returns to its last highlighted stack entry.
    pub preserve_stack: bool,
    /// Modifier types added most recently, newest first.
    pub recent_modifiers: Vec<String>,
    /// When each node last produced a new result (this session).
    pub last_run: HashMap<NodeId, std::time::SystemTime>,
}

/// How long after the last parameter edit file writes stay deferred.
pub const EDIT_SETTLE: std::time::Duration = std::time::Duration::from_millis(400);

/// How often the files a scene reads are checked for changes.
const FILES_POLL: std::time::Duration = std::time::Duration::from_secs(1);

impl AppState {
    pub fn new(registry: Registry) -> Self {
        let mut graph = Graph::new();
        graph.work_root = Some(untitled_work_root());
        let document_identity = graph.work_root.as_ref().unwrap().to_string_lossy().into_owned();
        Self {
            operations: ops::Queue::default(),
            operations_error: None,
            show_jobs: false,
            document_identity,
            queue_relocation: None,
            consumed_actions: HashSet::new(),
            shared_registry: Arc::new(registry.clone()),
            registry,
            graph,
            selection: Vec::new(),
            stack_entry: None,
            show_end_result: true,
            scene: SceneUi {
                schema_version: SCHEMA_VERSION,
                ..Default::default()
            },
            path: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last_checkpoint: None,
            undo_grouped: false,
            results: HashMap::new(),
            revision: 1,
            edits: 0,
            cooked_revision: 0,
            log: Vec::new(),
            job: None,
            cache_epoch: 0,
            stopped_revision: None,
            trusted: true,
            trust_prompt: false,
            last_edit: None,
            writes_pending: false,
            files_stamp: 0,
            files_checked: None,
            preserve_stack: true,
            recent_modifiers: Vec::new(),
            last_run: HashMap::new(),
        }
    }

    pub(crate) fn touch(&mut self) {
        self.revision += 1;
        self.edits += 1;
        self.dirty = true;
    }

    /// Monotonic document revision, including same-content undo/new/open.
    pub fn document_revision(&self) -> u64 {
        self.revision
    }

    /// New/Open replaces the identity even when the new graph is identical.
    pub fn document_identity(&self) -> &str {
        &self.document_identity
    }

    /// Atomic promotion adapter. Callers still enforce their reviewed effects
    /// and asset scope. This check rejects stale proposals and enabled actions.
    pub fn apply_agent_proposal(&mut self, base_revision: u64, base_json: &str, proposed: &str) -> Result<(), String> {
        if self.document_revision() != base_revision || self.graph.to_json() != base_json {
            return Err("proposal is stale; review it against the current document".into());
        }
        let mut graph = Graph::from_json(proposed).map_err(|e| e.to_string())?;
        for node in graph.nodes.values() {
            let info = self.registry.info(&node.type_id).ok_or("proposal contains an unknown node type")?;
            if info.params.iter().any(|spec| spec.action && matches!(node.params.get(&spec.name), Some(ParamValue::Bool(true)))) {
                return Err("proposal contains an enabled external action; review and start it explicitly".into());
            }
        }
        graph.work_root = self.graph.work_root.clone();
        graph.scene_dir = self.graph.scene_dir.clone();
        graph.held = self.graph.held.clone();
        graph.held.retain(|id, _| graph.nodes.contains_key(id));
        self.checkpoint();
        self.graph = graph;
        self.last_checkpoint = None;
        self.prune();
        self.touch();
        Ok(())
    }

    /// Configure an existing program group without replaying pending Run
    /// switches. Settings uses one undo step and never cooks or probes here.
    #[allow(dead_code)] // F wires this adapter after the isolated branches merge.
    pub fn configure_tool_path(&mut self, tool: &str, path: &str) -> Result<usize, String> {
        if self.cook_status().is_some_and(|status| status.busy) {
            return Err("wait for the cook worker to stop before changing a program path".into());
        }
        let targets = self.external_tools().into_iter().find(|group| group.tool == tool)
            .ok_or("this program has no configurable node path in the current scene")?.nodes;
        let mut actions = Vec::new();
        for (id, _, _) in &targets {
            let Some(info) = self.info(*id) else { continue; };
            for spec in &info.params {
                if spec.action && matches!(self.graph.nodes[id].params.get(&spec.name), Some(ParamValue::Bool(true))) {
                    actions.push((*id, spec.name.clone()));
                }
            }
        }
        if actions.is_empty() && targets.iter().all(|(_, _, current)| current == path) { return Ok(0); }
        Ok(self.as_one_undo_step(|state| {
            for (id, name) in actions { state.set_param_silent(id, &name, ParamValue::Bool(false)); }
            state.set_tool_path(tool, path)
        }))
    }

    /// Number of scene edits so far (see the `edits` field).
    pub fn edit_count(&self) -> u64 {
        self.edits
    }

    /// True when the last cook is current and nothing is cooking.
    pub fn cooked(&self) -> bool {
        self.job.is_none() && self.cooked_revision == self.revision
    }

    pub fn info_text(&mut self, text: impl Into<String>) {
        self.push_log(false, text.into());
    }

    pub fn error_text(&mut self, text: impl Into<String>) {
        self.push_log(true, text.into());
    }

    fn push_log(&mut self, error: bool, text: String) {
        self.log.push(LogLine { error, text });
        if self.log.len() > 500 {
            self.log.drain(..100);
        }
    }

    // ------------------------------------------------------------ undo

    /// Save the current graph so the next change can be undone.
    pub fn checkpoint(&mut self) {
        if self.undo_grouped {
            return;
        }
        self.undo.push(self.graph.to_json());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last_checkpoint = None;
    }

    /// Run `edit` as a single undo step: one checkpoint of the state before
    /// it, and none from the edits inside (a drag that adds a transform to
    /// each selected object is one step, not one per object plus one more).
    pub fn as_one_undo_step<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> R {
        self.checkpoint();
        let outer = std::mem::replace(&mut self.undo_grouped, true);
        let r = edit(self);
        self.undo_grouped = outer;
        r
    }

    /// Like [`checkpoint`](Self::checkpoint) but merges repeated edits of the
    /// same `key` (a dragged spinner) within 1.5 s into one undo step.
    pub fn checkpoint_coalesced(&mut self, key: &str, now: f64) {
        if let Some((k, t)) = &mut self.last_checkpoint {
            if k == key && now - *t < 1.5 {
                *t = now;
                return;
            }
        }
        self.checkpoint();
        self.last_checkpoint = Some((key.to_string(), now));
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(self.graph.to_json());
        self.restore(&s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(self.graph.to_json());
        self.restore(&s);
        true
    }

    /// Replace the scene with `json` as one undo step (an agent run's result).
    pub fn apply_graph_json(&mut self, json: &str) {
        let base = self.graph.to_json();
        if let Err(error) = self.apply_agent_proposal(self.document_revision(), &base, json) {
            self.error_text(format!("proposal refused: {error}"));
        }
    }

    fn restore(&mut self, json: &str) {
        match Graph::from_json(json) {
            Ok(mut g) => {
                g.work_root = self.graph.work_root.clone();
                g.scene_dir = self.graph.scene_dir.clone();
                g.held = self.graph.held.clone();
                g.held.retain(|id, _| g.nodes.contains_key(id));
                for (id, name) in &self.consumed_actions {
                    let armed_action = g.nodes.get(id).is_some_and(|node| {
                        matches!(node.params.get(name), Some(ParamValue::Bool(true)))
                            && self.registry.info(&node.type_id).is_some_and(|info| info.params.iter().any(|spec| spec.action && spec.name == *name))
                    });
                    if armed_action { let _ = g.set_param(*id, name, ParamValue::Bool(false)); }
                }
                // Nodes the undo did not touch keep their cooked results
                // (and an action that ran is not started again).
                let old = std::mem::replace(&mut self.graph, g);
                self.graph.absorb_cache(old);
                self.last_checkpoint = None;
                self.prune();
                self.touch();
            }
            Err(e) => self.error_text(format!("undo snapshot unreadable: {e}")),
        }
    }

    /// Drop selection and display entries of nodes that no longer exist.
    fn prune(&mut self) {
        let nodes = &self.graph.nodes;
        self.selection.retain(|id| nodes.contains_key(id));
        if self.stack_entry.is_some_and(|e| !nodes.contains_key(&e)) {
            self.stack_entry = None;
        }
        self.scene.colors.retain(|id, _| nodes.contains_key(id));
        self.scene.hidden.retain(|id| nodes.contains_key(id));
        self.scene.locked.retain(|id| nodes.contains_key(id));
        self.scene.stack_positions.retain(|b, e| nodes.contains_key(b) && nodes.contains_key(e));
    }

    // ------------------------------------------------------------ queries

    pub fn info(&self, id: NodeId) -> Option<&NodeTypeInfo> {
        self.graph.nodes.get(&id).and_then(|n| self.registry.info(&n.type_id))
    }

    pub fn name(&self, id: NodeId) -> &str {
        self.graph.nodes.get(&id).map(|n| n.name.as_str()).unwrap_or("?")
    }

    /// Nodes wired to an output of `id`: (consumer, input slot).
    pub fn consumers(&self, id: NodeId) -> Vec<(NodeId, usize)> {
        let mut out = Vec::new();
        for (cid, n) in &self.graph.nodes {
            for (slot, w) in n.inputs.iter().enumerate() {
                if matches!(w, Some((src, _)) if *src == id) {
                    out.push((*cid, slot));
                }
            }
        }
        out
    }

    /// Objects: nodes with no downstream consumer, in creation order.
    pub fn objects(&self) -> Vec<NodeId> {
        let used: HashSet<NodeId> = self
            .graph
            .nodes
            .values()
            .flat_map(|n| n.inputs.iter().flatten().map(|(s, _)| *s))
            .collect();
        self.graph.nodes.keys().copied().filter(|id| !used.contains(id)).collect()
    }

    pub fn is_object(&self, id: NodeId) -> bool {
        self.consumers(id).is_empty()
    }

    /// The object a node ends up in, following the first consumer downstream.
    pub fn object_of(&self, id: NodeId) -> NodeId {
        let mut cur = id;
        let mut seen = HashSet::from([id]);
        while let Some((next, _)) = self.consumers(cur).first().copied() {
            if !seen.insert(next) {
                break;
            }
            cur = next;
        }
        cur
    }

    pub fn primary(&self) -> Option<NodeId> {
        self.selection.last().copied()
    }

    /// The primary's stack, base first (empty with nothing selected).
    #[cfg(test)]
    pub fn primary_stack(&self) -> Vec<NodeId> {
        self.primary().map(|p| self.graph.stack(p)).unwrap_or_default()
    }

    /// The stack entry the Modify panel edits: the highlighted entry when it
    /// belongs to the primary's stack, else the primary itself.
    pub fn current_entry(&self) -> Option<NodeId> {
        self.primary().map(|p| self.entry_of(p))
    }

    /// The highlighted entry when it belongs to `object`'s stack, else the
    /// object itself.
    pub fn entry_of(&self, object: NodeId) -> NodeId {
        match self.stack_entry {
            Some(e) if self.graph.stack(object).contains(&e) => e,
            _ => object,
        }
    }

    /// The node whose output the viewport shows for `object`.
    pub fn display_node(&self, object: NodeId) -> NodeId {
        if !self.show_end_result && self.primary() == Some(object) {
            if let Some(e) = self.current_entry() {
                return e;
            }
        }
        object
    }

    /// First output of `src` that can feed a port of `kind`.
    pub fn compatible_output(&self, src: NodeId, kind: DataKind) -> Option<usize> {
        let info = self.info(src)?;
        info.outputs
            .iter()
            .position(|o| kind == DataKind::Any || o.kind == DataKind::Any || o.kind == kind)
    }

    pub fn color_of(&self, id: NodeId) -> [u8; 3] {
        self.scene
            .colors
            .get(&id)
            .copied()
            .unwrap_or(PALETTE[id as usize % PALETTE.len()])
    }

    pub fn is_hidden(&self, id: NodeId) -> bool {
        self.scene.hidden.contains(&id)
    }

    // ------------------------------------------------------------ selection

    /// Before a selection change: remember the primary's highlighted stack
    /// entry (Preserve Stack Position) and drop it.
    fn leave_selection(&mut self) {
        if let (Some(p), Some(e)) = (self.primary(), self.stack_entry) {
            let stack = self.graph.stack(p);
            if let (Some(base), true) = (stack.first().copied(), stack.contains(&e)) {
                self.scene.stack_positions.insert(base, e);
            }
        }
        self.stack_entry = None;
    }

    /// After a selection change: return to the new primary's last entry.
    fn enter_selection(&mut self) {
        self.stack_entry = None;
        let Some(p) = self.primary().filter(|_| self.preserve_stack) else { return };
        let stack = self.graph.stack(p);
        if let Some(e) = stack.first().and_then(|b| self.scene.stack_positions.get(b)) {
            if stack.contains(e) {
                self.stack_entry = Some(*e);
            }
        }
    }

    pub fn select_only(&mut self, id: NodeId) {
        self.leave_selection();
        self.selection = vec![id];
        self.enter_selection();
    }

    pub fn toggle_select(&mut self, id: NodeId) {
        self.leave_selection();
        if let Some(i) = self.selection.iter().position(|s| *s == id) {
            self.selection.remove(i);
        } else {
            self.selection.push(id);
        }
        self.enter_selection();
    }

    pub fn clear_selection(&mut self) {
        self.leave_selection();
        self.selection.clear();
    }

    pub fn select_all(&mut self) {
        self.leave_selection();
        self.selection = self.objects().into_iter().filter(|id| !self.is_hidden(*id)).collect();
        self.enter_selection();
    }

    /// Select every visible object of the same node type as the primary
    /// selection; returns how many are selected. Nothing changes when
    /// nothing is selected.
    pub fn select_similar(&mut self) -> usize {
        let Some(ty) = self.primary().and_then(|p| self.graph.nodes.get(&p)).map(|n| n.type_id.clone()) else {
            return 0;
        };
        self.leave_selection();
        self.selection = self
            .objects()
            .into_iter()
            .filter(|id| !self.is_hidden(*id) && self.graph.nodes.get(id).is_some_and(|n| n.type_id == ty))
            .collect();
        self.enter_selection();
        self.selection.len()
    }

    pub fn select_invert(&mut self) {
        self.leave_selection();
        let sel: HashSet<NodeId> = self.selection.iter().copied().collect();
        self.selection = self.objects().into_iter().filter(|id| !sel.contains(id)).collect();
        self.enter_selection();
    }

    pub fn select_by_name(&mut self, name: &str) -> bool {
        match self.graph.find(name.trim()) {
            Some(id) => {
                self.select_only(id);
                true
            }
            None => false,
        }
    }

    // ------------------------------------------------------------ edits

    fn place(&mut self, id: NodeId, near: Option<NodeId>) {
        let pos = match near.and_then(|n| self.graph.nodes.get(&n)) {
            Some(n) => [n.pos[0], n.pos[1] + 80.0],
            None => {
                let max_x = self
                    .graph
                    .nodes
                    .iter()
                    .filter(|(k, _)| **k != id)
                    .map(|(_, n)| n.pos[0])
                    .fold(f32::NEG_INFINITY, f32::max);
                [if max_x.is_finite() { max_x + 200.0 } else { 40.0 }, 40.0]
            }
        };
        if let Some(n) = self.graph.nodes.get_mut(&id) {
            n.pos = pos;
        }
    }

    /// Create a node of `type_id`. A node whose first input accepts the
    /// primary selection's output goes on top of that stack (as a modifier);
    /// anything else starts a new object.
    pub fn create(&mut self, type_id: &str) -> Result<NodeId, String> {
        let info = self
            .registry
            .info(type_id)
            .cloned()
            .ok_or_else(|| format!("unknown node type '{type_id}'"))?;
        if let (Some(port), Some(p)) = (info.inputs.first(), self.primary()) {
            if self.compatible_output(p, port.kind).is_some() {
                return self.add_modifier(type_id);
            }
        }
        self.checkpoint();
        let id = self.graph.add_node(&self.registry, type_id).map_err(|e| e.to_string())?;
        self.place(id, None);
        self.select_only(id);
        self.touch();
        self.info_text(format!("created {} ({})", self.name(id), info.label));
        Ok(id)
    }

    /// Insert a node above the highlighted stack entry of the primary
    /// selection, wired through input 0.
    pub fn add_modifier(&mut self, type_id: &str) -> Result<NodeId, String> {
        let primary = self.primary().ok_or("select an object first")?;
        self.add_modifier_to(primary, type_id)
    }

    /// [`add_modifier`](Self::add_modifier) on the stack of `primary`
    /// (selected or not: the Modify panel can be pinned to an object).
    pub fn add_modifier_to(&mut self, primary: NodeId, type_id: &str) -> Result<NodeId, String> {
        let info = self
            .registry
            .info(type_id)
            .cloned()
            .ok_or_else(|| format!("unknown node type '{type_id}'"))?;
        let port = info.inputs.first().ok_or_else(|| format!("{} has no input", info.label))?;
        let base = self.entry_of(primary);
        let out = self
            .compatible_output(base, port.kind)
            .ok_or_else(|| format!("{} cannot take the output of {}", info.label, self.name(base)))?;
        let chain = self.graph.stack(primary);
        let next = chain.iter().position(|n| *n == base).and_then(|i| chain.get(i + 1)).copied();

        let recorded = !self.undo_grouped;
        self.checkpoint();
        let id = self.graph.add_node(&self.registry, type_id).map_err(|e| e.to_string())?;
        if let Err(e) = self.graph.connect_checked(&self.registry, base, out, id, 0) {
            self.graph.remove_node(id);
            if recorded {
                self.undo.pop();
            }
            return Err(e.to_string());
        }
        if let Some(next) = next {
            let kind = self.info(next).and_then(|i| i.inputs.first()).map(|p| p.kind);
            if let Some(o) = kind.and_then(|k| self.compatible_output(id, k)) {
                let _ = self.graph.connect_checked(&self.registry, id, o, next, 0);
            }
        }
        self.place(id, Some(base));
        if next.is_none() {
            // The new node is the stack top: it becomes the object.
            if let Some(c) = self.scene.colors.get(&primary).copied() {
                self.scene.colors.insert(id, c);
            }
            if let Some(i) = self.selection.iter().position(|s| *s == primary) {
                self.selection[i] = id;
            }
        }
        self.stack_entry = Some(id);
        self.recent_modifiers.retain(|t| t != type_id);
        self.recent_modifiers.insert(0, type_id.to_string());
        self.recent_modifiers.truncate(RECENT_MODIFIERS);
        self.touch();
        self.info_text(format!("added {} on {}", self.name(id), self.name(base)));
        Ok(id)
    }

    /// Delete nodes, reconnecting each one's input 0 source to its
    /// consumers when the port kinds fit (spec 3.7).
    pub fn delete(&mut self, ids: &[NodeId]) {
        let ids: Vec<NodeId> = ids.iter().copied().filter(|i| self.graph.nodes.contains_key(i)).collect();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        let mut reselect = Vec::new();
        for id in &ids {
            let src = self.graph.nodes.get(id).and_then(|n| n.inputs.first().copied().flatten());
            let consumers = self.consumers(*id);
            for (c, slot) in &consumers {
                let want = self.info(*c).and_then(|i| i.inputs.get(*slot)).map(|p| p.kind);
                let fits = match (src, want) {
                    (Some((s, o)), Some(k)) => self
                        .info(s)
                        .and_then(|i| i.outputs.get(o))
                        .is_some_and(|out| k == DataKind::Any || out.kind == DataKind::Any || out.kind == k),
                    _ => false,
                };
                match (fits, src) {
                    (true, Some((s, o))) if !ids.contains(&s) => {
                        let _ = self.graph.connect_checked(&self.registry, s, o, *c, *slot);
                    }
                    _ => self.graph.disconnect(*c, *slot),
                }
            }
            if consumers.is_empty() {
                if let Some((s, _)) = src {
                    reselect.push(s);
                }
            }
            self.graph.remove_node(*id);
        }
        self.prune();
        if self.selection.is_empty() {
            self.selection = reselect.into_iter().filter(|s| self.graph.nodes.contains_key(s)).collect();
        }
        self.touch();
        self.info_text(format!("deleted {} node(s)", ids.len()));
    }

    pub fn delete_selected(&mut self) {
        let sel = self.selection.clone();
        self.delete(&sel);
    }

    pub fn connect(&mut self, from: NodeId, out: usize, to: NodeId, input: usize) -> Result<(), String> {
        let snapshot = self.graph.to_json();
        // A refused wire leaves the graph (and any wire already there) as it was.
        self.graph.connect_checked(&self.registry, from, out, to, input).map_err(|e| e.to_string())?;
        self.undo.push(snapshot);
        self.redo.clear();
        self.last_checkpoint = None;
        self.touch();
        Ok(())
    }

    pub fn disconnect(&mut self, to: NodeId, input: usize) {
        self.checkpoint();
        self.graph.disconnect(to, input);
        self.touch();
    }

    /// Set a parameter; repeated edits of one parameter within a short time
    /// share an undo step.
    pub fn set_param(&mut self, id: NodeId, name: &str, value: ParamValue, now: f64) {
        if let ParamValue::Float(v) = value {
            if !v.is_finite() {
                return;
            }
        }
        self.checkpoint_coalesced(&format!("param:{id}:{name}"), now);
        let explicitly_armed = matches!(&value, ParamValue::Bool(true));
        let applied = self.graph.set_param(id, name, value).is_ok();
        if applied && explicitly_armed { self.consumed_actions.remove(&(id, name.to_string())); }
        self.last_edit = Some(Instant::now());
        self.touch();
    }

    /// Set a parameter without an undo step (the caller checkpointed, e.g.
    /// at the start of a viewport drag).
    pub fn set_param_silent(&mut self, id: NodeId, name: &str, value: ParamValue) {
        let explicitly_armed = matches!(&value, ParamValue::Bool(true));
        if self.graph.set_param(id, name, value).is_ok() {
            if explicitly_armed { self.consumed_actions.remove(&(id, name.to_string())); }
            self.last_edit = Some(Instant::now());
            self.touch();
        }
    }

    /// The node the Move/Rotate/Scale tools edit for `object`: the object
    /// itself when it is a transform, else a new transform on top of it.
    pub fn ensure_transform(&mut self, object: NodeId) -> Result<NodeId, String> {
        if self.graph.nodes.get(&object).is_some_and(|n| n.type_id == "geo.transform") {
            return Ok(object);
        }
        let pivot = self.geometry(object).map(|g| g.bounds()).filter(|b| !b.is_empty()).map(|b| b.center());
        let saved = std::mem::replace(&mut self.selection, vec![object]);
        self.stack_entry = None;
        let made = self.add_modifier("geo.transform");
        let id = match made {
            Ok(id) => id,
            Err(e) => {
                self.selection = saved;
                return Err(e);
            }
        };
        // Keep the other selected objects selected, swapping in the new top.
        self.selection = saved.into_iter().map(|s| if s == object { id } else { s }).collect();
        if let Some(c) = pivot {
            let _ = self.graph.set_param(id, "pivot", ParamValue::Vec3(c));
        }
        Ok(id)
    }

    /// Add the body-kit example (`examples/bodykit_pipeline.vrn`) to the
    /// scene: car panel > noisy scan > ICP > deviation > surface fit >
    /// split and 3MF > CFD case > FEA deck > solar vs HDT > flatten > lap
    /// numbers. Every new object except the example's display node starts
    /// hidden so the viewports are not cluttered with coincident panels.
    pub fn build_demo_pipeline(&mut self) -> Result<(), String> {
        let mut demo = Graph::from_json(crate::registry::DEMO_PIPELINE).map_err(|e| e.to_string())?;
        let unknown = demo.normalize(&self.registry);
        if !unknown.is_empty() {
            return Err(format!("demo pipeline uses unknown node types: {}", unknown.join(", ")));
        }
        self.checkpoint();
        self.clear_selection();
        let dx = self
            .graph
            .nodes
            .values()
            .map(|n| n.pos[0] + 300.0)
            .fold(0.0_f32, f32::max);
        let before: HashSet<NodeId> = self.objects().into_iter().collect();
        let mut map = HashMap::new();
        for (old, node) in &demo.nodes {
            let id = self.graph.add_node(&self.registry, &node.type_id).map_err(|e| e.to_string())?;
            map.insert(*old, id);
        }
        for (old, node) in &demo.nodes {
            let id = map[old];
            let name_free = !self.graph.nodes.iter().any(|(k, n)| *k != id && n.name == node.name);
            let Some(new) = self.graph.nodes.get_mut(&id) else { continue };
            new.params = node.params.clone();
            new.pos = [node.pos[0] + dx, node.pos[1]];
            new.bypass = node.bypass;
            new.expect_fail = node.expect_fail.clone();
            new.inputs = node
                .inputs
                .iter()
                .map(|w| w.and_then(|(src, out)| map.get(&src).map(|&s| (s, out))))
                .collect();
            if name_free {
                new.name = node.name.clone();
            }
        }
        let shown = demo.display.and_then(|d| map.get(&d).copied());
        for obj in self.objects() {
            if !before.contains(&obj) && Some(obj) != shown {
                self.set_hidden(obj, true);
            }
        }
        if let Some(s) = shown {
            self.select_only(s);
        }
        self.touch();
        self.info_text(
            "demo pipeline loaded: car panel > noisy scan > alignment > deviation > surface > split/3MF > \
             CFD case > FEA deck > solar vs HDT > flatten > lap numbers",
        );
        Ok(())
    }

    pub fn reset_params(&mut self, id: NodeId) {
        let Some(specs) = self.info(id).map(|i| i.params.clone()) else { return };
        self.checkpoint();
        if let Some(n) = self.graph.nodes.get_mut(&id) {
            n.params = vernon_graph::Params::from_specs(&specs);
        }
        self.touch();
    }

    pub fn toggle_bypass(&mut self, id: NodeId) {
        self.checkpoint();
        if let Some(n) = self.graph.nodes.get_mut(&id) {
            n.bypass = !n.bypass;
        }
        self.touch();
    }

    pub fn rename(&mut self, id: NodeId, name: &str, now: f64) -> Result<(), String> {
        let name = name.trim();
        vernon_graph::validate_node_name(name)?;
        if self.graph.find(name).is_some_and(|other| other != id) {
            return Err(format!("'{name}' is already used"));
        }
        self.checkpoint_coalesced(&format!("rename:{id}"), now);
        if let Some(n) = self.graph.nodes.get_mut(&id) {
            n.name = name.to_string();
        }
        self.touch();
        Ok(())
    }

    /// Move a node in the node editor (no undo step: the caller checkpoints).
    pub fn move_node(&mut self, id: NodeId, pos: [f32; 2]) {
        if let Some(n) = self.graph.nodes.get_mut(&id) {
            n.pos = pos;
            self.dirty = true;
        }
    }

    /// Display only: no re-cook.
    pub fn set_color(&mut self, id: NodeId, rgb: [u8; 3]) {
        self.scene.colors.insert(id, rgb);
        self.dirty = true;
    }

    pub fn set_hidden(&mut self, id: NodeId, hidden: bool) {
        if hidden {
            self.scene.hidden.insert(id);
        } else {
            self.scene.hidden.remove(&id);
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------ cooking

    /// Cook every node when anything changed since the last cook, waiting
    /// for the result (tests, export, scripts). The UI uses
    /// [`cook_step`](Self::cook_step) instead.
    pub fn cook_all(&mut self) {
        if let Some(job) = &self.job {
            if job.revision != self.revision {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.finish_job(true);
        if self.cooked_revision == self.revision { return; }
        let (run_id, mut graph) = match self.prepare_operation() {
            Ok(prepared) => prepared,
            Err(e) => { self.operation_error(e); return; }
        };
        let ids: Vec<NodeId> = graph.nodes.keys().copied().collect();
        let mut entered = Vec::new();
        let results = graph.cook_many(&self.registry, &ids, None, &mut |id| entered.push(id));
        for (index, id) in entered.into_iter().enumerate() {
            let observed = self.operations.observe(&run_id, id, index + 1);
            self.record_operation_result(observed);
        }
        self.complete_operation(&run_id, &results, false, true);
        self.graph.absorb_cache(graph);
        self.apply_results(results);
        self.cooked_revision = self.revision;
        self.stopped_revision = None;
    }

    /// Advance the one worker and its durable FIFO intents. Queued document
    /// identities are checked again at dispatch; superseded work is interrupted.
    pub fn cook_step(&mut self) -> bool {
        self.collect_operation_events();
        self.finish_job(false);
        if let Some(job) = &self.job {
            let id = job.run_id.clone();
            if job.revision != self.revision {
                job.cancel.store(true, Ordering::Relaxed);
                let observed = self.operations.request_cancel(&id, "document changed; cancellation requested");
                self.record_operation_result(observed);
            }
            let observed = self.operations.stopping(&id);
            self.record_operation_result(observed);
            return true;
        }
        let editing = self.editing();
        if self.writes_pending && !editing {
            self.writes_pending = false;
            self.revision += 1;
        }
        if self.files_checked.is_none_or(|t| t.elapsed() >= FILES_POLL) {
            self.files_checked = Some(Instant::now());
            if self.graph.read_files_stamp_checked(&self.registry).is_none_or(|stamp|stamp != self.files_stamp) {
                self.revision += 1;
            }
        }
        if let Err(e) = self.ensure_operations() {
            self.operation_error(e);
            return false;
        }
        if self.operations.recovery_required || self.stopped_revision == Some(self.revision) {
            return false;
        }
        let queued = self.operations.next_pending().is_some();
        if self.cooked_revision == self.revision && !queued { return false; }
        let (run_id, mut graph) = match self.prepare_operation() {
            Ok(prepared) => prepared,
            Err(e) => { self.operation_error(e); return false; }
        };
        if queued {
            // Verify the pending identity before discarding derived File cache.
            graph.invalidate_all();
            self.cache_epoch += 1;
        }
        graph.defer_writes = editing;
        self.files_stamp = graph.read_files_stamp(&self.registry);
        let ids: Vec<NodeId> = graph.nodes.keys().copied().collect();
        let registry = self.shared_registry.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(CookProgress::default()));
        let (sender, events) = std::sync::mpsc::channel();
        let (stop, shared) = (cancel.clone(), progress.clone());
        let spawned = std::thread::Builder::new().name("vernon-cook".into()).spawn(move || {
            let mut graph = graph;
            let names: HashMap<NodeId, String> = graph.nodes.iter().map(|(id, n)| (*id, n.name.clone())).collect();
            let results = vernon_core::process::with_cancel(stop.clone(), || {
                graph.cook_many(&registry, &ids, Some(&stop), &mut |id| {
                    if let Ok(mut p) = shared.lock() {
                        p.cooked += 1;
                        p.current = names.get(&id).cloned();
                        let _ = sender.send((id, p.cooked));
                    }
                })
            });
            (graph, results)
        });
        match spawned {
            Ok(handle) => {
                self.job = Some(CookJob {
                    document_identity: self.document_identity.clone(),
                    run_id, events,
                    revision: self.revision,
                    epoch: self.cache_epoch,
                    cancel, progress, started: Instant::now(), handle,
                });
                true
            }
            Err(e) => {
                let result = self.operations.finish(&run_id, ops::Status::Failed, &format!("cannot start cook worker: {e}"), Vec::new(), false);
                self.record_operation_result(result);
                self.stopped_revision = Some(self.revision);
                self.error_text(format!("cannot start a cook thread: {e}"));
                false
            }
        }
    }

    fn operation_error(&mut self, error: String) {
        if self.operations_error.as_ref() != Some(&error) {
            self.error_text(format!("operation records unavailable: {error}"));
        }
        self.operations_error = Some(error);
        if let Some(job) = &self.job { job.cancel.store(true, Ordering::Relaxed); }
        self.stopped_revision = Some(self.revision);
    }

    fn record_operation_result(&mut self, result: Result<(), String>) {
        if let Err(e) = result { self.operation_error(e); }
    }

    fn refresh_operation_protection(&mut self) {
        let sources = self.source_paths();
        self.operations.set_protected_sources(sources);
    }

    fn ensure_operations(&mut self) -> Result<(), String> {
        self.refresh_operation_protection();
        let root = self.graph.work_root.clone().ok_or("scene has no work directory")?;
        let expected = root.join("operations");
        self.validate_output_path(&expected)?;
        if self.operations.root() != Some(expected.as_path()) {
            // A replaced scene still owns the old worker until its join.
            if self.job.is_some() { return Ok(()); }
            self.operations = ops::Queue::open_protected(&root, self.source_paths())?;
            self.refresh_operation_protection();
            self.operations_error = None;
        }
        let secrets = self.graph.nodes.values().flat_map(|node| node.params.0.iter())
            .filter_map(|(name, value)| match value {
                ParamValue::Str(value) if ["key", "token", "password", "secret", "credential", "authorization"].iter().any(|word| name.to_lowercase().contains(word)) => Some(value.clone()),
                _ => None,
            }).collect();
        self.operations.set_secrets(secrets);
        Ok(())
    }

    /// Queue the current document explicitly; actions are never replayed from
    /// a saved record. The caller must set any one-shot Run parameter anew.
    pub fn queue_unavailable_reason(&self) -> Option<&'static str> {
        if self.path.is_none() {
            return Some("save the scene before queuing so its work directory can be found after restart");
        }
        let current_root = self.graph.work_root.as_ref().map(|root| root.join("operations"));
        if self.job.is_some() && self.operations.root() != current_root.as_deref() {
            return Some("previous scene or work directory is still stopping; queue after its worker exits");
        }
        None
    }

    pub fn queue_cook(&mut self, parent_run_id: Option<String>) -> Result<String, String> {
        if let Some(reason) = self.queue_unavailable_reason() { return Err(reason.into()); }
        self.enqueue_current_cook(parent_run_id)
    }

    fn enqueue_current_cook(&mut self, parent_run_id: Option<String>) -> Result<String, String> {
        self.ensure_operations()?;
        self.files_stamp = self.graph.read_files_stamp(&self.registry);
        self.files_checked = Some(Instant::now());
        let identity = self.operation_identity();
        let sources = self.source_paths().into_iter().map(ops::SourceIdentity::read).collect();
        let external = self.graph.nodes.values().any(|node| self.registry.info(&node.type_id).is_some_and(|info| info.params.iter().any(|spec| spec.action && matches!(node.params.get(&spec.name), Some(ParamValue::Bool(true))))));
        let id = self.operations.enqueue(self.revision, identity, sources, self.graph.nodes.keys().copied().collect(), parent_run_id, external)?;
        self.stopped_revision = None;
        self.operations_error = None;
        Ok(id)
    }

    pub fn cancel_operation(&mut self, id: &str) -> Result<(), String> {
        self.refresh_operation_protection();
        let current_identity = self.operation_identity();
        let cancelled_current_intent = self.operations.get(id).is_some_and(|record| record.state == ops::Status::Pending && record.document_revision == self.revision && record.identity.starts_with(&format!("{}:", ops::fingerprint(self.document_identity().as_bytes()))));
        let another_current_intent = self.operations.records.iter().any(|record| record.run_id != id && record.state == ops::Status::Pending && record.identity == current_identity);
        if cancelled_current_intent && !another_current_intent {
            // A cancelled queued Run must not fall through to the automatic
            // cook path. Consume its one-shot flags without executing them.
            let mut actions = Vec::new();
            for (node_id, node) in &self.graph.nodes {
                let Some(info) = self.registry.info(&node.type_id) else { continue; };
                for spec in &info.params {
                    if spec.action && matches!(node.params.get(&spec.name), Some(ParamValue::Bool(true))) {
                        actions.push((*node_id, spec.name.clone()));
                    }
                }
            }
            for (node, name) in actions {
                let _ = self.graph.set_param(node, &name, ParamValue::Bool(false));
                self.consumed_actions.insert((node, name));
            }
            self.stopped_revision = Some(self.revision);
        }
        if let Some(job) = self.job.as_ref().filter(|job| job.run_id == id) {
            job.cancel.store(true, Ordering::Relaxed);
            if job.document_identity == self.document_identity { self.stopped_revision = Some(self.revision); }
        }
        let result = self.operations.request_cancel(id, "user requested cancellation; partial outputs are retained");
        if let Err(error) = &result { self.operation_error(error.clone()); }
        result
    }

    fn operation_identity(&self) -> String {
        let mut graph = self.graph.clone();
        for node in graph.nodes.values_mut() {
            for (name, value) in &mut node.params.0 {
                if ["key", "token", "password", "secret", "credential", "authorization"].iter().any(|word| name.to_lowercase().contains(word))
                    && matches!(value, ParamValue::Str(_))
                {
                    *value = ParamValue::Str("[redacted]".into());
                }
            }
        }
        format!("{}:{}:{}:{}", ops::fingerprint(self.document_identity().as_bytes()), ops::fingerprint(graph.to_json().as_bytes()), self.document_revision(), self.graph.read_files_stamp(&self.registry))
    }

    fn prepare_operation(&mut self) -> Result<(String, Graph), String> {
        self.ensure_operations()?;
        let identity = self.operation_identity();
        let run_id = loop {
            let Some(record) = self.operations.next_pending() else { break self.enqueue_current_cook(None)?; };
            let id = record.run_id.clone();
            if record.document_revision == self.revision && record.identity == identity { break id; }
            self.operations.finish(&id, ops::Status::Interrupted, "queued document or sources changed; explicitly queue the current document again", Vec::new(), false)?;
        };
        let directory = self.operations.get(&run_id).ok_or("operation record missing")?.output.work_directory.clone();
        self.validate_output_path(&directory)?;
        let mut graph = self.job_graph();
        graph.work_root = Some(directory);
        self.operations.start(&run_id)?;
        Ok((run_id, graph))
    }

    fn collect_operation_events(&mut self) {
        self.refresh_operation_protection();
        let Some(job) = &self.job else { return; };
        let id = job.run_id.clone();
        let events: Vec<_> = job.events.try_iter().collect();
        for (node_id, entered) in events {
            let result = self.operations.observe(&id, node_id, entered);
            self.record_operation_result(result);
        }
    }

    fn complete_operation(&mut self, id: &str, results: &[(NodeId, CookResult<Vec<Data>>)], cancelled: bool, fresh: bool) {
        self.refresh_operation_protection();
        let errors = results.iter().filter_map(|(node, result)| result.as_ref().err().map(|error| format!("node {node}: {error}"))).collect::<Vec<_>>();
        let external = self.operations.get(id).is_some_and(|record| record.external_actions);
        let cleanup_failed = errors.iter().any(|e| e.contains("cleanup failed"));
        let state = if cleanup_failed { ops::Status::CleanupFailed } else if cancelled { ops::Status::Cancelled } else if errors.is_empty() { ops::Status::Succeeded } else { ops::Status::Failed };
        let mut paths = Vec::new();
        let mut reports = Vec::new();
        for (node, result) in results {
            if let Ok(data) = result {
                for output in data {
                    match output {
                        Data::File(path) => paths.push(path.clone()),
                        Data::Report(report) => reports.push((*node, report.as_ref().clone())),
                        _ => {},
                    }
                }
            }
        }
        paths.sort(); paths.dedup();
        let mut message = if cancelled {
            if external { "cook worker joined; external descendant cleanup is unverified".to_string() }
            else { "cook worker joined after cancellation; partial outputs retained".to_string() }
        } else if !fresh { "worker finished for an older document; results were not applied".into() }
        else { "cook worker finished; execution outcome does not certify report gates".into() };
        if !errors.is_empty() { message.push('\n'); message.push_str(&errors.join("\n")); }
        let result = self.operations.attach_reports(id, reports);
        self.record_operation_result(result);
        let result = self.operations.finish(id, state, &message, paths, fresh && !cancelled);
        self.record_operation_result(result);
    }

    /// True while parameter edits keep coming (a drag or typing): file
    /// writes wait until [`EDIT_SETTLE`] has passed since the last one.
    pub fn editing(&self) -> bool {
        self.last_edit.is_some_and(|t| t.elapsed() < EDIT_SETTLE)
    }

    /// When the UI should run [`cook_step`](Self::cook_step) again although
    /// nothing happens on screen: to write files held back during an edit,
    /// and to notice changed input files.
    pub fn wake_after(&self) -> std::time::Duration {
        if self.writes_pending {
            EDIT_SETTLE
        } else {
            FILES_POLL
        }
    }

    /// Stop the running cook after the node it is on; the results stay out
    /// of date until the next edit.
    pub fn stop_cook(&mut self) {
        if let Some(id) = self.job.as_ref().map(|job| job.run_id.clone()) {
            let result = self.cancel_operation(&id);
            self.record_operation_result(result);
            self.info_text("cancellation requested; waiting for the cook worker to stop");
        }
    }

    /// `None` when the results are current and nothing is cooking.
    pub fn cook_status(&self) -> Option<CookStatus> {
        let stale = self.cooked_revision != self.revision;
        if self.job.is_none() && !stale {
            return None;
        }
        Some(CookStatus {
            busy: self.job.is_some(),
            stale,
            stopped: self.stopped_revision == Some(self.revision) || self.job.as_ref().is_some_and(|job| job.cancel.load(Ordering::Relaxed)),
            progress: self
                .job
                .as_ref()
                .and_then(|j| j.progress.lock().ok().map(|p| p.clone()))
                .unwrap_or_default(),
            seconds: self.job.as_ref().map_or(0.0, |j| j.started.elapsed().as_secs_f64()),
        })
    }

    /// Collect the background cook if it finished (or wait for it).
    fn finish_job(&mut self, wait: bool) {
        self.refresh_operation_protection();
        let Some(job) = self.job.take() else { return };
        if !wait && !job.handle.is_finished() {
            self.job = Some(job);
            return;
        }
        let cancelled = job.cancel.load(Ordering::Relaxed);
        let result = job.handle.join();
        for (node_id, entered) in job.events.try_iter() {
            let observed = self.operations.observe(&job.run_id, node_id, entered);
            self.record_operation_result(observed);
        }
        match result {
            Ok((graph, results)) => {
                let fresh = job.revision == self.revision && job.epoch == self.cache_epoch;
                self.complete_operation(&job.run_id, &results, cancelled, fresh);
                if !cancelled && fresh && graph.deferred_writes() > 0 {
                    self.writes_pending = true;
                }
                if fresh {
                    self.graph.absorb_cache(graph);
                }
                // Older revisions are diagnostic history, never document data.
                if !cancelled && fresh {
                    self.apply_results(results);
                    self.cooked_revision = job.revision;
                }
            }
            Err(_) => {
                let observed = self.operations.finish(&job.run_id, ops::Status::Failed, "cook worker panicked; partial outputs retained and external cleanup unverified", Vec::new(), false);
                self.record_operation_result(observed);
                self.stopped_revision = Some(self.revision);
                self.error_text("the cook thread stopped unexpectedly");
            }
        }
        if let Some(root) = self.queue_relocation.take() {
            let observed = self.operations.relocate(&root);
            self.record_operation_result(observed);
        }
    }

    /// Keep ownership while a replaced scene's worker is stopping. The new
    /// scene remains editable, but cannot dispatch a second worker before join.
    fn discard_job(&mut self) {
        self.refresh_operation_protection();
        if let Some(job) = &self.job {
            let id = job.run_id.clone();
            job.cancel.store(true, Ordering::Relaxed);
            let observed = self.operations.request_cancel(&id, "scene replaced; waiting for old worker termination");
            self.record_operation_result(observed);
            let observed = self.operations.stopping(&id);
            self.record_operation_result(observed);
        }
        let pending = self.operations.records.iter().filter(|record| record.state == ops::Status::Pending).map(|record| record.run_id.clone()).collect::<Vec<_>>();
        for id in pending {
            let observed = self.operations.finish(&id, ops::Status::Interrupted, "scene replaced before this queued intent started", Vec::new(), false);
            self.record_operation_result(observed);
        }
    }

    fn apply_results(&mut self, results: Vec<(NodeId, CookResult<Vec<Data>>)>) {
        // "Last run": the nodes whose result is new (cache hits hand back
        // the same shared data).
        let now = std::time::SystemTime::now();
        for (id, r) in &results {
            let same = match (self.results.get(id), r) {
                (Some(NodeResult::Ok(a)), Ok(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_data(x, y)),
                (Some(NodeResult::Err(a)), Err(b)) => *a == b.to_string(),
                _ => false,
            };
            if !same {
                self.last_run.insert(*id, now);
            }
        }
        self.last_run.retain(|id, _| self.graph.nodes.contains_key(id));
        self.results = results
            .into_iter()
            .map(|(id, r)| {
                let r = match r {
                    Ok(d) => NodeResult::Ok(d),
                    Err(e) => NodeResult::Err(e.to_string()),
                };
                (id, r)
            })
            .collect();
    }

    /// The copy of the graph a cook works on. Action parameters the user
    /// switched on are switched off in the scene and stay on in the copy
    /// only, so no later cook, undo or save can start them again; in an
    /// untrusted scene they are refused, and nodes writing files at paths
    /// the scene chose are held.
    fn job_graph(&mut self) -> Graph {
        let mut started = Vec::new();
        for (id, node) in self.graph.nodes.iter_mut() {
            let Some(info) = self.registry.info(&node.type_id) else { continue };
            for spec in info.params.iter().filter(|s| s.action) {
                if matches!(node.params.get(&spec.name), Some(ParamValue::Bool(true))) {
                    node.params.set(&spec.name, ParamValue::Bool(false));
                    self.consumed_actions.insert((*id, spec.name.clone()));
                    started.push((*id, spec.name.clone(), spec.label.clone(), node.name.clone()));
                }
            }
        }
        let mut job = self.graph.clone();
        for (id, param, label, name) in started {
            if self.trusted {
                let _ = job.set_param(id, &param, ParamValue::Bool(true));
                // Start it even when these inputs ran before.
                job.invalidate(id);
                self.info_text(format!("{name}: {label} requested"));
            } else {
                self.trust_prompt = true;
                self.error_text(format!(
                    "{name}: {label} refused because this scene is not trusted yet (File > Trust Scene)"
                ));
            }
        }
        for (id, path) in self.outside_writes() {
            let resolved = self.graph.resolve_path(&path, true);
            if let Err(error) = self.validate_output_path(Path::new(&resolved)) {
                job.held.insert(id, error);
            }
        }
        if !self.trusted {
            for (id, path) in self.outside_writes() {
                job.held.insert(
                    id,
                    format!("held until the scene is trusted: it writes '{path}', a path chosen by the opened file"),
                );
            }
        }
        job
    }

    /// Nodes writing a file at a path the scene sets (save-path parameters
    /// that are not empty), with the path.
    fn outside_writes(&self) -> Vec<(NodeId, String)> {
        let mut out = Vec::new();
        for (id, node) in &self.graph.nodes {
            let Some(info) = self.registry.info(&node.type_id) else { continue };
            for spec in &info.params {
                if let (ParamKind::Path { save: true, .. }, Some(ParamValue::Str(s))) = (&spec.kind, node.params.get(&spec.name)) {
                    if !s.trim().is_empty() {
                        out.push((*id, s.clone()));
                    }
                }
            }
        }
        out
    }

    /// What this scene would start or write, one line each, for the trust
    /// prompt: the programs and settings of every node with an action, and
    /// every file it writes at a path of its own choosing.
    pub fn trust_findings(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for node in self.graph.nodes.values() {
            let Some(info) = self.registry.info(&node.type_id) else { continue };
            if !info.params.iter().any(|s| s.action) {
                continue;
            }
            for spec in &info.params {
                let Some(ParamValue::Str(v)) = node.params.get(&spec.name) else { continue };
                let shown = match &spec.kind {
                    ParamKind::Path { save: false, .. } => true,
                    ParamKind::Str { .. } => !["key", "token", "password"].iter().any(|k| spec.name.contains(k)),
                    ParamKind::Enum { default, .. } => v != default,
                    _ => false,
                };
                if shown && !v.trim().is_empty() {
                    lines.push(format!("{} ({}): {} = {v}", node.name, info.label, spec.label));
                }
            }
        }
        for (id, path) in self.outside_writes() {
            lines.push(format!("{}: writes {path}", self.name(id)));
        }
        lines
    }

    /// The user trusts the scene: allow its actions and writes.
    pub fn trust_scene(&mut self) {
        self.trusted = true;
        self.trust_prompt = false;
        self.revision += 1;
        self.info_text("scene trusted: its programs may be started and its files written");
    }

    /// Drop every cached result and cook again (in the background).
    pub fn recook(&mut self) {
        self.graph.invalidate_all();
        self.cache_epoch += 1;
        self.revision += 1;
    }

    pub fn error_of(&self, id: NodeId) -> Option<&str> {
        match self.results.get(&id) {
            Some(NodeResult::Err(e)) => Some(e),
            _ => None,
        }
    }

    pub fn outputs(&self, id: NodeId) -> Option<&[Data]> {
        match self.results.get(&id) {
            Some(NodeResult::Ok(d)) => Some(d),
            _ => None,
        }
    }

    pub fn geometry(&self, id: NodeId) -> Option<Arc<Geometry>> {
        self.outputs(id)?.iter().find_map(|d| d.as_geometry().cloned())
    }

    pub fn report(&self, id: NodeId) -> Option<Arc<Report>> {
        self.outputs(id)?.iter().find_map(|d| d.as_report().cloned())
    }

    /// Nodes that produced a report, in creation order.
    pub fn report_nodes(&self) -> Vec<NodeId> {
        self.graph.nodes.keys().copied().filter(|id| self.report(*id).is_some()).collect()
    }

    // ------------------------------------------------------------ files

    pub fn new_scene(&mut self) {
        self.discard_job();
        self.graph = Graph::new();
        self.graph.work_root = Some(untitled_work_root());
        self.document_identity = self.graph.work_root.as_ref().unwrap().to_string_lossy().into_owned();
        if self.job.is_none() {
            self.operations = ops::Queue::default();
            self.operations_error = None;
        }
        self.queue_relocation = None;
        self.consumed_actions.clear();
        self.trusted = true;
        self.trust_prompt = false;
        self.stopped_revision = None;
        self.scene = SceneUi {
            schema_version: SCHEMA_VERSION,
            ..Default::default()
        };
        self.selection.clear();
        self.stack_entry = None;
        self.undo.clear();
        self.redo.clear();
        self.results.clear();
        self.path = None;
        self.touch();
        self.dirty = false;
    }

    pub fn to_vrn(&self) -> Result<String, String> {
        // Actions are never saved switched on.
        let mut graph = self.graph.clone();
        for node in graph.nodes.values_mut() {
            let Some(info) = self.registry.info(&node.type_id) else { continue };
            for spec in info.params.iter().filter(|s| s.action) {
                if node.params.get(&spec.name).is_some() {
                    node.params.set(&spec.name, ParamValue::Bool(false));
                }
            }
        }
        let mut v = serde_json::to_value(&graph).map_err(|e| e.to_string())?;
        let ui = serde_json::to_value(&self.scene).map_err(|e| e.to_string())?;
        if let Some(obj) = v.as_object_mut() {
            obj.insert("ui".into(), ui);
        }
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
    }

    pub fn load_vrn(&mut self, text: &str) -> Result<(), String> {
        let mut v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let scene = v
            .as_object_mut()
            .and_then(|o| o.remove("ui"))
            .and_then(|u| serde_json::from_value::<SceneUi>(u).ok())
            .unwrap_or_default();
        let mut graph: Graph = serde_json::from_value(v).map_err(|e| e.to_string())?;
        // Hand-written files (like the shipped example) may omit defaults;
        // names are made valid and unique.
        let unknown = graph.normalize(&self.registry);
        // Values a hand-edited file put outside a parameter's range are
        // clamped when cooked; say which.
        let mut clamped = Vec::new();
        for node in graph.nodes.values() {
            let Some(info) = self.registry.info(&node.type_id) else { continue };
            for name in vernon_graph::param::out_of_range(&info.params, &node.params) {
                clamped.push(format!("{}.{name}", node.name));
            }
        }
        // A file is active content: it never starts a program by itself.
        let mut switched_off = 0;
        for node in graph.nodes.values_mut() {
            let Some(info) = self.registry.info(&node.type_id) else { continue };
            for spec in info.params.iter().filter(|s| s.action) {
                if matches!(node.params.get(&spec.name), Some(ParamValue::Bool(true))) {
                    node.params.set(&spec.name, ParamValue::Bool(false));
                    switched_off += 1;
                }
            }
        }
        self.new_scene();
        graph.work_root = self.graph.work_root.clone();
        self.graph = graph;
        self.scene = scene;
        self.prune();
        if !unknown.is_empty() {
            self.error_text(format!("unknown node types in file: {}", unknown.join(", ")));
        }
        if !clamped.is_empty() {
            self.error_text(format!(
                "{} parameter value(s) outside their range are clamped when cooked: {}",
                clamped.len(),
                clamped.join(", ")
            ));
        }
        if switched_off > 0 {
            self.info_text(format!("{switched_off} run switch(es) saved on were turned off; press Run to start them"));
        }
        // Until the user agrees, the scene's programs are not started and
        // files it would write at its own paths are held.
        if !self.trust_findings().is_empty() {
            self.trusted = false;
            self.trust_prompt = true;
        }
        self.touch();
        self.dirty = false;
        Ok(())
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.validate_output_path(path)?;
        let destination_root = scene_work_root(path);
        self.validate_output_path(&destination_root.join("operations"))?;
        let destination_manifest = destination_root.join("operations/queue.json");
        if self.operations.root() != Some(destination_root.join("operations").as_path()) && destination_manifest.exists() {
            return Err("destination already has operation history; open it or choose another scene name".into());
        }
        self.scene.protected_sources.extend(self.source_paths());
        let text = self.to_vrn()?;
        write_atomic(path, text.as_bytes())?;
        // the crash-recovery copy is stale once the scene itself is on disk
        let _ = std::fs::remove_file(self.autosave_path());
        self.path = Some(path.to_path_buf());
        let _ = std::fs::remove_file(self.autosave_path());
        // Node scratch files live next to the scene from now on, and
        // relative file parameters resolve against its folder.
        self.graph.work_root = Some(scene_work_root(path));
        self.graph.scene_dir = scene_dir(path);
        if self.operations.root().is_some() {
            if let Some(job) = &self.job {
                if job.document_identity == self.document_identity { self.queue_relocation = self.graph.work_root.clone(); }
            } else {
                self.operations.relocate(self.graph.work_root.as_ref().unwrap())?;
            }
        }
        self.dirty = false;
        self.info_text(format!("saved {}", path.display()));
        Ok(())
    }

    /// Where the crash-recovery copy goes: next to the scene
    /// (`scene.vrn.autosave`), or the temp folder for an untitled scene.
    pub fn autosave_path(&self) -> PathBuf {
        match &self.path {
            Some(p) => p.with_extension("vrn.autosave"),
            None => std::env::temp_dir().join("vernon-untitled.vrn.autosave"),
        }
    }

    /// Write the crash-recovery copy. The scene path and the unsaved flag are
    /// left alone: the user's own file is only written by Save.
    pub fn autosave(&self) -> Result<PathBuf, String> {
        let p = self.autosave_path();
        self.validate_output_path(&p)?;
        write_atomic(&p, self.to_vrn()?.as_bytes())?;
        Ok(p)
    }

    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.load_vrn(&text)?;
        self.path = Some(path.to_path_buf());
        self.graph.work_root = Some(scene_work_root(path));
        self.graph.scene_dir = scene_dir(path);
        self.scene.protected_sources.extend(self.source_paths());
        if let Err(error) = self.ensure_operations() { self.operation_error(error); }
        self.info_text(format!("opened {}", path.display()));
        Ok(())
    }

    /// Add an import node reading `path` as a new object.
    pub fn import(&mut self, path: &Path) -> Result<NodeId, String> {
        self.scene.protected_sources.insert(std::path::absolute(path).map_err(|e| e.to_string())?);
        self.clear_selection();
        let id = self.create("geo.file_read")?;
        let _ = self
            .graph
            .set_param(id, "path", ParamValue::Str(path.display().to_string()));
        self.touch();
        Ok(id)
    }

    /// Known file/directory inputs plus originals remembered across node deletion.
    pub fn source_paths(&self) -> Vec<PathBuf> {
        let mut paths = self.scene.protected_sources.clone();
        for node in self.graph.nodes.values() {
            let Some(info) = self.registry.info(&node.type_id) else { continue; };
            for spec in &info.params {
                if let ParamKind::Path { save: false, default, .. } = &spec.kind {
                    let value = match node.params.get(&spec.name) { Some(ParamValue::Str(value)) => value, _ => default };
                    if !value.trim().is_empty() { paths.insert(PathBuf::from(self.graph.resolve_path(value, false))); }
                }
            }
        }
        paths.into_iter().collect()
    }

    pub fn validate_output_path(&self, path: &Path) -> Result<(), String> {
        ops::reject_source_alias(path, &self.source_paths())
    }

    /// Write the primary selection's displayed geometry.
    pub fn export(&mut self, path: &Path) -> Result<(), String> {
        self.validate_output_path(path)?;
        let id = self.primary().ok_or("select an object to export")?;
        if self.job.is_some() {
            return Err("still cooking; export when the status bar shows the cook has finished".into());
        }
        self.cook_all();
        let geo = self
            .geometry(self.display_node(id))
            .ok_or("the selection has no geometry")?;
        vernon_io::write(path, &geo, &vernon_io::WriteOptions::default()).map_err(|e| e.to_string())?;
        self.info_text(format!("exported {} to {}", self.name(id), path.display()));
        Ok(())
    }
}

/// Two outputs are the same result (shared data, or the same file).
fn same_data(a: &Data, b: &Data) -> bool {
    match (a, b) {
        (Data::Geometry(x), Data::Geometry(y)) => Arc::ptr_eq(x, y),
        (Data::Report(x), Data::Report(y)) => Arc::ptr_eq(x, y),
        (Data::Json(x), Data::Json(y)) => Arc::ptr_eq(x, y),
        (Data::File(x), Data::File(y)) => x == y,
        _ => false,
    }
}

/// Write `bytes` to a temporary file in the target's folder and rename it over
/// the target, so a crash mid-write never leaves a half-written scene.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let name = path.file_name().ok_or_else(|| format!("{}: not a file path", path.display()))?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    for attempt in 0..16 {
        let suffix = if attempt == 0 { String::new() } else { format!(".{}", NEXT_TEMP.fetch_add(1, Ordering::Relaxed)) };
        let tmp = dir.join(format!(".{}.{}{suffix}.tmp", name.to_string_lossy(), std::process::id()));
        let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| std::fs::rename(&tmp, path));
        if let Err(error) = result {
            // This invocation created the temp. A colliding pre-existing
            // entry was never opened, truncated or removed.
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{}: {error}", path.display()));
        }
        return Ok(());
    }
    Err(format!("{}: temporary file names are occupied; existing files were preserved", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::build_registry;
    use vernon_graph::Stage;

    fn state() -> AppState {
        AppState::new(build_registry())
    }

    #[test]
    fn objects_and_stack() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        assert_eq!(s.objects(), vec![b]);
        let sm = s.create("clean.smooth_mesh").unwrap();
        // The modifier became the object and the selection followed it.
        assert_eq!(s.objects(), vec![sm]);
        assert_eq!(s.primary(), Some(sm));
        assert_eq!(s.primary_stack(), vec![b, sm]);
        // Insert above the base entry: box -> transform -> smooth.
        s.stack_entry = Some(b);
        let t = s.add_modifier("geo.transform").unwrap();
        assert_eq!(s.primary_stack(), vec![b, t, sm]);
        assert_eq!(s.primary(), Some(sm));
        assert_eq!(s.object_of(b), sm);
    }

    #[test]
    fn stack_position_is_preserved_and_recent_modifiers_listed() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        let sm = s.create("clean.smooth_mesh").unwrap();
        let t = s.add_modifier("geo.transform").unwrap();
        assert_eq!(s.recent_modifiers, vec!["geo.transform".to_string(), "clean.smooth_mesh".to_string()]);
        s.add_modifier("clean.smooth_mesh").unwrap();
        assert_eq!(s.recent_modifiers[0], "clean.smooth_mesh", "newest first, no duplicates");
        assert_eq!(s.recent_modifiers.len(), 2);
        let top = s.primary().unwrap();
        s.stack_entry = Some(sm);
        s.clear_selection();
        let other = s.create("geo.box").unwrap();
        assert_eq!(s.current_entry(), Some(other));
        s.select_only(top);
        assert_eq!(s.current_entry(), Some(sm), "re-selecting returns to the last entry");
        // Saved with the scene.
        let mut s2 = state();
        s2.load_vrn(&s.to_vrn().unwrap()).unwrap();
        s2.select_only(top);
        assert_eq!(s2.current_entry(), Some(sm));
        s2.preserve_stack = false;
        s2.clear_selection();
        s2.select_only(top);
        assert_eq!(s2.current_entry(), Some(top));
        assert!(s.graph.stack(top).starts_with(&[b, sm, t]));
    }

    #[test]
    fn last_run_moves_only_for_nodes_that_cooked() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        s.clear_selection();
        let c = s.create("geo.box").unwrap();
        s.cook_all();
        let (tb, tc) = (s.last_run[&b], s.last_run[&c]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.set_param(c, "size", ParamValue::Vec3(glam::DVec3::splat(50.0)), 0.0);
        s.cook_all();
        assert_eq!(s.last_run[&b], tb, "a cache hit is not a run");
        assert!(s.last_run[&c] > tc);
    }

    #[test]
    fn delete_reconnects_and_undo_restores() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        let t = s.create("geo.transform").unwrap();
        let sm = s.create("clean.smooth_mesh").unwrap();
        s.delete(&[t]);
        assert_eq!(s.graph.stack(sm), vec![b, sm]);
        assert!(s.undo());
        assert_eq!(s.graph.stack(sm), vec![b, t, sm]);
        assert!(s.redo());
        assert_eq!(s.graph.nodes.len(), 2);
        // Deleting the object selects what was under it.
        s.select_only(sm);
        s.delete_selected();
        assert_eq!(s.selection, vec![b]);
    }

    #[test]
    fn param_edits_coalesce() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        let before = s.undo.len();
        for i in 0..10 {
            s.set_param(b, "center", ParamValue::Vec3(glam::DVec3::new(i as f64, 0.0, 0.0)), i as f64 * 0.1);
        }
        assert_eq!(s.undo.len(), before + 1);
        s.set_param(b, "center", ParamValue::Vec3(glam::DVec3::ZERO), 10.0);
        assert_eq!(s.undo.len(), before + 2);
        s.set_param(b, "center", ParamValue::Float(f64::NAN), 20.0);
        assert_eq!(s.undo.len(), before + 2);
    }

    #[test]
    fn importing_a_missing_or_unsupported_file_says_what_to_do() {
        let mut s = state();
        let missing = s.import(std::path::Path::new("no_such_folder/scan.obj")).unwrap();
        let unsupported = s.import(std::path::Path::new("scan.xyzzy")).unwrap();
        s.cook_all();
        for id in [missing, unsupported] {
            let e = s.error_of(id).expect("the import fails").to_string();
            assert!(crate::hints::next_step(&e).is_some(), "no next step for: {e}");
        }
    }

    /// Every hint rule is tied to a real failure: cook it, and fail here if a
    /// reworded node error no longer finds its hint. Rules 3 (permission) and
    /// 6 (program missing, reported as a note) have no error that cooks the
    /// same way on every machine, so they are exempt by index.
    #[test]
    fn every_rule_matches_a_cooked_error() {
        let dir = std::env::temp_dir().join(format!("vernon-hints-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let garbage = dir.join("broken.stl");
        std::fs::write(&garbage, b"solid x
facet normal 0 0 1
outer loop
vertex a b c
").unwrap();
        let mut s = state();
        let no_path = s.create("geo.file_read").unwrap();
        s.clear_selection();
        let bad_ext = s.import(std::path::Path::new("scan.xyzzy")).unwrap();
        let missing = s.import(&dir.join("absent.obj")).unwrap();
        let broken = s.import(&garbage).unwrap();
        s.clear_selection();
        let unwired = s.create("geo.transform").unwrap();
        s.clear_selection();
        let b = s.create("geo.box").unwrap();
        let w = s.create("geo.file_write").unwrap();
        s.set_param(w, "path", ParamValue::Str(dir.join("out.obj").to_string_lossy().into()), 0.0);
        s.trusted = false;
        s.cook_all();
        let cases = [(no_path, 0), (bad_ext, 1), (missing, 2), (w, 4), (unwired, 5), (broken, 7)];
        let _ = b;
        for (id, rule) in cases {
            let e = s.error_of(id).unwrap_or_else(|| panic!("rule {rule}: the node did not fail")).to_string();
            assert_eq!(crate::hints::rule_for(&e), Some(rule), "reworded error lost its hint: {e}");
        }
        let covered: Vec<usize> = cases.iter().map(|c| c.1).collect();
        for i in 0..crate::hints::RULES.len() {
            assert!(covered.contains(&i) || [3, 6].contains(&i), "rule {i} has no cooked case");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cook_reports_errors_and_reports() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        let c = s.create("print.plane_cut").unwrap();
        s.clear_selection();
        let i = s.create("geo.file_read").unwrap();
        s.cook_all();
        assert!(s.error_of(i).is_some());
        assert!(s.geometry(b).is_some());
        assert!(s.report(c).is_some());
        assert_eq!(s.report_nodes(), vec![c]);
        s.toggle_bypass(c);
        s.cook_all();
        assert!(s.error_of(c).is_none());
    }

    #[test]
    fn show_end_result_off_displays_entry() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        let c = s.create("print.plane_cut").unwrap();
        s.stack_entry = Some(b);
        assert_eq!(s.display_node(c), c);
        s.show_end_result = false;
        assert_eq!(s.display_node(c), b);
    }

    #[test]
    fn vrn_round_trip_keeps_colours() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        s.set_color(b, [1, 2, 3]);
        s.set_hidden(b, true);
        let text = s.to_vrn().unwrap();
        // The file is still a plain graph for other readers.
        assert!(Graph::from_json(&text).is_ok());
        let mut t = state();
        t.load_vrn(&text).unwrap();
        assert_eq!(t.graph.nodes.len(), 1);
        assert_eq!(t.color_of(b), [1, 2, 3]);
        assert!(t.is_hidden(b));
        assert!(!t.dirty);
    }

    #[test]
    fn demo_pipeline_cooks_every_stage() {
        let mut s = state();
        s.build_demo_pipeline().unwrap();
        s.cook_all();
        for id in s.graph.nodes.keys() {
            assert!(s.error_of(*id).is_none(), "{}: {:?}", s.name(*id), s.error_of(*id));
        }
        let gates = crate::gate::stage_gates(&s);
        let missing: Vec<Stage> = gates
            .iter()
            .filter(|g| g.state == crate::gate::GateState::Missing)
            .map(|g| g.stage)
            .collect();
        assert_eq!(missing, Vec::<Stage>::new());
        // The demo has no wheels on its body and runs neither the FEA mesher
        // nor the airflow solver, so these gates fail on purpose and the scene
        // lists them under expect_fail.
        // They stay visible on their nodes (every report node of a stage
        // counts, not just the newest) but, as in vernon-cli, they are
        // expected and do not fail the pipeline.
        let nodes = &s.graph.nodes;
        let mut expected: Vec<String> = gates
            .iter()
            .flat_map(|g| {
                g.nodes.iter().flat_map(move |ng| {
                    ng.expected
                        .iter()
                        .map(move |m| format!("{:?}: {} {m}", g.stage, nodes[&ng.node].type_id))
                })
            })
            .collect();
        expected.sort();
        assert_eq!(
            expected,
            vec![
                "Cfd: cfd.force_coeffs data_available".to_string(),
                "Cfd: cfd.solve_steady solve_done".to_string(),
                "Cfd: cfd.vehicle_prep wheels_found".to_string(),
                "Fea: fea.tet_mesh placeholder".to_string(),
                "Performance: perf.vehicle aero_from_solver".to_string(),
            ],
        );
        assert!(gates.iter().all(|g| g.failing_metrics().is_empty()), "no unexpected failures");
        assert!(gates.iter().all(|g| g.state != crate::gate::GateState::Error));
        assert_eq!(crate::gate::overall(&gates), crate::gate::GateState::Pass);
        // Only the display object is visible, and it carries deviation colours.
        let visible: Vec<NodeId> = s.objects().into_iter().filter(|o| !s.is_hidden(*o)).collect();
        assert_eq!(visible.len(), 1);
        assert_eq!(s.name(visible[0]), "surface_deviation");
        assert!(s.geometry(visible[0]).unwrap().point_attribs.contains("Cd"));
        // Loading it twice keeps names unique and adds a second copy.
        let n = s.graph.nodes.len();
        s.build_demo_pipeline().unwrap();
        assert_eq!(s.graph.nodes.len(), 2 * n);
        let names: HashSet<&str> = s.graph.nodes.values().map(|n| n.name.as_str()).collect();
        assert_eq!(names.len(), 2 * n);
        // Opening the example file directly works too (defaults filled in).
        let mut t = state();
        t.load_vrn(crate::registry::DEMO_PIPELINE).unwrap();
        assert_eq!(t.graph.nodes.len(), n);
        assert!(t.log.iter().all(|l| !l.error));
    }

    #[test]
    fn select_similar_picks_the_same_node_type() {
        let mut s = state();
        let a = s.create("geo.box").unwrap();
        let b = s.create("geo.box").unwrap();
        let c = s.create("geo.sphere").unwrap();
        s.cook_all();
        s.select_only(a);
        assert_eq!(s.select_similar(), 2);
        assert!(s.selection.contains(&a) && s.selection.contains(&b) && !s.selection.contains(&c));
        s.clear_selection();
        assert_eq!(s.select_similar(), 0);
    }

    #[test]
    fn a_tool_drag_on_fresh_objects_is_one_undo_step() {
        let mut s = state();
        let a = s.create("geo.box").unwrap();
        let b = s.create("geo.box").unwrap();
        s.cook_all();
        let n = s.undo.len();
        let (ta, tb) = s.as_one_undo_step(|st| (st.ensure_transform(a).unwrap(), st.ensure_transform(b).unwrap()));
        assert_ne!((ta, tb), (a, b));
        assert_eq!(s.undo.len(), n + 1, "one entry for the whole drag");
        // One undo takes both transforms away again.
        assert!(s.undo());
        assert!(!s.graph.nodes.contains_key(&ta) && !s.graph.nodes.contains_key(&tb));
        assert_eq!(s.undo.len(), n);
        // Existing transforms cost one entry, not two.
        let t = s.ensure_transform(a).unwrap();
        let n = s.undo.len();
        s.as_one_undo_step(|st| {
            assert_eq!(st.ensure_transform(t).unwrap(), t);
        });
        assert_eq!(s.undo.len(), n + 1);
    }

    #[test]
    fn ensure_transform_adds_once() {
        let mut s = state();
        let b = s.create("geo.box").unwrap();
        s.cook_all();
        let t = s.ensure_transform(b).unwrap();
        assert_ne!(t, b);
        assert_eq!(s.selection, vec![t]);
        assert_eq!(s.ensure_transform(t).unwrap(), t);
        assert_eq!(
            s.graph.nodes[&t].params.get("pivot"),
            Some(&ParamValue::Vec3(glam::DVec3::ZERO))
        );
    }

    #[test]
    fn rename_rejects_duplicates() {
        let mut s = state();
        let a = s.create("geo.box").unwrap();
        s.clear_selection();
        let b = s.create("geo.box").unwrap();
        let taken = s.name(a).to_string();
        assert!(s.rename(b, &taken, 0.0).is_err());
        assert!(s.rename(b, "body", 0.0).is_ok());
        assert!(s.select_by_name("body"));
        assert_eq!(s.primary(), Some(b));
        for bad in ["../../escaped_dir", "C:\\x", "a/b", "what?", "x."] {
            assert!(s.rename(b, bad, 0.0).is_err(), "{bad}");
        }
        assert_eq!(s.name(b), "body");
    }

    /// Counts its cooks, for checking what re-cooks.
    struct CountOp(Arc<std::sync::atomic::AtomicUsize>);
    impl vernon_graph::NodeOp for CountOp {
        fn info(&self) -> NodeTypeInfo {
            NodeTypeInfo::new("test.count", "Count", Stage::Geometry)
                .output(vernon_graph::PortSpec::new("geo", DataKind::Geometry))
                .param(vernon_graph::ParamSpec::float("size", "Size", 1.0, 0.0, 10.0))
        }
        fn cook(&self, _: &vernon_graph::CookContext, _: &[Option<Data>], p: &vernon_graph::Params) -> vernon_graph::CookResult<Vec<Data>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(vec![Data::geometry(Geometry::make_box(glam::DVec3::splat(p.float("size")?)))])
        }
    }

    #[test]
    fn cooks_in_the_background_and_undo_keeps_untouched_results() {
        let cooks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut reg = build_registry();
        reg.add(CountOp(cooks.clone()));
        let mut s = AppState::new(reg);
        let counted = s.create("test.count").unwrap();
        s.clear_selection();
        let b = s.create("geo.box").unwrap();
        let wait = |s: &mut AppState| {
            let start = Instant::now();
            while s.cook_step() {
                assert!(start.elapsed().as_secs() < 60, "cook did not finish");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        assert!(s.cook_step(), "a cook starts on its own thread");
        assert!(s.cook_status().is_some_and(|st| st.busy && st.stale));
        wait(&mut s);
        assert!(s.cook_status().is_none());
        assert!(s.geometry(b).is_some() && s.geometry(counted).is_some());
        assert_eq!(cooks.load(Ordering::SeqCst), 1);
        // Edit the other node, then undo: the counting node is not cooked again.
        s.set_param(b, "size", ParamValue::Vec3(glam::DVec3::splat(5.0)), 0.0);
        wait(&mut s);
        assert!(s.undo());
        wait(&mut s);
        assert_eq!(cooks.load(Ordering::SeqCst), 1);
        // Colour and visibility are display only.
        s.set_hidden(b, true);
        s.set_color(b, [1, 2, 3]);
        assert!(!s.cook_step());
    }

    /// Passes its input on, counting cooks; has a save path, so it is a writer.
    struct WriteOp(Arc<std::sync::atomic::AtomicUsize>);
    impl vernon_graph::NodeOp for WriteOp {
        fn info(&self) -> NodeTypeInfo {
            NodeTypeInfo::new("test.write", "Write", Stage::Geometry)
                .input(vernon_graph::PortSpec::new("geo", DataKind::Geometry))
                .output(vernon_graph::PortSpec::new("geo", DataKind::Geometry))
                .param(vernon_graph::ParamSpec::path("file", "File", &["txt"], true))
        }
        fn cook(&self, _: &vernon_graph::CookContext, ins: &[Option<Data>], _: &vernon_graph::Params) -> vernon_graph::CookResult<Vec<Data>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(vec![Data::Geometry(vernon_graph::node::inputs::geometry(ins, 0)?)])
        }
    }

    #[test]
    fn writes_wait_for_the_edit_and_refused_wires_keep_the_old_one() {
        let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut reg = build_registry();
        reg.add(WriteOp(writes.clone()));
        let mut s = AppState::new(reg);
        let b = s.create("geo.box").unwrap();
        s.clear_selection();
        let w = s.create("test.write").unwrap();
        s.connect(b, 0, w, 0).unwrap();
        let wait = |s: &mut AppState| {
            let start = Instant::now();
            while s.cook_step() {
                assert!(start.elapsed().as_secs() < 60, "cook did not finish");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let settle = |s: &mut AppState| {
            std::thread::sleep(EDIT_SETTLE + std::time::Duration::from_millis(50));
            wait(s);
        };
        wait(&mut s);
        assert_eq!(writes.load(Ordering::SeqCst), 1, "no edit running: the writer cooks");
        // A drag: every frame changes the box, the writer keeps its result.
        for size in [20.0, 30.0, 40.0] {
            s.set_param_silent(b, "size", ParamValue::Vec3(glam::DVec3::splat(size)));
            wait(&mut s);
            assert!(s.editing() && s.outputs(w).is_some());
        }
        assert_eq!(writes.load(Ordering::SeqCst), 1, "nothing written during the drag");
        settle(&mut s);
        assert_eq!(writes.load(Ordering::SeqCst), 2, "written once the drag settled");
        assert!((s.geometry(w).unwrap().bounds().size().x - 40.0).abs() < 1e-9);

        // A refused wire (a loop) keeps the existing one and adds no undo step.
        let undo = s.undo.len();
        assert!(s.connect(w, 0, w, 0).is_err());
        assert!(s.connect(w, 0, b, 0).is_err(), "the box has no input");
        assert_eq!(s.graph.nodes[&w].inputs, vec![Some((b, 0))]);
        assert_eq!(s.undo.len(), undo);
    }

    #[test]
    fn run_switches_are_one_shot_and_never_saved_on() {
        let mut s = state();
        let solve = s.create("cfd.solve_steady").unwrap();
        s.set_param(solve, "run", ParamValue::Bool(true), 0.0);
        s.checkpoint(); // A history snapshot containing the pending request.
        s.cook_all();
        assert_eq!(s.graph.nodes[&solve].params.get("run"), Some(&ParamValue::Bool(false)));
        assert!(s.log.iter().any(|l| l.text.contains("Run now requested")));
        assert!(s.undo());
        assert_eq!(s.graph.nodes[&solve].params.get("run"), Some(&ParamValue::Bool(false)), "undo must not replay a consumed action");
        assert!(s.redo());
        assert_eq!(s.graph.nodes[&solve].params.get("run"), Some(&ParamValue::Bool(false)));
        s.set_param_silent(solve, "run", ParamValue::Bool(true));
        assert_eq!(s.graph.nodes[&solve].params.get("run"), Some(&ParamValue::Bool(true)), "explicit requests remain available");
        // Saved on by hand: the file opens with it off.
        s.graph.nodes.get_mut(&solve).unwrap().params.set("run", ParamValue::Bool(true));
        let text = s.to_vrn().unwrap();
        assert!(!text.contains("\"run\": true"), "{text}");
        let mut t = state();
        let text = text.replace("\"run\": false", "\"run\": true");
        // Defaults only: nothing chosen by the file, so it is trusted.
        t.load_vrn(&text).unwrap();
        assert!(t.trusted);
        let id = t.graph.find(s.name(solve)).unwrap();
        assert_eq!(t.graph.nodes[&id].params.get("run"), Some(&ParamValue::Bool(false)));
        // The file names where the programs live: not trusted, so Run is refused.
        t.load_vrn(&text.replace("\"bin_dir\": \"\"", "\"bin_dir\": \"C:/elsewhere/bin\"")).unwrap();
        assert!(!t.trusted && t.trust_prompt);
        assert!(t.trust_findings().iter().any(|l| l.contains("C:/elsewhere/bin")), "{:?}", t.trust_findings());
        t.set_param(id, "run", ParamValue::Bool(true), 0.0);
        t.cook_all();
        assert!(t.log.last().is_some_and(|l| l.error && l.text.contains("not trusted")));
        assert_eq!(t.graph.nodes[&id].params.get("run"), Some(&ParamValue::Bool(false)));
    }

    #[test]
    fn save_is_atomic_and_autosave_leaves_the_scene_alone() {
        let dir = std::env::temp_dir().join(format!("vernon-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("kit.vrn");
        let mut s = state();
        s.create("geo.box").unwrap();
        s.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        // no temporary file is left behind
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["kit.vrn".to_string()]);
        // an autosave of later edits goes next to the scene, not into it
        s.create("geo.box").unwrap();
        assert!(s.dirty);
        let auto = s.autosave().unwrap();
        assert_eq!(auto, dir.join("kit.vrn.autosave"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        assert!(s.dirty && s.path.as_deref() == Some(path.as_path()));
        // saving replaces the file in place and clears the recovery copy
        s.save(&path).unwrap();
        assert!(!auto.exists());
        assert_ne!(std::fs::read_to_string(&path).unwrap(), saved);
        // a failed write keeps the old file and reports the path
        assert!(write_atomic(&dir.join("missing").join("x.vrn"), b"x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn untrusted_scene_holds_writes_until_trusted() {
        let out = std::env::temp_dir().join(format!("vernon-trust-{}.stl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let path = serde_json::to_string(&out.display().to_string()).unwrap();
        let text = format!(
            r#"{{ "nodes": {{
                "0": {{ "type_id": "geo.box", "name": "b" }},
                "1": {{ "type_id": "geo.file_write", "name": "w", "inputs": [[0, 0]], "params": {{ "path": {path} }} }} }} }}"#
        );
        let mut s = state();
        s.load_vrn(&text).unwrap();
        assert!(!s.trusted && s.trust_prompt);
        assert!(s.trust_findings().iter().any(|l| l.contains("vernon-trust-")), "{:?}", s.trust_findings());
        s.cook_all();
        assert!(s.error_of(1).is_some_and(|e| e.contains("trust")), "{:?}", s.error_of(1));
        assert!(s.error_of(0).is_none());
        assert!(!out.exists());
        s.trust_scene();
        s.cook_all();
        assert!(s.error_of(1).is_none(), "{:?}", s.error_of(1));
        assert!(out.exists());
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn work_root_is_per_scene_and_follows_the_file() {
        let a = state();
        let b = state();
        let ra = a.graph.work_root.clone().unwrap();
        assert_ne!(Some(ra.clone()), b.graph.work_root);
        assert!(ra.starts_with(std::env::temp_dir()));
        let dir = std::env::temp_dir().join(format!("vernon-scene-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("panel.vrn");
        let mut s = state();
        s.create("geo.box").unwrap();
        s.save(&file).unwrap();
        assert_eq!(s.graph.work_root, Some(dir.join("panel.vrn.work")));
        let mut t = state();
        t.open(&file).unwrap();
        assert_eq!(t.graph.work_root, Some(dir.join("panel.vrn.work")));
        assert!(t.trusted, "a scene with nothing to start or write is trusted");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod operations_regression_tests {
    use super::*;

    #[test]
    fn export_refuses_import_original_before_any_write() {
        let dir = std::env::temp_dir().join(format!("vernon-ops-source-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("original.obj");
        let original = b"# imported original\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        std::fs::write(&path, original).unwrap();
        let mut state = AppState::new(crate::registry::build_registry());
        state.import(&path).unwrap();
        state.cook_all();
        assert!(state.export(&path).is_err(), "export must protect imported originals");
        assert_eq!(std::fs::read(&path).unwrap(), original);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}


#[cfg(test)]
mod durable_operation_tests {
    use super::*;
    use vernon_graph::{NodeOp, PortSpec, Stage};
    use std::sync::Condvar;

    struct BlockingNode {
        entered: Arc<AtomicBool>,
        release: Arc<(Mutex<bool>, Condvar)>,
    }
    impl NodeOp for BlockingNode {
        fn info(&self) -> NodeTypeInfo {
            NodeTypeInfo::new("test.blocking", "Blocking test", Stage::Geometry)
                .output(PortSpec::new("file", DataKind::File))
        }
        fn cook(&self, ctx: &vernon_graph::CookContext, _: &[Option<Data>], _: &vernon_graph::Params) -> CookResult<Vec<Data>> {
            std::fs::create_dir_all(&ctx.work_dir).unwrap();
            let partial = ctx.work_dir.join("partial.txt");
            std::fs::write(&partial, "retained diagnostic").unwrap();
            self.entered.store(true, Ordering::SeqCst);
            let (lock, wake) = &*self.release;
            let held = lock.lock().unwrap();
            let _held = wake.wait_while(held, |ready| !*ready).unwrap();
            Ok(vec![Data::File(partial)])
        }
    }
    type Blocked = (AppState, NodeId, Arc<(Mutex<bool>, Condvar)>);
    fn blocked_state() -> Blocked {
        let entered = Arc::new(AtomicBool::new(false));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let mut registry = crate::registry::build_registry();
        registry.add(BlockingNode { entered: entered.clone(), release: release.clone() });
        let mut state = AppState::new(registry);
        let id = state.create("test.blocking").unwrap();
        assert!(state.cook_step());
        let until = Instant::now();
        while !entered.load(Ordering::SeqCst) {
            assert!(until.elapsed().as_secs() < 10);
            std::thread::yield_now();
        }
        (state, id, release)
    }
    fn release_worker(release: &Arc<(Mutex<bool>, Condvar)>) {
        let (lock, wake) = &**release;
        *lock.lock().unwrap() = true;
        wake.notify_all();
    }

    #[test]
    fn cancellation_is_pending_until_the_native_worker_joins() {
        let (mut state, _, release) = blocked_state();
        let run = state.job.as_ref().unwrap().run_id.clone();
        state.stop_cook();
        assert_eq!(state.operations.get(&run).unwrap().state, ops::Status::CancellationRequested);
        assert!(state.cook_status().unwrap().busy);
        assert!(state.cook_step());
        assert_eq!(state.operations.get(&run).unwrap().state, ops::Status::Stopping);
        release_worker(&release);
        state.finish_job(true);
        let record = state.operations.get(&run).unwrap();
        assert_eq!(record.state, ops::Status::Cancelled);
        assert!(!record.output.actual_paths.is_empty());
        assert!(record.output.actual_paths[0].is_file());
        assert!(!record.output.promotable);
        assert!(state.results.is_empty());
    }

    #[test]
    fn an_uncancelled_old_revision_cannot_overwrite_the_current_document() {
        let (mut state, id, release) = blocked_state();
        let run = state.job.as_ref().unwrap().run_id.clone();
        state.touch();
        release_worker(&release);
        // Join without a frame requesting cancellation: freshness still guards it.
        state.finish_job(true);
        assert!(state.outputs(id).is_none());
        assert!(!state.operations.get(&run).unwrap().fresh);
    }

    #[test]
    fn explicit_queue_runs_fifo_in_new_attempt_directories() {
        let mut state = AppState::new(crate::registry::build_registry());
        state.create("geo.box").unwrap();
        let scene = std::env::temp_dir().join(format!("vernon-ops-fifo-{}.vrn", std::process::id()));
        // The test owns this name, and its work root starts unique per run.
        let scene = scene.with_file_name(format!("vernon-ops-fifo-{}.vrn", ops::fingerprint(state.document_identity().as_bytes())));
        state.save(&scene).unwrap();
        let first = state.queue_cook(None).unwrap();
        let second = state.queue_cook(Some(first.clone())).unwrap();
        assert!(state.cook_step());
        assert_eq!(state.job.as_ref().unwrap().run_id, first);
        state.finish_job(true);
        assert!(state.cook_step());
        assert_eq!(state.job.as_ref().unwrap().run_id, second);
        state.finish_job(true);
        assert_eq!(state.operations.records.len(), 2);
        assert!(state.operations.records.iter().all(|r| r.state == ops::Status::Succeeded));
        assert_ne!(state.operations.records[0].output.work_directory, state.operations.records[1].output.work_directory);
    }

    #[test]
    fn tool_configuration_rejects_busy_worker_without_mutation() {
        let (mut state, _, release) = blocked_state();
        let before = state.graph.to_json();
        assert!(state.configure_tool_path("not configured", "tools/program").unwrap_err().contains("stop"));
        assert_eq!(state.graph.to_json(), before);
        release_worker(&release);
        state.finish_job(true);
    }

    #[test]
    fn scene_replacement_keeps_the_stopping_worker_until_join() {
        let (mut state, _, release) = blocked_state();
        let run = state.job.as_ref().unwrap().run_id.clone();
        state.new_scene();
        assert!(state.job.is_some());
        assert!(state.cook_status().unwrap().stopped);
        assert_eq!(state.operations.get(&run).unwrap().state, ops::Status::Stopping);
        assert!(state.cook_step(), "new scene must wait for old worker termination");
        release_worker(&release);
        state.finish_job(true);
        assert_eq!(state.operations.get(&run).unwrap().state, ops::Status::Cancelled);
        assert!(state.results.is_empty());
        assert!(state.graph.nodes.is_empty());
    }

    #[test]
    fn proposal_revision_rejects_same_content_aba_and_preserves_trust_and_holds() {
        let mut state = AppState::new(crate::registry::build_registry());
        let id = state.create("geo.box").unwrap();
        let base = state.graph.to_json();
        let revision = state.document_revision();
        state.set_param(id, "size", ParamValue::Vec3(glam::DVec3::splat(7.0)), 0.0);
        assert!(state.undo());
        assert_eq!(state.graph.to_json(), base);
        assert!(state.apply_agent_proposal(revision, &base, &base).is_err());
        state.graph.held.insert(id, "held pending explicit review".into());
        state.trusted = false;
        let mut proposal = state.graph.clone();
        proposal.nodes.get_mut(&id).unwrap().name = "reviewed".into();
        let undo_count = state.undo.len();
        state.apply_agent_proposal(state.document_revision(), &base, &proposal.to_json()).unwrap();
        assert_eq!(state.undo.len(), undo_count + 1);
        assert!(state.graph.held.contains_key(&id));
        assert!(!state.trusted);
        assert!(state.undo());
        assert!(state.graph.held.contains_key(&id));
        assert_eq!(state.graph.to_json(), base);
        assert!(!state.trusted);
        let identity = state.document_identity().to_owned();
        let revision = state.document_revision();
        state.new_scene();
        assert_ne!(state.document_identity(), identity);
        assert!(state.document_revision() > revision);
    }
}

#[cfg(test)]
mod operation_recovery_tests {
    use super::*;
    #[test]
    fn saved_scene_discovers_interruption_and_requires_explicit_rerun() {
        let mut state = AppState::new(crate::registry::build_registry());
        state.create("geo.box").unwrap();
        let file = std::env::temp_dir().join(format!("vernon-ops-recover-{}.vrn", ops::fingerprint(state.document_identity().as_bytes())));
        state.save(&file).unwrap();
        let original = state.queue_cook(None).unwrap();
        // Leave a pending intent, exactly what a restart must not replay.
        drop(state);
        let mut reopened = AppState::new(crate::registry::build_registry());
        reopened.open(&file).unwrap();
        assert!(reopened.operations.recovery_required);
        assert_eq!(reopened.operations.get(&original).unwrap().state, ops::Status::Interrupted);
        assert!(!reopened.cook_step());
        assert!(reopened.job.is_none());
        let rerun = reopened.queue_cook(Some(original.clone())).unwrap();
        assert_ne!(rerun, original);
        assert!(reopened.cook_step());
        reopened.finish_job(true);
        assert_eq!(reopened.operations.get(&rerun).unwrap().state, ops::Status::Succeeded);
        assert_eq!(reopened.operations.get(&rerun).unwrap().parent_run_id, Some(original));
    }

    #[test]
    fn untitled_durable_queue_is_disabled_without_losing_manual_cook() {
        let mut state = AppState::new(crate::registry::build_registry());
        let node = state.create("geo.box").unwrap();
        assert!(state.queue_cook(None).unwrap_err().contains("save"));
        state.cook_all();
        assert!(state.geometry(node).is_some());
        assert_eq!(state.operations.records.len(), 1);
    }
}

#[cfg(test)]
mod queued_file_output_tests {
    use super::*;
    struct Writer;
    impl vernon_graph::NodeOp for Writer {
        fn info(&self) -> NodeTypeInfo {
            NodeTypeInfo::new("test.versioned_writer", "Versioned test writer", vernon_graph::Stage::Geometry)
                .output(vernon_graph::PortSpec::new("file", DataKind::File))
        }
        fn cook(&self, ctx: &vernon_graph::CookContext, _: &[Option<Data>], _: &vernon_graph::Params) -> CookResult<Vec<Data>> {
            std::fs::create_dir_all(&ctx.work_dir).unwrap();
            let path = ctx.work_dir.join("output.txt");
            std::fs::write(&path, "actual product").unwrap();
            Ok(vec![Data::File(path)])
        }
    }
    #[test]
    fn explicit_rerun_rechecks_identity_before_invalidating_derived_file_cache() {
        let mut registry = crate::registry::build_registry();
        registry.add(Writer);
        let mut state = AppState::new(registry);
        let id = state.create("test.versioned_writer").unwrap();
        let scene = std::env::temp_dir().join(format!("vernon-ops-filequeue-{}.vrn", ops::fingerprint(state.document_identity().as_bytes())));
        state.save(&scene).unwrap();
        state.cook_all();
        let old_path = match &state.outputs(id).unwrap()[0] { Data::File(path) => path.clone(), _ => unreachable!() };
        let rerun = state.queue_cook(None).unwrap();
        assert!(state.cook_step());
        assert_eq!(state.job.as_ref().unwrap().run_id, rerun, "cache invalidation must not invalidate its own reviewed queue identity");
        state.finish_job(true);
        let new_path = match &state.outputs(id).unwrap()[0] { Data::File(path) => path.clone(), _ => unreachable!() };
        assert_ne!(old_path, new_path);
        assert!(new_path.to_string_lossy().contains(&rerun));
        assert_eq!(std::fs::read_to_string(old_path).unwrap(), "actual product");
    }
}

#[cfg(test)]
mod tool_configuration_tests {
    use super::*;
    #[test]
    fn configuration_disarms_existing_actions_in_exactly_one_undo_step() {
        let mut state = AppState::new(crate::registry::build_registry());
        let node = state.create("fea.solve_external").unwrap();
        state.set_param_silent(node, "run", ParamValue::Bool(true));
        let tool = state.external_tools().into_iter().find(|group| group.nodes.iter().any(|(id, _, _)| *id == node)).unwrap();
        let old = state.graph.to_json();
        let undo = state.undo.len();
        assert_eq!(state.configure_tool_path(&tool.tool, "tools/solver").unwrap(), 1);
        assert_eq!(state.graph.nodes[&node].params.get("run"), Some(&ParamValue::Bool(false)));
        assert_eq!(state.graph.nodes[&node].params.str("exe_path").unwrap(), "tools/solver");
        assert_eq!(state.undo.len(), undo + 1);
        assert!(state.undo());
        assert_eq!(state.graph.to_json(), old);
        let current = state.graph.nodes[&node].params.str("exe_path").unwrap().to_string();
        let undo = state.undo.len();
        assert_eq!(state.configure_tool_path(&tool.tool, &current).unwrap(), 0);
        assert_eq!(state.graph.nodes[&node].params.get("run"), Some(&ParamValue::Bool(false)));
        assert_eq!(state.undo.len(), undo + 1, "unchanged path still disarms action as one step");
    }
}

#[cfg(test)]
mod durable_source_guard_tests {
    use super::*;
    #[test]
    fn imported_journal_survives_cook_and_save_without_mutation() {
        let mut state = AppState::new(crate::registry::build_registry());
        let dir = std::env::temp_dir().join(format!("vernon-source-journal-{}", ops::fingerprint(state.document_identity().as_bytes())));
        let scene = dir.join("scene.vrn");
        let work = scene_work_root(&scene);
        let journal = work.join("operations/queue.json");
        std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
        let original = br#"{"schema_version":1,"records":[],"recovery_required":false}"#;
        std::fs::write(&journal, original).unwrap();
        state.import(&journal).unwrap();
        state.graph.work_root = Some(work.clone());
        state.cook_all();
        assert_eq!(std::fs::read(&journal).unwrap(), original);
        assert!(state.operations_error.as_ref().unwrap().contains("source"));
        assert!(!work.join("operations/queue.lock").exists());
        assert!(state.save(&scene).is_err());
        assert_eq!(std::fs::read(&journal).unwrap(), original);
        assert!(!scene.exists());
    }

    #[test]
    fn atomic_temp_collision_never_truncates_or_removes_original() {
        let dir = std::env::temp_dir().join(format!("vernon-source-temp-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let original = dir.join("source.txt");
        let target = dir.join("output.txt");
        let collision = dir.join(format!(".output.txt.{}.tmp", std::process::id()));
        std::fs::write(&original, "original bytes").unwrap();
        std::fs::hard_link(&original, &collision).unwrap();
        write_atomic(&target, b"new product").unwrap();
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "original bytes");
        assert_eq!(std::fs::read_to_string(&collision).unwrap(), "original bytes");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new product");
        std::fs::remove_file(target).unwrap();
        std::fs::remove_file(collision).unwrap();
        std::fs::remove_file(original).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

#[cfg(test)]
mod pending_action_cancellation_tests {
    use super::*;
    #[test]
    fn cancelled_pending_action_never_falls_through_to_automatic_execution() {
        let mut state = AppState::new(crate::registry::build_registry());
        let node = state.create("fea.solve_external").unwrap();
        state.set_param_silent(node, "run", ParamValue::Bool(true));
        state.checkpoint(); // Armed snapshot must not survive cancellation.
        let scene = std::env::temp_dir().join(format!("vernon-pending-action-{}.vrn", ops::fingerprint(state.document_identity().as_bytes())));
        state.save(&scene).unwrap();
        let run = state.queue_cook(None).unwrap();
        state.cancel_operation(&run).unwrap();
        assert_eq!(state.operations.get(&run).unwrap().state, ops::Status::Cancelled);
        assert_eq!(state.graph.nodes[&node].params.get("run"), Some(&ParamValue::Bool(false)));
        assert!(!state.cook_step(), "cancelled intent must not spawn a replacement auto-cook");
        assert!(state.job.is_none());
        assert_eq!(state.operations.records.len(), 1);
        assert!(state.undo());
        assert_eq!(state.graph.nodes[&node].params.get("run"), Some(&ParamValue::Bool(false)), "undo cannot rearm a cancelled request");
        assert!(state.redo());
        assert_eq!(state.graph.nodes[&node].params.get("run"), Some(&ParamValue::Bool(false)));
    }
}
