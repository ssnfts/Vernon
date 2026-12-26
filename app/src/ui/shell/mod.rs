//! The aerospace workspace shell: a navigation rail on the left, a header
//! with breadcrumbs and engine status, a slot for the guided workflow bar,
//! one central view, a right panel with the Inspector and AI tabs, and a
//! one-line status bar. It only arranges the existing views and calls the
//! existing commands: one `AppState`, one renderer, one cook scheduler and
//! one agent session, shared with the classic layout (`workspace = legacy`).

pub mod palette;
pub mod prefs;

use eframe::egui::{self, Button, Key, Modifiers, RichText, Sense, Ui};

use self::palette::{Cmd, MenuCmd};
use super::{bottom, explorer, icons, node_editor, panel, top, viewports, FileMode, PanelTab, Utility, VernonApp};
use crate::gate;
use crate::hotkeys::{self, Action};
use crate::theme;
use crate::viewport::OrbitMode;

/// Logical-point budgets of the fixed bands.
/// Defined once in `theme`; these are the shell's names for them.
pub const RAIL_WIDTH: f32 = theme::RAIL_WIDTH;
pub const HEADER_HEIGHT: f32 = theme::HEADER_HEIGHT;
pub const WORKFLOW_HEIGHT: f32 = theme::WORKFLOW_BAR_HEIGHT;
pub const STATUS_HEIGHT: f32 = theme::STATUS_BAR_HEIGHT;
pub const RIGHT_DEFAULT: f32 = theme::SIDE_PANEL_WIDTH;
pub const RIGHT_MIN: f32 = theme::SIDE_PANEL_MIN;
pub const RIGHT_MAX: f32 = theme::SIDE_PANEL_MAX;

/// Which shell draws the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Workspace {
    #[default]
    Aerospace,
    /// The classic menu bar / ribbon / quad viewport / command panel layout.
    Legacy,
}

/// Rail destinations. Changing route is navigation only: it never cooks,
/// writes, selects or authorises anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Home,
    Workspace,
    Workflows,
    Operations,
    Settings,
}

impl Route {
    pub const ALL: [Route; 5] = [Route::Home, Route::Workspace, Route::Workflows, Route::Operations, Route::Settings];

    pub fn label(self) -> &'static str {
        match self {
            Route::Home => "Home",
            Route::Workspace => "Workspace",
            Route::Workflows => "Workflows",
            Route::Operations => "Operations",
            Route::Settings => "Settings",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Route::Home => "◆",
            Route::Workspace => "▣",
            Route::Workflows => "",
            Route::Operations => "▤",
            Route::Settings => "⚙",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Route::Home => "Start page: new, open, import, demo scene",
            Route::Workspace => "The 3D viewport",
            Route::Workflows => "Node editor: the whole pipeline graph (M)",
            Route::Operations => "Cooking and background work",
            Route::Settings => "Workspace layout, units, external tools, keyboard",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Inspector,
    Ai,
}

/// Panel visibility remembered while Tab has the workspace expanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panes {
    pub rail: bool,
    pub right: bool,
    pub explorer: bool,
}

/// Shell-only state: routes and panel visibility. It holds no document
/// data; the graph, selection, history and results stay in `AppState`.
#[derive(Debug)]
pub struct ShellState {
    pub workspace: Workspace,
    pub route: Route,
    pub panes: Panes,
    pub right_tab: RightTab,
    /// Tab expanded the workspace; this is what to restore.
    pub expanded: Option<Panes>,
    pub palette: palette::Palette,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            workspace: Workspace::default(),
            route: Route::Workspace,
            panes: Panes {
                rail: true,
                right: true,
                explorer: false,
            },
            right_tab: RightTab::Inspector,
            expanded: None,
            palette: Default::default(),
        }
    }
}

impl ShellState {
    pub fn aerospace(&self) -> bool {
        self.workspace == Workspace::Aerospace
    }

    /// Tab: hide the rail and both side panels, or bring back what was shown.
    pub fn toggle_expand(&mut self) {
        match self.expanded.take() {
            Some(saved) => self.panes = saved,
            None => {
                self.expanded = Some(self.panes);
                self.panes = Panes {
                    rail: false,
                    right: false,
                    explorer: false,
                };
                self.route = Route::Workspace;
            }
        }
    }

    /// Showing any pane by hand ends the expanded state without restoring.
    fn unexpand(&mut self) {
        self.expanded = None;
    }

    /// Ctrl+J. Opens on the Inspector when something is selected.
    pub fn toggle_right(&mut self, has_selection: bool) {
        self.unexpand();
        self.panes.right ^= true;
        if self.panes.right && has_selection {
            self.right_tab = RightTab::Inspector;
        }
    }

