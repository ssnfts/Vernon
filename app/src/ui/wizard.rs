//! Five-stage guide, driven by real registry operations and current reports.
use super::{
    capabilities::Capability,
    workflow::{self, Status, Step},
    FileMode, VernonApp,
};
use crate::theme;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use vernon_graph::Stage;

pub struct Template {
    pub label: &'static str,
    pub path: PathBuf,
    pub contents: &'static str,
}
pub fn templates() -> Vec<Template> {
    // Embed unmodified shipped fixtures; packaged builds need no build tree.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples");
    vec![
        Template {
            label: "Scan to print / airflow check",
            path: root.join("bodykit_pipeline.vrn"),
            contents: include_str!("../../../examples/bodykit_pipeline.vrn"),
        },
        Template {
            label: "Mount strength",
            path: root.join("mount_strength.vrn"),
            contents: include_str!("../../../examples/mount_strength.vrn"),
        },
    ]
}
/// B's fixed-height 36px shell slot calls this. No additional panel is allocated.
pub fn bar(app: &mut VernonApp, ui: &mut egui::Ui) {
    egui::ScrollArea::horizontal()
        .id_salt("workflow-bar")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for step in Step::ALL {
                    let status = workflow::status(&app.st, &app.guided, step);
                    let color = status_color(status);
                    let label = RichText::new(step.label()).color(if app.guided.step == step {
                        theme::ACCENT
                    } else {
                        theme::TEXT
                    });
                    if ui
                        .selectable_label(app.guided.step == step, label)
                        .on_hover_text(status.label())
                        .clicked()
                    {
                        app.guided.step = step;
                        app.guided.page_open = true;
                    }
                    ui.colored_label(color, status.label());
                }
                let busy = app.st.cook_status().is_some_and(|s| s.busy);
                if ui
                    .add_enabled(!busy, egui::Button::new("Cook all"))
                    .clicked()
                {
                    app.st.recook();
                }
                if busy && ui.button("Cancel cook").clicked() {
                    app.st.stop_cook();
                }
                if ui.small_button("Settings").clicked() {
                    app.guided.settings.open = true;
                }
                if ui.small_button("Setup").clicked() {
                    app.guided.onboarding.open = true;
                }
            });
        });
}
fn status_color(status: Status) -> egui::Color32 {
    match status {
        Status::Complete => theme::PASS,
        Status::Failed => theme::FAIL_TEXT,
        Status::Stale | Status::NeedsReview => theme::WARN,
        Status::Missing => theme::TEXT_DIM,
    }
}
fn mapped_stages(step: Step) -> &'static [Stage] {
    match step {
        Step::Define => &[Stage::Geometry, Stage::Capture],
        Step::Prepare => &[Stage::Capture, Stage::Clean],
        Step::Process => &[
            Stage::Surface,
            Stage::Print,
            Stage::Cfd,
            Stage::Fea,
            Stage::Solar,
            Stage::Flatten,
            Stage::Performance,
        ],
        Step::Review => &[Stage::Clean, Stage::Surface, Stage::Performance],
        Step::Deliver => &[Stage::Geometry, Stage::Surface, Stage::Print],
    }
}
pub fn page(app: &mut VernonApp, ctx: &egui::Context) {
    if !app.guided.page_open {
        return;
    }
    let mut open = true;
    egui::Window::new(format!("Workflow · {}", app.guided.step.label())).open(&mut open).default_width(650.0).vscroll(true).show(ctx, |ui| {
        bar(app, ui);
        let step = app.guided.step;
        let status = workflow::status(&app.st, &app.guided, step);
        ui.colored_label(status_color(status), status.label());
        match step {
            Step::Define => {
                ui.label("Objective");
                if ui.text_edit_multiline(&mut app.guided.objective).changed() { app.guided.definition_revision = None; }
                ui.checkbox(&mut app.guided.units_confirmed, "I checked input units (scene lengths are millimetres, Z up)");
                let ready = !app.guided.objective.trim().is_empty() && app.guided.units_confirmed && !app.st.graph.nodes.is_empty();
                if ui.add_enabled(ready, egui::Button::new("Record definition for this scene revision")).clicked() { app.guided.definition_revision = Some(workflow::document_revision(&app.st)); }
                if ui.button("Import mesh or scan").clicked() { app.open_dialog(FileMode::Import); }
                for template in templates() { if ui.button(template.label).clicked() { super::dropin::queue_template(app, template.path); } }
            }
            Step::Prepare => { ui.label("Inspect scan quality and length checks, convert input units, remove outliers, align and clean. Add only the operations needed by this asset."); }
            Step::Process => { ui.label("Surface, partition, print, airflow, structure, solar, flatten and performance operations use the existing node parameters and cook scheduler. External execution stays off by default; inspect run/path settings and scene trust before cooking."); }
            Step::Review => {
                ui.label("Reports with no limits, warnings and expected failures require review. Selecting a stage cannot clear them.");
                if ui.button("Open Gate Dashboard").clicked() { app.show.gates = true; }
            }
            Step::Deliver => {
                ui.label("Choose an export destination, check units and inspect validation before delivery. Delivery completion requires a recorded successful output at this document revision.");
                if ui.button("Export selected geometry").clicked() { app.open_dialog(FileMode::Export); }
                if let Some(record) = &app.guided.delivery { ui.label(format!("{} · {} bytes", record.path.display(), record.bytes)); }
                else { ui.label("No output evidence has been recorded by the export adapter."); }
            }
        }
        if matches!(step, Step::Prepare | Step::Process | Step::Review) {
            ui.separator();
            ui.heading("Report evidence");
            for node in workflow::report_nodes(&app.st, step) {
                ui.horizontal(|ui| {
                    if ui.button(app.st.name(node)).clicked() { app.st.select_only(node); app.report_node = Some(node); app.show.report = true; }
                    ui.label(format!("{:?}", workflow::verdict(&app.st, node)));
                });
            }
        }
        ui.separator();
        ui.heading("Available node operations");
        ui.label(RichText::new("Adding a node uses the existing document commands. Inspect parameters before cooking; this does not certify a numerical result.").small().color(theme::TEXT_DIM));
        let infos: Vec<_> = app.st.registry.types().filter(|info| mapped_stages(step).contains(&info.stage)).cloned().collect();
        for stage in mapped_stages(step) {
            egui::CollapsingHeader::new(stage.label()).show(ui, |ui| {
                for info in infos.iter().filter(|info| info.stage == *stage) {
                    if step == Step::Deliver && !vernon_graph::writes_files(info) { continue; }
                    let cap = Capability::from_node(info);
                    let reason = cap.disabled_reason(&app.guided.discoveries);
                    let input_ready = info.inputs.is_empty() || app.st.primary().is_some_and(|source| info.inputs.iter().filter(|p| p.required).all(|p| app.st.compatible_output(source, p.kind).is_some()));
                    let reason = reason.or_else(|| (!input_ready).then(|| "Select a node with a compatible output; wire additional inputs in Workflows".into()));
                    if ui.add_enabled(reason.is_none(), egui::Button::new(&info.label)).on_hover_text(reason.as_deref().unwrap_or(&cap.summary())).clicked() {
                        if info.inputs.is_empty() { app.create(&info.id); } else { app.add_modifier(&info.id); }
                    }
                    if let Some(reason) = reason { ui.label(RichText::new(reason).small().color(theme::TEXT_DIM)); }
                }
            });
        }
    });
    app.guided.page_open = open;
}
/// F's owned frame hook: also works in the legacy shell until B supplies its bar slot.
pub fn frame(app: &mut VernonApp, ctx: &egui::Context) {
    super::dropin::handle(app, ctx);
    super::onboarding::show(app, ctx);
    super::settings::show(app, ctx);
    page(app, ctx);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shipped_templates_load_through_real_scene_reader() {
        assert_eq!(templates().len(), 2);
        for template in templates() {
            let text = std::fs::read_to_string(&template.path).unwrap();
            let mut state = crate::state::AppState::new(crate::registry::build_registry());
            super::super::dropin::load_template(&mut state, &template.path).unwrap();
            assert!(state.path.is_none() && state.dirty);
            assert!(!state
                .graph
                .work_root
                .as_ref()
                .unwrap()
                .starts_with(template.path.parent().unwrap()));
            assert_eq!(std::fs::read_to_string(&template.path).unwrap(), text);
            assert!(!state.graph.nodes.is_empty());
            assert_eq!(state.trust_prompt, !state.trust_findings().is_empty());
            for node in state.graph.nodes.values() {
                let info = state.registry.info(&node.type_id).unwrap();
                assert!(info.params.iter().filter(|spec| spec.action).all(|spec| node.params.get(&spec.name) != Some(&vernon_graph::ParamValue::Bool(true))));
            }
        }
    }
    #[test]
    fn embedded_templates_load_without_build_tree_files() {
        for mut template in templates() {
            template.path = std::env::temp_dir()
                .join("vernon-absent-build-tree")
                .join("missing.vrn");
            assert!(!template.path.exists());
            let mut state = crate::state::AppState::new(crate::registry::build_registry());
            super::super::dropin::instantiate_template(&mut state, &template).unwrap();
            assert!(!state.graph.nodes.is_empty());
            assert!(state.path.is_none() && state.dirty);
        }
    }
    #[test]
    fn every_engine_stage_is_reachable_in_the_guide() {
        for stage in Stage::ALL {
            assert!(Step::ALL
                .into_iter()
                .any(|step| mapped_stages(step).contains(&stage)));
        }
    }
}

