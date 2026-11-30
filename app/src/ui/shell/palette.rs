//! Ctrl+K command palette: one searchable list of every keyboard action,
//! every menu entry, every node type (add / add as modifier), the listener
//! commands and the shell destinations. Building and filtering the list is
//! pure (no egui) so it is unit-tested; drawing and running it live in
//! [`super`].

use vernon_graph::DataKind;

use super::{Route, Workspace};
use crate::hotkeys::{self, Action, ACTION_NAMES};
use crate::state::AppState;
use crate::ui::{PanelTab, Utility};

/// Menu entries that are not keyboard actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCmd {
    SaveAs,
    Trust,
    Import,
    Export,
    Exit,
    CookAll,
    DemoReplace,
    DemoCopy,
    Gates,
    Reports,
    Shortcuts,
    CleanRoom,
    About,
    ListenerHelp,
    OrbitTurntable,
    OrbitTrackball,
    ToggleRibbon,
    ResetLayout,
    ToggleExplorer,
    ToggleRail,
    InspectorTab,
    AiTab,
    NodeEditorWindow,
}

/// Every menu command, in menu order (the tests check each one is listed).
pub const MENU: &[(MenuCmd, &str, &str)] = &[
    (MenuCmd::SaveAs, "Save As…", "File"),
    (MenuCmd::Trust, "Trust Scene…", "File"),
    (MenuCmd::Import, "Import Mesh…", "File"),
    (MenuCmd::Export, "Export Selected…", "File"),
    (MenuCmd::Exit, "Exit", "File"),
    (MenuCmd::CookAll, "Cook All", "Pipeline"),
    (MenuCmd::DemoReplace, "Replace Scene with Demo", "Pipeline"),
    (MenuCmd::DemoCopy, "Add Demo Copy", "Pipeline"),
    (MenuCmd::Gates, "Gate Dashboard", "Pipeline"),
    (MenuCmd::Reports, "Report Viewer", "Pipeline"),
    (MenuCmd::NodeEditorWindow, "Node Editor", "Pipeline"),
    (MenuCmd::OrbitTurntable, "Orbit: Turntable (keeps Z up)", "Views"),
    (MenuCmd::OrbitTrackball, "Orbit: Trackball", "Views"),
    (MenuCmd::ToggleRibbon, "Show / Hide Ribbon (classic layout)", "Views"),
    (MenuCmd::ResetLayout, "Reset Viewport Layout", "Views"),
    (MenuCmd::ToggleExplorer, "Show / Hide Scene Explorer", "Views"),
    (MenuCmd::ToggleRail, "Show / Hide Navigation Rail", "Views"),
    (MenuCmd::InspectorTab, "Open Inspector", "Views"),
    (MenuCmd::AiTab, "Open AI Assistant", "Views"),
    (MenuCmd::Shortcuts, "Keyboard Shortcuts", "Help"),
    (MenuCmd::CleanRoom, "Clean-Room Notice", "Help"),
    (MenuCmd::ListenerHelp, "Listener Commands", "Help"),
    (MenuCmd::About, "About Vernon", "Help"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    Action(Action),
    Menu(MenuCmd),
    /// Create a node of this registry type.
    Create(String),
    /// Add this registry type on top of the selected object's stack.
    Modifier(String),
    /// Run one listener line.
    Listener(String),
    Route(Route),
    Panel(PanelTab),
    Utility(Utility),
    Workspace(Workspace),
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub label: String,
    /// Group shown beside the label (menu, stage, "Listener"…).
    pub detail: String,
    pub shortcut: String,
    pub cmd: Cmd,
    /// `Err(reason)` when it cannot run now; shown disabled with the reason.
    pub enabled: Result<(), String>,
}

impl Entry {
    fn new(label: impl Into<String>, detail: impl Into<String>, cmd: Cmd) -> Self {
        Self {
            label: label.into(),
            detail: detail.into(),
            shortcut: String::new(),
            cmd,
            enabled: Ok(()),
        }
    }
}

/// Text the user typed after `>`: a raw listener line.
pub fn listener_line(query: &str) -> Option<&str> {
    query.trim_start().strip_prefix('>').map(str::trim)
}

fn action_label(a: Action) -> &'static str {
    hotkeys::BINDINGS.iter().find(|(_, b, _)| *b == a).map_or("", |(_, _, t)| *t)
}

const UTILITIES: &[(Utility, &str)] = &[
    (Utility::Measure, "Measure"),
    (Utility::Reports, "Reports"),
    (Utility::Statistics, "Statistics"),
    (Utility::Listener, "Listener"),
    (Utility::CleanRoom, "Clean-Room"),
    (Utility::Units, "Units and Checks"),
    (Utility::ExternalTools, "External Tools"),
];