    /// Open the right panel on `tab`, or close it when that tab is showing.
    pub fn toggle_tab(&mut self, tab: RightTab) {
        self.unexpand();
        if self.panes.right && self.right_tab == tab {
            self.panes.right = false;
        } else {
            self.panes.right = true;
            self.right_tab = tab;
        }
    }

    pub fn show_tab(&mut self, tab: RightTab) {
        self.unexpand();
        self.panes.right = true;
        self.right_tab = tab;
    }

    pub fn toggle_explorer(&mut self) {
        self.unexpand();
        self.panes.explorer ^= true;
    }

    pub fn toggle_rail(&mut self) {
        self.unexpand();
        self.panes.rail ^= true;
    }

    /// M: the node editor is the Workflows page; again returns to the viewport.
    pub fn toggle_workflows(&mut self) {
        self.route = if self.route == Route::Workflows { Route::Workspace } else { Route::Workflows };
    }
}

/// Breadcrumbs: app / document name with its dirty mark / current page.
pub fn breadcrumbs(path: Option<&std::path::Path>, dirty: bool, route: Route) -> [String; 3] {
    let name = path
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into());
    ["Vernon".into(), format!("{name}{}", if dirty { " *" } else { "" }), route.label().into()]
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Draw the aerospace shell. Same lifecycle slot as the classic regions.
pub fn draw(app: &mut VernonApp, ctx: &egui::Context) {
    header(app, ctx);
    workflow_slot(app, ctx);
    status_bar(app, ctx);
    // The time slider and track bar belong to study sweeps; they show only
    // while a sweep is set up (Inspector > Study).
    if app.study.enabled {
        egui::TopBottomPanel::bottom("rd_study")
            .frame(band(theme::SURFACE_DEEP))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Study sweep").small().color(theme::TEXT_DIM));
                    bottom::playback(app, ui, ctx);
                });
            });
        bottom::track_bar(app, ctx);
        bottom::time_slider(app, ctx);
    }
    if app.shell.panes.rail {
        rail(app, ctx);
    }
    if app.shell.panes.explorer {
        explorer::show(app, ctx);
    }
    right_panel(app, ctx);
    match app.shell.route {
        Route::Workspace => viewports::show(app, ctx),
        Route::Workflows => page(ctx, |ui| node_editor::page(app, ui)),
        Route::Home => page(ctx, |ui| home_page(app, ui)),
        Route::Operations => page(ctx, |ui| operations_page(app, ui)),
        Route::Settings => page(ctx, |ui| settings_page(app, ui)),
    }
}

fn page(ctx: &egui::Context, body: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(theme::SURFACE_DEEP).inner_margin(egui::Margin::same(16)))
        .show(ctx, body);
}

fn band(fill: egui::Color32) -> egui::Frame {
    egui::Frame::NONE.fill(fill).inner_margin(egui::Margin::symmetric(8, 0))
}

fn header(app: &mut VernonApp, ctx: &egui::Context) {
    egui::TopBottomPanel::top("rd_header")
        .exact_height(HEADER_HEIGHT)
        .frame(band(theme::SURFACE_DEEP))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // The complete classic menu, as one menu: nothing is lost.
                ui.menu_button(RichText::new("☰").size(16.0), |ui| top::menus(app, ui, ctx))
                    .response
                    .on_hover_text("All menus: File, Edit, Create, Modifiers, Pipeline, Views, Help");
                if !app.shell.panes.rail && ui.small_button("»").on_hover_text("Show the navigation rail").clicked() {
                    app.shell.toggle_rail();
                }
                let crumbs = breadcrumbs(app.st.path.as_deref(), app.st.dirty, app.shell.route);
                if ui.link(RichText::new(&crumbs[0]).strong().color(theme::ACCENT)).on_hover_text("Home").clicked() {
                    app.shell.route = Route::Home;
                }
                ui.label(RichText::new("/").color(theme::TEXT_DIM));
                let path = app.st.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "not saved yet".into());
                ui.add(egui::Label::new(RichText::new(&crumbs[1]).color(theme::TEXT)).truncate())
                    .on_hover_text(path);
                ui.label(RichText::new("/").color(theme::TEXT_DIM));
                ui.label(RichText::new(&crumbs[2]).color(theme::TEXT_DIM));
                let n = app.st.selection.len();
                if n > 0 {
                    let chip = if n == 1 { app.st.name(app.st.selection[0]).to_string() } else { format!("{n} selected") };
                    ui.add(egui::Label::new(RichText::new(format!("▸ {chip}")).color(theme::TEXT_DIM)).truncate())
                        .on_hover_text("Selection");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    // Right-panel tabs; the second click on a tab closes it.
                    let ai = app.shell.panes.right && app.shell.right_tab == RightTab::Ai;
                    let ins = app.shell.panes.right && app.shell.right_tab == RightTab::Inspector;
                    let sc = hotkeys::shortcut_for(Action::AgentChat);
                    if ui.selectable_label(ai, "AI").on_hover_text(format!("AI assistant ({sc})")).clicked() {
                        app.shell.toggle_tab(RightTab::Ai);
                    }
                    let sc = hotkeys::shortcut_for(Action::ToggleRightPanel);
                    if ui.selectable_label(ins, "Inspector").on_hover_text(format!("Selected object's properties ({sc} shows / hides the panel)")).clicked() {
                        app.shell.toggle_tab(RightTab::Inspector);
                    }
                    ui.separator();
                    engine_status(app, ui);
                    ui.separator();
                    let sc = hotkeys::shortcut_for(Action::CommandPalette);
                    let search = Button::new(RichText::new(format!("Search commands…  {sc}")).color(theme::TEXT_DIM)).min_size(egui::vec2(180.0, 26.0));
                    if ui.add(search).on_hover_text("Every action, menu entry and node type").clicked() {
                        app.shell.palette.open();
                    }
                });
            });
        });
}

