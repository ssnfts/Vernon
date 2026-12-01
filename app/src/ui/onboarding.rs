//! First-run local discovery and real shipped tutorial entry points.
use super::{
    capabilities::{Discovery, DiscoveryState},
    workflow::probes::{self, Tool},
    VernonApp,
};
use crate::theme;
use eframe::egui::{self, RichText};
use std::sync::mpsc::{self, Receiver};

#[derive(Default)]
pub struct Onboarding {
    pub open: bool,
    rx: Option<Receiver<(String, Discovery)>>,
    remaining: usize,
}
impl Onboarding {
    fn start(&mut self, paths: std::collections::BTreeMap<String, String>) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.remaining = Tool::ALL.len();
        std::thread::spawn(move || {
            for tool in Tool::ALL {
                let path = paths.get(tool.key()).map_or("", String::as_str);
                if tx
                    .send((tool.key().into(), probes::probe(tool, path)))
                    .is_err()
                {
                    break;
                }
            }
        });
    }
}
pub fn poll(app: &mut VernonApp, ctx: &egui::Context) {
    if let Some(rx) = &app.guided.onboarding.rx {
        for (key, discovery) in rx.try_iter() {
            app.guided.onboarding.remaining = app.guided.onboarding.remaining.saturating_sub(1);
            let current = app
                .guided
                .settings
                .preferences
                .tools
                .get(&key)
                .map_or("", String::as_str)
                .trim();
            // A probe of an old configured path cannot verify the replacement.
            if current == discovery.identity {
                app.guided.discoveries.insert(key, discovery);
            }
        }
        if app.guided.onboarding.remaining == 0 {
            app.guided.onboarding.rx = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
pub fn show(app: &mut VernonApp, ctx: &egui::Context) {
    poll(app, ctx);
    if !app.guided.onboarding.open {
        return;
    }
    let mut open = true;
    egui::Window::new("Welcome to Vernon").open(&mut open).default_width(580.0).vscroll(true).show(ctx, |ui| {
        ui.heading("Start with a measured workflow");
        ui.label("Define → Prepare → Process → Review → Deliver. Completion follows current reports and output evidence.");
        ui.label("Discovery only queries local help/version commands. It starts no solve and contacts no model endpoint. An installed program is not proof of numerical validation.");
        let running = app.guided.onboarding.rx.is_some();
        if ui.add_enabled(!running, egui::Button::new("Run local discovery checks")).clicked() {
            app.guided.onboarding.start(app.guided.settings.preferences.tools.clone());
        }
        if running { ui.spinner(); ui.label(format!("{} checks awaiting observation", app.guided.onboarding.remaining)); }
        for (key, label) in Tool::ALL.into_iter().map(|t| (t.key(), t.label())).chain(std::iter::once(("gpu", "Graphics adapter"))) {
            ui.push_id(key, |ui| {
                let discovery = app.guided.discoveries.get(key);
                let state = discovery.map_or(DiscoveryState::Unknown, |d| d.state);
                let (glyph, color, text) = match state {
                    DiscoveryState::Verified => ("✔", theme::PASS, "Observed"),
                    DiscoveryState::Missing => ("·", theme::TEXT_DIM, "Missing"),
                    DiscoveryState::Configured => ("○", theme::WARN, "Configured; unverified"),
                    DiscoveryState::ProbeFailed => ("!", theme::WARN, "Probe failed"),
                    DiscoveryState::Unknown => ("?", theme::TEXT_DIM, "Not checked"),
                };
                ui.colored_label(color, format!("{glyph} {label}: {text}"));
                if let Some(d) = discovery { ui.label(RichText::new(&d.evidence).small().color(theme::TEXT_DIM)); if let Some(time) = d.checked_unix_ms { let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(time); ui.label(RichText::new(format!("Observed {} ago", super::explorer::ago(at))).small().color(theme::TEXT_DIM)); } }
            });
        }
        ui.label("Agent endpoint: not probed. Configure it in Settings; requests occur only through the AI panel.");
        if ui.button("Open Settings").clicked() { app.guided.settings.open = true; }
        ui.separator();
        if ui.button("Open guided workflow").clicked() { app.guided.page_open = true; }
        ui.heading("Shipped tutorials");
        ui.label("Scan to print and airflow check share the body-kit template. Mount strength uses the mount template. These retain their existing validation limits.");
        for template in super::wizard::templates() {
            if ui.button(template.label).clicked() { super::dropin::queue_template(app, template.path.clone()); }
        }
        ui.horizontal(|ui| {
            if ui.button("Import a mesh or scan").clicked() { app.open_dialog(super::FileMode::Import); }
            if ui.button("Finish setup").clicked() {
                app.guided.settings.preferences.onboarding_dismissed = true;
                if let Err(error) = app.guided.settings.preferences.save() { app.guided.settings.message = error; }
                app.guided.onboarding.open = false;
            }
        });
    });
    if !open {
        // Closing the window counts as dismissing it: it stops opening at
        // launch. The workflow bar's Setup button opens it again.
        app.guided.settings.preferences.onboarding_dismissed = true;
        if let Err(error) = app.guided.settings.preferences.save() { app.guided.settings.message = error; }
        app.guided.onboarding.open = false;
    }
}