/// The full command list for the current document.
pub fn entries(st: &AppState, workspace: Workspace) -> Vec<Entry> {
    let mut out = Vec::new();
    let selected = st.primary().is_some();
    // Keyboard actions, with the chord in effect.
    for (_, a) in ACTION_NAMES {
        let mut e = Entry::new(action_label(*a), "Action", Cmd::Action(*a));
        e.shortcut = hotkeys::shortcut_for(*a);
        out.push(e);
    }
    for (m, label, menu) in MENU {
        let mut e = Entry::new(*label, *menu, Cmd::Menu(*m));
        e.enabled = match m {
            MenuCmd::Export if !selected => Err("select an object to export".into()),
            MenuCmd::Trust if st.trusted => Err("this scene is already trusted".into()),
            MenuCmd::ToggleRibbon if workspace == Workspace::Aerospace => {
                Err("the ribbon belongs to the classic layout; use \"add <type>\" here".into())
            }
            MenuCmd::ToggleRail if workspace == Workspace::Legacy => Err("the classic layout has no rail".into()),
            _ => Ok(()),
        };
        out.push(e);
    }
    for (r, label) in Route::ALL.iter().map(|r| (*r, r.label())) {
        out.push(Entry::new(format!("Go to {label}"), "Navigate", Cmd::Route(r)));
    }
    for tab in PanelTab::ALL {
        out.push(Entry::new(format!("Inspector: {}", tab.shell_label()), "Panel", Cmd::Panel(tab)));
    }
    for (u, label) in UTILITIES {
        out.push(Entry::new(format!("Utility: {label}"), "Panel", Cmd::Utility(*u)));
    }
    for (w, label) in [(Workspace::Aerospace, "Use the aerospace workspace layout"), (Workspace::Legacy, "Use the classic workspace layout")] {
        let mut e = Entry::new(label, "Settings", Cmd::Workspace(w));
        if w == workspace {
            e.enabled = Err("already in use".into());
        }
        out.push(e);
    }
    // Every node type: create it, and add it as a modifier when it takes a
    // geometry-like first input (the same filter as the Modifiers menu).
    for info in st.registry.types() {
        let stage = info.stage.label();
        out.push(Entry::new(format!("Add {}", info.label), format!("Create · {stage} · {}", info.id), Cmd::Create(info.id.clone())));
        if info.inputs.first().is_some_and(|p| p.kind != DataKind::Report) {
            let mut e = Entry::new(format!("Add modifier {}", info.label), format!("Modifiers · {stage} · {}", info.id), Cmd::Modifier(info.id.clone()));
            if !selected {
                e.enabled = Err("select an object first".into());
            }
            out.push(e);
        }
    }
    // Listener commands without arguments, and select-by-name per node.
    for (line, label) in [
        ("cook", "Cook (re-cook every node)"),
        ("bypass", "Toggle bypass of the current stack entry"),
        ("types", "List node types"),
        ("objects", "List objects"),
        ("help", "Listener help"),
    ] {
        out.push(Entry::new(format!("Listener: {label}"), format!("Listener · {line}"), Cmd::Listener(line.into())));
    }
    for id in st.graph.nodes.keys() {
        let name = st.name(*id);
        out.push(Entry::new(format!("Select {name}"), "Listener · select", Cmd::Listener(format!("select {name}"))));
    }
    out
}

/// Score of one entry for `query` (higher is better), `None` when some word
/// of the query is in neither the label nor the detail.
pub fn score(e: &Entry, query: &str) -> Option<i32> {
    let label = e.label.to_lowercase();
    let hay = format!("{label} {} {}", e.detail.to_lowercase(), e.shortcut.to_lowercase());
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let mut s = 0;
    for w in q.split_whitespace() {
        if !hay.contains(w) {
            return None;
        }
        if label.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w)) {
            s += 3;
        } else if label.contains(w) {
            s += 2;
        } else {
            s += 1;
        }
    }
    if label.starts_with(&q) {
        s += 10;
    }
    if e.enabled.is_err() {
        s -= 1;
    }
    Some(s)
}

/// Indices of the entries matching `query`, best first (stable on ties).
pub fn filter(entries: &[Entry], query: &str) -> Vec<usize> {
    let mut hits: Vec<(i32, usize)> = entries.iter().enumerate().filter_map(|(i, e)| score(e, query).map(|s| (s, i))).collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.into_iter().map(|(_, i)| i).collect()
}

/// Open/closed state, query and highlighted row.
#[derive(Debug, Default)]
pub struct Palette {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    /// The text box takes the keyboard on the next draw.
    pub focus: bool,
}