/// Real engine state only: renderer, cook state, worst gate.
fn engine_status(app: &mut VernonApp, ui: &mut Ui) {
    let gates = gate::stage_gates(&app.st);
    let overall = gate::overall(&gates);
    let col = panel::state_color(overall);
    if ui
        .add(Button::new(RichText::new(format!("{} Gates {}", overall.glyph(), overall.text())).color(col)).frame(false))
        .on_hover_text("Worst gate over all stages; click for the Gate Dashboard")
        .clicked()
    {
        app.show.gates = true;
    }
    let (glyph, text, col) = match app.st.cook_status() {
        Some(s) if s.busy && s.stopped => ("◐", "Stopping", theme::WARN),
        Some(s) if s.busy => ("◐", "Cooking", theme::WARN),
        Some(s) if s.stopped => ("■", "Stopped", theme::WARN),
        Some(_) => ("◌", "Out of date", theme::WARN),
        None => ("●", "Up to date", theme::PASS),
    };
    ui.label(RichText::new(format!("{glyph} {text}")).color(col))
        .on_hover_text(format!("Cook state of the scene. Viewport renderer: {}", app.backend.name()));
}

/// The 36-point band for the guided workflow bar.
fn workflow_slot(app: &mut VernonApp, ctx: &egui::Context) {
    egui::TopBottomPanel::top("rd_workflow")
        .exact_height(WORKFLOW_HEIGHT)
        .frame(band(theme::SURFACE))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                // The workflow bar owns Cook all / Cancel cook from here on.
                crate::ui::wizard::bar(app, ui); // redesign-wire: F
            });
        });
}

fn status_bar(app: &mut VernonApp, ctx: &egui::Context) {
    egui::TopBottomPanel::bottom("rd_status")
        .exact_height(STATUS_HEIGHT)
        .frame(band(theme::SURFACE_DEEP))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Cook state with Stop, or the prompt line.
                match app.st.cook_status() {
                    Some(s) if s.busy => {
                        ui.spinner();
                        if s.stopped {
                            ui.label(RichText::new("Stopping…").small().color(theme::WARN))
                                .on_hover_text("Stop requested; waiting for the node being cooked to finish");
                        } else if ui.small_button("Stop").on_hover_text("Stop after the node being cooked").clicked() {
                            app.st.stop_cook();
                        }
                        let node = s.progress.current.as_deref().unwrap_or("…");
                        let text = format!("Cooking {node} ({} node entries, {:.0} s); results shown are out of date", s.progress.cooked, s.seconds);
                        ui.add(egui::Label::new(RichText::new(text).small().color(theme::WARN)).truncate());
                    }
                    Some(s) if s.stale => {
                        let text = if s.stopped { "Cook stopped: results are out of date until the next change" } else { "Results are out of date" };
                        ui.add(egui::Label::new(RichText::new(text).small().color(theme::WARN)).truncate());
                    }
                    _ => {}
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(format!("Grid {}", crate::viewport::grid::format_spacing(app.vp.grid_readout)))
                            .monospace()
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                    if app.typein_channel().is_some() && app.st.primary().is_some() {
                        let mode = app.typein_mode;
                        bottom::typein_fields(app, ui, mode);
                    }
                    let n = app.st.selection.len();
                    let sel = match n {
                        0 => "None selected".to_string(),
                        1 => "1 selected".to_string(),
                        n => format!("{n} selected"),
                    };
                    ui.label(RichText::new(sel).small().color(theme::TEXT));
                    ui.label(RichText::new(crate::state::ops::summary(&app.st.operations)).small().color(theme::TEXT_DIM)); // redesign-wire: D
                    ui.separator();
                    // Last log line (listener and command output), then the prompt.
                    let (text, col) = match app.st.log.last() {
                        Some(l) if l.error => (l.text.clone(), theme::FAIL_TEXT),
                        Some(l) => (l.text.clone(), theme::TEXT_DIM),
                        None => (String::new(), theme::TEXT_DIM),
                    };
                    let (prompt, warn) = app.prompt();
                    let shown = if warn || text.is_empty() { prompt } else { text };
                    let col = if warn { theme::WARN } else { col };
                    ui.add(egui::Label::new(RichText::new(shown).small().color(col)).truncate());
                });
            });
        });
}

