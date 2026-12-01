//! Local preferences. Credentials and model connection details are never persisted here.
use super::workflow::probes::Tool;
use super::{
    capabilities::{Discovery, DiscoveryState},
    workflow, VernonApp,
};
use crate::theme;
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use vernon_graph::ParamValue;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub ui_scale: f32,
    pub reduced_motion: bool,
    pub workspace: String,
    pub onboarding_dismissed: bool,
    pub tools: BTreeMap<String, String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            reduced_motion: true,
            workspace: "aerospace".into(),
            onboarding_dismissed: false,
            tools: BTreeMap::new(),
        }
    }
}
impl Preferences {
    fn normalize(&mut self) {
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(0.75, 2.0)
        } else {
            1.0
        };
        if !matches!(self.workspace.as_str(), "legacy" | "aerospace") {
            self.workspace = "aerospace".into();
        }
    }
    pub fn load() -> Self {
        let mut prefs = crate::hotkeys::config_dir()
            .and_then(|d| std::fs::File::open(d.join("workspace.json")).ok())
            .and_then(Self::read)
            .unwrap_or_default();
        prefs.normalize();
        prefs
    }
    fn read(reader: impl Read) -> Option<Self> {
        serde_json::from_slice(&read_bounded(reader)?).ok()
    }
    pub fn save(&self) -> Result<(), String> {
        let dir =
            crate::hotkeys::config_dir().ok_or("No user configuration directory is available")?;
        std::fs::create_dir_all(&dir)
            .map_err(|_| "Could not create user configuration directory")?;
        let path = dir.join("workspace.json");
        let existing = std::fs::File::open(&path)
            .ok()
            .and_then(read_bounded);
        let bytes = self.merged_json(existing.as_deref())?;
        crate::state::write_atomic(&path, &bytes)
    }
    /// `workspace.json` is shared with the shell's layout save: set only the
    /// fields F owns and keep every other field already in the file.
    fn merged_json(&self, existing: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let mut merged = existing
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        let ours = serde_json::to_value(self)
            .map_err(|_| "Could not encode workspace preferences")?;
        if let (Some(target), serde_json::Value::Object(fields)) = (merged.as_object_mut(), ours) {
            target.extend(fields);
        }
        serde_json::to_vec_pretty(&merged)
            .map_err(|_| "Could not encode workspace preferences".into())
    }
}
/// At most 64 KiB; a larger file is refused rather than truncated.
fn read_bounded(mut reader: impl Read) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(64 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= 64 * 1024).then_some(bytes)
}
#[derive(Clone, Copy)]
pub struct ConnectionBridge {
    pub read: fn(&VernonApp) -> (String, String),
    pub apply: fn(&mut VernonApp, String, String) -> Result<(), String>,
}
#[derive(Default)]
pub struct SettingsState {
    pub open: bool,
    pub preferences: Preferences,
    pub message: String,
    pub connection: Option<ConnectionBridge>,
    pub endpoint: String,
    pub model: String,
    connection_loaded: bool,
}
pub fn initialize(cc: &eframe::CreationContext<'_>) -> workflow::GuidedState {
    let preferences = Preferences::load();
    cc.egui_ctx.set_zoom_factor(preferences.ui_scale);
    cc.egui_ctx.style_mut(|s| {
        if preferences.reduced_motion {
            s.animation_time = 0.0;
        }
    });
    let mut state = workflow::GuidedState::default();
    state.onboarding.open = !preferences.onboarding_dismissed;
    state.settings.preferences = preferences;
    for tool in Tool::ALL {
        if let Some(path) = state
            .settings
            .preferences
            .tools
            .get(tool.key())
            .filter(|path| !path.trim().is_empty())
        {
            state.discoveries.insert(
                tool.key().into(),
                Discovery {
                    state: DiscoveryState::Configured,
                    checked_unix_ms: None,
                    evidence: "Saved path restored; availability has not been checked this session"
                        .into(),
                    identity: path.trim().into(),
                },
            );
        }
    }
    if let Some(rs) = &cc.wgpu_render_state {
        let info = rs.adapter.get_info();
        state.discoveries.insert(
            "gpu".into(),
            Discovery {
                state: DiscoveryState::Verified,
                checked_unix_ms: Some(super::workflow::probes::now_ms()),
                evidence: format!("{}; {:?}; {:?}", info.name, info.backend, info.device_type),
                identity: info.name,
            },
        );
    } else {
        state.discoveries.insert(
            "gpu".into(),
            Discovery {
                state: DiscoveryState::Missing,
                checked_unix_ms: Some(super::workflow::probes::now_ms()),
                evidence: "No graphics adapter supplied; painter fallback is active".into(),
                identity: String::new(),
            },
        );
    }
    state
}