impl Palette {
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Move the highlight by `delta`, wrapping over `n` rows.
    pub fn step(&mut self, delta: i32, n: usize) {
        if n == 0 {
            self.selected = 0;
            return;
        }
        let i = self.selected.min(n - 1) as i64 + delta as i64;
        self.selected = i.rem_euclid(n as i64) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::build_registry;

    fn st() -> AppState {
        AppState::new(build_registry())
    }

    #[test]
    fn every_action_menu_entry_type_and_destination_is_listed() {
        let st = st();
        let all = entries(&st, Workspace::Aerospace);
        for (_, a) in ACTION_NAMES {
            assert!(all.iter().any(|e| e.cmd == Cmd::Action(*a)), "{a:?}");
        }
        for (m, _, _) in MENU {
            assert!(all.iter().any(|e| e.cmd == Cmd::Menu(*m)), "{m:?}");
        }
        for r in Route::ALL {
            assert!(all.iter().any(|e| e.cmd == Cmd::Route(r)), "{r:?}");
        }
        for t in PanelTab::ALL {
            assert!(all.iter().any(|e| e.cmd == Cmd::Panel(t)), "{t:?}");
        }
        for (u, _) in UTILITIES {
            assert!(all.iter().any(|e| e.cmd == Cmd::Utility(*u)), "{u:?}");
        }
        for info in st.registry.types() {
            assert!(all.iter().any(|e| e.cmd == Cmd::Create(info.id.clone())), "{}", info.id);
        }
        assert!(all.iter().any(|e| e.cmd == Cmd::Listener("cook".into())));
        // Labels are never empty.
        assert!(all.iter().all(|e| !e.label.trim().is_empty()));
    }

    #[test]
    fn shortcuts_shown_are_the_keymap_in_effect() {
        let all = entries(&st(), Workspace::Aerospace);
        let pal = all.iter().find(|e| e.cmd == Cmd::Action(Action::CommandPalette)).unwrap();
        assert_eq!(pal.shortcut, "Ctrl+K");
        let undo = all.iter().find(|e| e.cmd == Cmd::Action(Action::Undo)).unwrap();
        assert_eq!(undo.shortcut, "Ctrl+Z");
        assert_eq!(undo.label, "Undo scene change");
    }

    #[test]
    fn commands_that_cannot_run_say_why() {
        let st = st();
        let all = entries(&st, Workspace::Aerospace);
        let export = all.iter().find(|e| e.cmd == Cmd::Menu(MenuCmd::Export)).unwrap();
        assert_eq!(export.enabled, Err("select an object to export".into()));
        let modifier = all.iter().find(|e| matches!(e.cmd, Cmd::Modifier(_))).unwrap();
        assert!(modifier.enabled.is_err());
        let same = all.iter().find(|e| e.cmd == Cmd::Workspace(Workspace::Aerospace)).unwrap();
        assert!(same.enabled.is_err());
        let other = all.iter().find(|e| e.cmd == Cmd::Workspace(Workspace::Legacy)).unwrap();
        assert!(other.enabled.is_ok());
    }

    #[test]
    fn search_finds_by_words_and_ranks_prefixes_first() {
        let st = st();
        let all = entries(&st, Workspace::Aerospace);
        let hits = filter(&all, "add box");
        assert!(!hits.is_empty());
        assert_eq!(all[hits[0]].cmd, Cmd::Create("geo.box".into()), "{:?}", all[hits[0]]);
        let hits = filter(&all, "undo");
        assert_eq!(all[hits[0]].cmd, Cmd::Action(Action::Undo));
        assert!(filter(&all, "zzzz no such thing").is_empty());
        // Searching by the chord works too.
        let hits = filter(&all, "ctrl+k");
        assert!(hits.iter().any(|i| all[*i].cmd == Cmd::Action(Action::CommandPalette)));
        // An empty query lists everything in order.
        assert_eq!(filter(&all, "  ").len(), all.len());
        assert_eq!(filter(&all, "")[0], 0);
    }

    #[test]
    fn listener_lines_and_highlight_wrapping() {
        assert_eq!(listener_line("> add box"), Some("add box"));
        assert_eq!(listener_line("  >cook"), Some("cook"));
        assert_eq!(listener_line("add box"), None);
        let mut p = Palette::default();
        p.open();
        assert!(p.open && p.focus && p.query.is_empty());
        p.step(-1, 3);
        assert_eq!(p.selected, 2);
        p.step(1, 3);
        assert_eq!(p.selected, 0);
        p.selected = 9;
        p.step(1, 3);
        assert_eq!(p.selected, 0, "a stale index is clamped first");
        p.step(1, 0);
        assert_eq!(p.selected, 0);
        p.close();
        assert!(!p.open);
    }
}