fn rail(app: &mut VernonApp, ctx: &egui::Context) {
    egui::SidePanel::left("rd_rail")
        .exact_width(RAIL_WIDTH)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(theme::SURFACE_DEEP).inner_margin(egui::Margin::symmetric(4, 8)))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for route in Route::ALL {
                let on = app.shell.route == route;
                if rail_item(ui, route.glyph(), (route == Route::Workflows).then_some(icons::Icon::NodeEditor), route.label(), on)
                    .on_hover_text(route.tip())
                    .clicked()
                {
                    app.shell.route = route;
                }
            }
            ui.separator();
            if rail_item(ui, "◧", None, "Scene", app.shell.panes.explorer)
                .on_hover_text(format!("Scene Explorer: objects, visibility, lock, gates ({} finds)", hotkeys::shortcut_for(Action::FindInExplorer)))
                .clicked()
            {
                app.shell.toggle_explorer();
            }
            if rail_item(ui, "", Some(icons::Icon::Gates), "Review", app.show.gates || app.show.report)
                .on_hover_text("Gate Dashboard and Report Viewer")
                .clicked()
            {
                let open = !(app.show.gates || app.show.report);
                app.show.gates = open;
                app.show.report = open;
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                if ui.small_button("«").on_hover_text("Hide the rail (Tab hides every side panel)").clicked() {
                    app.shell.toggle_rail();
                }
            });
        });
}

/// One rail button: glyph (or painted icon) over a short label.
fn rail_item(ui: &mut Ui, glyph: &str, icon: Option<icons::Icon>, label: &str, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(RAIL_WIDTH - 8.0, 44.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if on || resp.hovered() || resp.has_focus() {
        p.rect_filled(rect, 6.0, theme::SURFACE_RAISED);
    }
    if on {
        let bar = egui::Rect::from_min_size(rect.left_top() + egui::vec2(0.0, 8.0), egui::vec2(3.0, rect.height() - 16.0));
        p.rect_filled(bar, 1.5, theme::ACCENT);
    }
    if resp.has_focus() {
        p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0_f32, theme::ACCENT), egui::StrokeKind::Inside);
    }
    let col = if on { theme::ACCENT } else { theme::TEXT };
    let top = egui::Rect::from_center_size(rect.center_top() + egui::vec2(0.0, 16.0), egui::vec2(18.0, 18.0));
    match icon {
        Some(i) => icons::paint(p, top, i, col),
        None => {
            p.text(top.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(16.0), col);
        }
    }
    // Shrink long labels ("Operations", "Workspace") to fit inside the item.
    let text_col = if on { theme::TEXT } else { theme::TEXT_DIM };
    let room = rect.width() - 6.0;
    let mut galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(10.0), text_col);
    if galley.size().x > room {
        let size = (10.0 * room / galley.size().x).max(7.0);
        galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(size), text_col);
    }
    let at = rect.center_bottom() - egui::vec2(galley.size().x / 2.0, 8.0 + galley.size().y / 2.0);
    p.galley(at, galley, text_col);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, label));
    resp
}

fn right_panel(app: &mut VernonApp, ctx: &egui::Context) {
    let open = app.shell.panes.right;
    // The agent worker is polled every frame, even with the panel hidden, so
    // finished agent events are always consumed. `show` draws nothing here
    // because `show.agent` is false; the chat is hosted in the panel below.
    app.show.agent = false;
    super::agent_chat::show(app, ctx);
    if !open {
        return;
    }
    let ai = app.shell.right_tab == RightTab::Ai;
    egui::SidePanel::right("rd_inspector")
        .resizable(true)
        .default_width(RIGHT_DEFAULT)
        .width_range(RIGHT_MIN..=RIGHT_MAX)
        .show(ctx, |ui| {
            if ai {
                // redesign-wire: E  same session, same Apply / Undo as the classic panel.
                app.show.agent = true;
                super::agent_chat::panel(app, ui);
                if !app.show.agent {
                    // Its Close button closes the right panel.
                    app.shell.panes.right = false;
                }
                app.show.agent = false;
                return;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Inspector").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let sc = hotkeys::shortcut_for(Action::ToggleRightPanel);
                    if ui.small_button("Close").on_hover_text(format!("Hide the right panel ({sc})")).clicked() {
                        app.shell.panes.right = false;
                    }
                });
            });
            panel::body(app, ui, true);
        });
}