pub fn show(app: &mut VernonApp, ctx: &egui::Context) {
    if !app.guided.settings.open {
        app.guided.settings.connection_loaded = false;
        return;
    }
    if !app.guided.settings.connection_loaded {
        if let Some(bridge) = app.guided.settings.connection {
            let (endpoint, model) = (bridge.read)(app);
            app.guided.settings.endpoint = endpoint;
            app.guided.settings.model = model;
            app.guided.settings.connection_loaded = true;
        }
    }
    let mut open = true;
    egui::Window::new("Settings").open(&mut open).default_width(540.0).vscroll(true).show(ctx, |ui| {
        ui.heading("Workspace");
        ui.horizontal(|ui| {
            ui.label("Layout");
            let layout = &mut app.guided.settings.preferences.workspace;
            ui.selectable_value(layout, "aerospace".into(), "Aerospace");
            ui.selectable_value(layout, "legacy".into(), "Legacy");
        });
        let prefs = &mut app.guided.settings.preferences;
        if ui.add(egui::Slider::new(&mut prefs.ui_scale, 0.75..=2.0).text("UI scale")).changed() { ctx.set_zoom_factor(prefs.ui_scale); }
        if ui.checkbox(&mut prefs.reduced_motion, "Reduced motion").changed() { ctx.style_mut(|s| s.animation_time = if prefs.reduced_motion { 0.0 } else { 0.1 }); }
        ui.label("Geometry: millimetres · Z up. Physics reports carry explicit SI units.");
        if ui.add_enabled(app.st.primary().is_some(), egui::Button::new("Add import unit conversion")).on_disabled_hover_text("Import or select geometry first").clicked() { app.add_modifier("capture.set_units"); }
        ui.label("Edit the keymap JSON file and restart to apply shortcut changes.");
        ui.label(format!("Keymap: {}", crate::hotkeys::config_dir().map(|d| d.join("keymap.json").display().to_string()).unwrap_or_else(|| "configuration directory unavailable".into())));
        if ui.button("View active shortcuts").clicked() { app.show.shortcuts = true; }
        ui.separator();
        ui.heading("Agent connection");
        ui.label("Connection changes are local; no network probe is sent. Credentials stay in the AI panel.");
        ui.label("Endpoint");
        ui.add_enabled(app.guided.settings.connection.is_some(), egui::TextEdit::singleline(&mut app.guided.settings.endpoint));
        ui.label("Model");
        ui.add_enabled(app.guided.settings.connection.is_some(), egui::TextEdit::singleline(&mut app.guided.settings.model));
        if app.guided.settings.connection.is_none() { ui.label("Agent settings adapter unavailable; use the AI panel in this build."); }
        let bridge = app.guided.settings.connection;
        if ui.add_enabled(bridge.is_some(), egui::Button::new("Apply agent connection")).on_disabled_hover_text("Agent connection adapter is unavailable in this build; use the AI panel.").clicked() {
            let endpoint = app.guided.settings.endpoint.clone();
            let model = app.guided.settings.model.clone();
            if let Some(bridge) = bridge {
                app.guided.settings.message = match (bridge.apply)(app, endpoint, model) { Ok(()) => "Agent connection updated".into(), Err(e) => e };
            }
        }
        if ui.button("Open AI panel").clicked() { app.show.agent = true; }
        ui.separator();
        ui.heading("External program locations");
        ui.label("Saving a path does not verify a tool. Probes query help/version only. A configured executable is trusted code on this computer.");
        for tool in Tool::ALL {
            ui.push_id(tool.key(), |ui| {
                ui.label(tool.label());
                let path = app.guided.settings.preferences.tools.entry(tool.key().into()).or_default();
                if ui.add(egui::TextEdit::singleline(path).hint_text(tool.program()).desired_width(f32::INFINITY)).changed() {
                    app.guided.discoveries.insert(tool.key().into(), Discovery { state: DiscoveryState::Configured, checked_unix_ms: None, evidence: "Path changed; run discovery again".into(), identity: path.clone() });
                }
                if tool != Tool::Wsl && tool != Tool::Airflow && ui.button("Apply path to matching scene nodes").clicked() {
                    let path = path.trim().to_string();
                    app.guided.settings.message = match apply_tool_path(&mut app.st, tool.key(), &path) { Ok(count) => format!("Updated {count} scene node path(s); discovery must be run separately"), Err(reason) => reason };
                }
            });
        }
        ui.label(RichText::new("The airflow probe uses a subsystem launcher path and queries foamVersion. Existing scene runner settings remain in the Inspector.").small().color(theme::TEXT_DIM));
        if ui.button("Open discovery checks").clicked() { app.guided.onboarding.open = true; }
        if ui.button("Save workspace preferences").clicked() {
            app.guided.settings.message = match app.guided.settings.preferences.save() { Ok(()) => "Workspace preferences saved".into(), Err(e) => e };
        }
        ui.label(&app.guided.settings.message);
    });
    app.guided.settings.open = open;
}