fn home_page(app: &mut VernonApp, ui: &mut Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(720.0);
        ui.heading(RichText::new("Vernon").color(theme::ACCENT));
        ui.label(RichText::new("Scan → clean → surface → print → airflow → structure → solar and flattening → performance.").color(theme::TEXT_DIM));
        ui.add_space(12.0);
        let crumbs = breadcrumbs(app.st.path.as_deref(), app.st.dirty, Route::Home);
        ui.label(format!("Document: {}", crumbs[1]));
        if let Some(p) = &app.st.path {
            ui.label(RichText::new(p.display().to_string()).monospace().small().color(theme::TEXT_DIM));
        }
        let objects = app.st.objects().len();
        let overall = gate::overall(&gate::stage_gates(&app.st));
        ui.label(format!("{objects} object(s), {} node(s)", app.st.graph.nodes.len()));
        ui.label(RichText::new(format!("{} Gates {}", overall.glyph(), overall.text())).color(panel::state_color(overall)));
        ui.add_space(12.0);
        ui.label(RichText::new("Start").strong());
        ui.horizontal_wrapped(|ui| {
            if ui.button("New scene").clicked() {
                app.file_new();
            }
            if ui.button("Open…").clicked() {
                app.file_open();
            }
            if ui.button("Import mesh or scan…").clicked() {
                app.open_dialog(FileMode::Import);
                app.shell.route = Route::Workspace;
            }
            if ui.button("Open the body-kit demo").on_hover_text("Replaces the scene; asks to save changes first").clicked() {
                app.replace_with_demo();
                app.shell.route = Route::Workspace;
            }
            if ui.button("Add a demo copy").clicked() {
                if let Err(e) = app.st.build_demo_pipeline() {
                    app.st.error_text(e);
                }
                app.vp.request_fit();
            }
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Tutorials").strong());
        ui.label(
            RichText::new("Step-by-step guides ship in docs/guide: scan to print, aero check, mount strength. They start from the demo scene.")
                .color(theme::TEXT_DIM),
        );
        ui.add_space(12.0);
        ui.label(RichText::new("Keyboard").strong());
        for (a, what) in [
            (Action::CommandPalette, "search every command and node type"),
            (Action::ToggleRightPanel, "show / hide the Inspector and AI panel"),
            (Action::ExpandWorkspace, "hide the side panels (again to bring them back)"),
            (Action::NodeEditor, "node editor"),
        ] {
            ui.label(RichText::new(format!("{:<8} {what}", hotkeys::shortcut_for(a))).monospace());
        }
        if ui.link("All shortcuts").clicked() {
            app.show.shortcuts = true;
        }
    });
}

fn operations_page(app: &mut VernonApp, ui: &mut Ui) {
    ui.heading("Operations");
    ui.add_space(8.0);
    ui.label(RichText::new("Cooking").strong());
    match app.st.cook_status() {
        Some(s) if s.busy => {
            ui.horizontal(|ui| {
                ui.spinner();
                let node = s.progress.current.as_deref().unwrap_or("…");
                ui.label(format!("Cooking {node}: {} node entries, {:.0} s", s.progress.cooked, s.seconds));
                if s.stopped {
                    ui.label(RichText::new("Stopping: waiting for the node being cooked to finish").color(theme::WARN));
                } else if ui.button("Stop").on_hover_text("Stop after the node being cooked").clicked() {
                    app.st.stop_cook();
                }
            });
        }
        Some(s) if s.stopped => {
            ui.label(RichText::new("■ Stopped: results are out of date until the next change").color(theme::WARN));
        }
        Some(_) => {
            ui.label(RichText::new("◌ Results are out of date").color(theme::WARN));
        }
        None => {
            ui.label(RichText::new("● Up to date: nothing is cooking").color(theme::PASS));
        }
    }
    if ui.button("Cook All").clicked() {
        app.run_command("cook");
    }
    crate::ui::jobs::panel(&mut app.st, ui); // redesign-wire: D
    ui.add_space(8.0);
    ui.label(
        RichText::new("Long airflow and structure runs started by scripts outside the app are not listed here.")
            .small()
            .color(theme::TEXT_DIM),
    );
    ui.add_space(8.0);
    ui.label(RichText::new("Log").strong());
    egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        let start = app.st.log.len().saturating_sub(200);
        for l in &app.st.log[start..] {
            let col = if l.error { theme::FAIL_TEXT } else { theme::TEXT_DIM };
            ui.label(RichText::new(&l.text).monospace().small().color(col));
        }
    });
}

fn settings_page(app: &mut VernonApp, ui: &mut Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(720.0);
        ui.heading("Settings");
        if ui.button("All settings…").clicked() { app.guided.settings.open = true; } // redesign-wire: F
        ui.add_space(8.0);
        ui.label(RichText::new("Workspace layout").strong());
        let mut w = app.shell.workspace;
        ui.radio_value(&mut w, Workspace::Aerospace, "Aerospace: rail, single viewport, Inspector and AI panel");
        ui.radio_value(&mut w, Workspace::Legacy, "Classic: menu bar, ribbon, quad viewports, command panel");
        if w != app.shell.workspace {
            set_workspace(app, w);
        }
        ui.label(
            RichText::new(format!("Saved in {} in the settings folder; {} overrides it for one run.", prefs::FILE_NAME, prefs::ENV_VAR))
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.add_space(12.0);
        egui::CollapsingHeader::new(RichText::new("Units and checks").strong())
            .default_open(true)
            .show(ui, |ui| panel::units_and_checks(app, ui));
        egui::CollapsingHeader::new(RichText::new("External tools").strong())
            .default_open(true)
            .show(ui, |ui| panel::external_tools(app, ui));
        egui::CollapsingHeader::new(RichText::new("Keyboard").strong()).show(ui, |ui| {
            let path = hotkeys::config_dir().map(|d| d.join("keymap.json").display().to_string()).unwrap_or_else(|| "(no settings folder)".into());
            ui.label("Shortcuts are rebound in keymap.json:");
            ui.label(RichText::new(path).monospace().small().color(theme::TEXT_DIM));
            for w in &hotkeys::active().warnings {
                ui.label(RichText::new(w).small().color(theme::FAIL_TEXT));
            }
            if ui.button("Show all shortcuts").clicked() {
                app.show.shortcuts = true;
            }
        });
        egui::CollapsingHeader::new(RichText::new("AI assistant").strong()).show(ui, |ui| {
            ui.label("The model address and name are set in the AI tab (Settings). The key is kept in memory only.");
            if ui.button("Open the AI tab").clicked() {
                app.shell.show_tab(RightTab::Ai);
            }
        });
        egui::CollapsingHeader::new(RichText::new("About").strong()).show(ui, |ui| {
            if ui.link("Clean-Room Notice").clicked() {
                app.show.clean_room = true;
            }
            if ui.link("About Vernon").clicked() {
                app.show.about = true;
            }
        });
    });
}

/// Switch shells on the same app: nothing is reloaded, cancelled or lost.
pub fn set_workspace(app: &mut VernonApp, w: Workspace) {
    app.shell.workspace = w;
    // One preference: keep the guided Settings copy of the field in step.
    app.guided.settings.preferences.workspace = w.name().into(); // redesign-wire: F
    match prefs::save(w) {
        Ok(_) => app.st.info_text(format!("workspace layout: {} (remembered)", w.name())),
        Err(e) => app.st.error_text(format!("workspace layout: {} for this run only: {e}", w.name())),
    }
}

// ---------------------------------------------------------------------------
// Command palette
// ---------------------------------------------------------------------------