fn apply_tool_path(
    st: &mut crate::state::AppState,
    tool: &str,
    path: &str,
) -> Result<usize, String> {
    if st.cook_status().is_some_and(|status| status.busy) {
        return Err("wait for the cook worker to stop before changing a program path".into());
    }
    let targets = st
        .external_tools()
        .into_iter()
        .find(|group| group.tool == tool)
        .ok_or("this program has no configurable node path in the current scene")?
        .nodes;
    let mut actions = Vec::new();
    for (id, _, _) in &targets {
        let Some(info) = st.info(*id) else {
            continue;
        };
        for spec in &info.params {
            if spec.action
                && matches!(
                    st.graph.nodes[id].params.get(&spec.name),
                    Some(ParamValue::Bool(true))
                )
            {
                actions.push((*id, spec.name.clone()));
            }
        }
    }
    if actions.is_empty() && targets.iter().all(|(_, _, current)| current == path) {
        return Ok(0);
    }
    Ok(st.as_one_undo_step(|state| {
        for (id, name) in actions {
            state.set_param_silent(id, &name, ParamValue::Bool(false));
        }
        state.set_tool_path(tool, path)
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preference_normalization_keeps_known_layouts_and_finite_scale() {
        let mut p = Preferences {
            ui_scale: f32::NAN,
            workspace: "unrecognized".into(),
            ..Default::default()
        };
        p.normalize();
        assert_eq!(p.ui_scale, 1.0);
        assert_eq!(p.workspace, "aerospace");
        let text = serde_json::to_string(&p).unwrap();
        assert!(!text.contains("endpoint") && !text.contains("key") && !text.contains("model"));
    }
    #[test]
    fn changing_a_program_path_disarms_execution_as_one_undo_step() {
        let mut st = crate::state::AppState::new(crate::registry::build_registry());
        let node = st.create("fea.solve_external").unwrap();
        st.set_param_silent(node, "run", ParamValue::Bool(true));
        assert_eq!(
            apply_tool_path(&mut st, Tool::Structure.key(), "configured-solver").unwrap(),
            1
        );
        assert_eq!(
            st.graph.nodes[&node].params.get("run"),
            Some(&ParamValue::Bool(false))
        );
        assert_eq!(
            st.graph.nodes[&node].params.str("exe_path").unwrap(),
            "configured-solver"
        );
        st.undo();
        assert_eq!(
            st.graph.nodes[&node].params.get("run"),
            Some(&ParamValue::Bool(true))
        );
        assert_eq!(st.graph.nodes[&node].params.str("exe_path").unwrap(), "");
    }
    #[test]
    fn saving_keeps_fields_written_by_other_owners() {
        let prefs = Preferences {
            workspace: "legacy".into(),
            ui_scale: 1.25,
            ..Default::default()
        };
        let existing = br#"{"workspace": "aerospace", "shell_extra": {"a": 1}}"#;
        let out: serde_json::Value =
            serde_json::from_slice(&prefs.merged_json(Some(existing)).unwrap()).unwrap();
        assert_eq!(out["shell_extra"]["a"], 1);
        assert_eq!(out["workspace"], "legacy");
        assert_eq!(out["ui_scale"], 1.25);
        for bad in [None, Some(&b"not json"[..]), Some(&b"[1]"[..])] {
            let out: serde_json::Value =
                serde_json::from_slice(&prefs.merged_json(bad).unwrap()).unwrap();
            assert_eq!(out["workspace"], "legacy");
        }
    }
    #[test]
    fn oversized_preferences_stop_reading_at_the_limit() {
        let mut reader = std::io::Cursor::new(vec![b' '; 128 * 1024]);
        assert!(Preferences::read(&mut reader).is_none());
        assert!(reader.position() <= 64 * 1024 + 1);
    }
}