/// Draw the palette while it is open and run the chosen entry.
pub fn palette_window(app: &mut VernonApp, ctx: &egui::Context) {
    if !app.shell.palette.open {
        return;
    }
    let entries = palette::entries(&app.st, app.shell.workspace);
    let raw = palette::listener_line(&app.shell.palette.query).map(str::to_string);
    let hits = if raw.is_some() { Vec::new() } else { palette::filter(&entries, &app.shell.palette.query) };
    let rows = if raw.is_some() { 1 } else { hits.len() };
    // Keys first, so the text box does not take them.
    let (up, down, enter, esc) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    });
    let pal = &mut app.shell.palette;
    if up {
        pal.step(-1, rows);
    }
    if down {
        pal.step(1, rows);
    }
    if esc {
        pal.close();
        return;
    }
    let mut chosen: Option<Cmd> = None;
    if enter {
        chosen = match &raw {
            Some(line) => Some(Cmd::Listener(line.clone())),
            None => hits.get(pal.selected.min(rows.saturating_sub(1))).and_then(|i| entries[*i].enabled.is_ok().then(|| entries[*i].cmd.clone())),
        };
    }
    let width = (ctx.screen_rect().width() - 32.0).clamp(240.0, 560.0);
    let modal = egui::Modal::new(egui::Id::new("rd_palette")).show(ctx, |ui| {
        ui.set_width(width);
        let pal = &mut app.shell.palette;
        let edit = ui.add(
            egui::TextEdit::singleline(&mut pal.query)
                .hint_text("Type a command or node type; > runs a listener line")
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut pal.focus) {
            edit.request_focus();
        }
        if edit.changed() {
            pal.selected = 0;
        }
        ui.separator();
        egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
            if let Some(line) = &raw {
                let label = if line.is_empty() { "Listener: type a command after >".to_string() } else { format!("Run listener command: {line}") };
                if ui.selectable_label(true, label).clicked() {
                    chosen = Some(Cmd::Listener(line.clone()));
                }
                ui.label(RichText::new(crate::listener::HELP).small().color(theme::TEXT_DIM));
                return;
            }
            if hits.is_empty() {
                ui.label(RichText::new("No command matches.").color(theme::TEXT_DIM));
            }
            for (row, i) in hits.iter().take(80).enumerate() {
                let e = &entries[*i];
                let on = row == pal.selected;
                let r = ui.horizontal(|ui| {
                    let r = ui.add_enabled(e.enabled.is_ok(), Button::selectable(on, &e.label));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !e.shortcut.is_empty() {
                            ui.label(RichText::new(&e.shortcut).monospace().small().color(theme::ACCENT));
                        }
                        ui.add(egui::Label::new(RichText::new(&e.detail).small().color(theme::TEXT_DIM)).truncate());
                    });
                    r
                });
                let mut resp = r.inner;
                if let Err(why) = &e.enabled {
                    resp = resp.on_disabled_hover_text(why.as_str());
                }
                if on && (up || down) {
                    resp.scroll_to_me(None);
                }
                if resp.clicked() {
                    chosen = Some(e.cmd.clone());
                }
            }
        });
    });
    if modal.should_close() {
        app.shell.palette.close();
    }
    if let Some(cmd) = chosen {
        app.shell.palette.close();
        run(app, cmd, ctx);
    }
}

/// Carry out a palette command through the same paths as the menus.
pub fn run(app: &mut VernonApp, cmd: Cmd, ctx: &egui::Context) {
    match cmd {
        Cmd::Action(a) => app.do_action(a, ctx),
        Cmd::Create(id) => app.create(&id),
        Cmd::Modifier(id) => app.add_modifier(&id),
        Cmd::Listener(line) => app.run_command(&line),
        Cmd::Route(r) => app.shell.route = r,
        Cmd::Panel(tab) => {
            app.tab = tab;
            app.shell.show_tab(RightTab::Inspector);
        }
        Cmd::Utility(u) => {
            app.tab = PanelTab::Utilities;
            app.utility = Some(u);
            app.shell.show_tab(RightTab::Inspector);
        }
        Cmd::Workspace(w) => set_workspace(app, w),
        Cmd::Menu(m) => run_menu(app, m, ctx),
    }
}

fn run_menu(app: &mut VernonApp, m: MenuCmd, ctx: &egui::Context) {
    match m {
        MenuCmd::SaveAs => app.open_dialog(FileMode::SaveAs),
        MenuCmd::Trust => app.st.trust_prompt = true,
        MenuCmd::Import => app.open_dialog(FileMode::Import),
        MenuCmd::Export => super::export::open(app), // redesign-wire: C
        MenuCmd::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        MenuCmd::CookAll => app.run_command("cook"),
        MenuCmd::DemoReplace => app.replace_with_demo(),
        MenuCmd::DemoCopy => {
            if let Err(e) = app.st.build_demo_pipeline() {
                app.st.error_text(e);
            }
            app.vp.request_fit();
        }
        MenuCmd::Gates => app.show.gates = true,
        MenuCmd::Reports => app.show.report = true,
        MenuCmd::Shortcuts => app.show.shortcuts = true,
        MenuCmd::CleanRoom => app.show.clean_room = true,
        MenuCmd::About => app.show.about = true,
        MenuCmd::ListenerHelp => {
            app.tab = PanelTab::Utilities;
            app.utility = Some(Utility::Listener);
            if app.shell.aerospace() {
                app.shell.show_tab(RightTab::Inspector);
            }
        }
        MenuCmd::OrbitTurntable => app.vp.orbit = OrbitMode::Turntable,
        MenuCmd::OrbitTrackball => app.vp.orbit = OrbitMode::Arcball,
        MenuCmd::ToggleRibbon => app.ribbon_open ^= true,
        MenuCmd::ResetLayout => app.vp.layout.reset(),
        MenuCmd::ToggleExplorer => app.shell.toggle_explorer(),
        MenuCmd::ToggleRail => app.shell.toggle_rail(),
        MenuCmd::InspectorTab => app.shell.show_tab(RightTab::Inspector),
        MenuCmd::AiTab => {
            if app.shell.aerospace() {
                app.shell.show_tab(RightTab::Ai);
            } else {
                app.show.agent = true;
            }
        }
        MenuCmd::NodeEditorWindow => app.do_action(Action::NodeEditor, ctx),
    }
}

/// Keyboard actions whose meaning depends on the shell. Returns false when
/// the action is not a shell action.
pub fn shell_action(app: &mut VernonApp, a: Action) -> bool {
    let aero = app.shell.aerospace();
    match a {
        Action::CommandPalette => app.shell.palette.open(),
        Action::ToggleRightPanel if aero => app.shell.toggle_right(!app.st.selection.is_empty()),
        // The classic layout's right side is the command panel; Ctrl+J
        // toggles the agent beside it.
        Action::ToggleRightPanel => app.show.agent ^= true,
        Action::ExpandWorkspace if aero => app.shell.toggle_expand(),
        Action::ExpandWorkspace => {}
        Action::AgentChat if aero => app.shell.toggle_tab(RightTab::Ai),
        Action::NodeEditor if aero => app.shell.toggle_workflows(),
        Action::FindInExplorer if aero => {
            app.shell.panes.explorer = true;
            app.focus_explorer_filter = true;
        }
        Action::Statistics if aero => {
            app.tab = PanelTab::Utilities;
            app.utility = Some(Utility::Statistics);
            app.shell.show_tab(RightTab::Inspector);
        }
        _ => return false,
    }
    true
}

/// True when a press of `chord` bound to `a` should reach the action. Tab
/// expands the workspace only in the aerospace shell and only while no
/// control has keyboard focus, so Tab still moves focus between controls.
pub fn accepts(app: &VernonApp, ctx: &egui::Context, a: Action) -> bool {
    a != Action::ExpandWorkspace || (app.shell.aerospace() && ctx.memory(|m| m.focused().is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_expands_and_restores_exactly() {
        let mut s = ShellState::default();
        s.panes.explorer = true;
        s.route = Route::Settings;
        let before = s.panes;
        s.toggle_expand();
        assert_eq!(s.panes, Panes { rail: false, right: false, explorer: false });
        assert_eq!(s.route, Route::Workspace, "expanding shows the viewport");
        s.toggle_expand();
        assert_eq!(s.panes, before);
        assert!(s.expanded.is_none());
        // Opening a pane by hand while expanded keeps the rest hidden and
        // forgets the saved set.
        s.toggle_expand();
        s.toggle_right(false);
        assert!(s.panes.right && !s.panes.rail && s.expanded.is_none());
    }

    #[test]
    fn right_panel_tabs_and_ctrl_j() {
        let mut s = ShellState::default();
        assert!(s.panes.right && s.right_tab == RightTab::Inspector);
        s.toggle_tab(RightTab::Ai);
        assert!(s.panes.right && s.right_tab == RightTab::Ai);
        s.toggle_tab(RightTab::Ai);
        assert!(!s.panes.right, "a second click on the shown tab closes it");
        s.toggle_right(false);
        assert_eq!((s.panes.right, s.right_tab), (true, RightTab::Ai), "no selection: last tab");
        s.toggle_right(true);
        assert!(!s.panes.right);
        s.toggle_right(true);
        assert_eq!((s.panes.right, s.right_tab), (true, RightTab::Inspector), "a selection opens the Inspector");
        s.toggle_workflows();
        assert_eq!(s.route, Route::Workflows);
        s.toggle_workflows();
        assert_eq!(s.route, Route::Workspace);
    }

    #[test]
    fn breadcrumbs_are_the_real_document() {
        let p = std::path::Path::new("scenes").join("kit.vrn");
        assert_eq!(breadcrumbs(Some(&p), true, Route::Workspace), ["Vernon".to_string(), "kit.vrn *".into(), "Workspace".into()]);
        assert_eq!(breadcrumbs(None, false, Route::Home)[1], "Untitled");
    }

    // 960 x 600: the viewport keeps a usable area with both side panels shown.
    const _: () = {
        assert!(960.0 - RAIL_WIDTH - RIGHT_DEFAULT >= 560.0);
        assert!(600.0 - HEADER_HEIGHT - WORKFLOW_HEIGHT - STATUS_HEIGHT >= 480.0);
        assert!(RIGHT_MIN <= RIGHT_DEFAULT && RIGHT_DEFAULT <= RIGHT_MAX);
    };

    #[test]
    fn every_route_has_a_label_and_tip() {
        for r in Route::ALL {
            assert!(!r.label().is_empty() && !r.tip().is_empty());
        }
    }
}
