//! Observed jobs and durable intents, shared by the Operations page and window.
use crate::state::{
    ops::{self, Record, Status},
    AppState,
};
use crate::theme;
use eframe::egui::{self, RichText};

enum Command {
    Queue(Option<String>),
    Cancel(String),
}

pub fn show(app: &mut super::VernonApp, ctx: &egui::Context) {
    if !app.st.show_jobs {
        return;
    }
    let mut open = true;
    egui::Window::new("Operations")
        .open(&mut open)
        .default_width(640.0)
        .show(ctx, |ui| panel(&mut app.st, ui));
    app.st.show_jobs = open;
}

pub fn panel(state: &mut AppState, ui: &mut egui::Ui) {
    ui.heading("Operations");
    ui.label(ops::summary(&state.operations));
    ui.label(
        RichText::new("Counts are observed node entries, not completed nodes or percent complete.")
            .color(theme::TEXT_DIM),
    );
    if let Some(error) = &state.operations_error {
        ui.colored_label(
            theme::FAIL_TEXT,
            format!("! Operation record error: {error}"),
        );
    }
    if state.operations.recovery_required {
        ui.colored_label(theme::WARN, "! Interrupted work found. No job restarted automatically. Inspect logs before rerunning.");
    }
    ui.label("Rerun cooks the current document in a new attempt directory. Re-enable any one-shot Run switches explicitly. Undo does not remove generated files.");
    if let Some(reason) = state.queue_unavailable_reason() {
        ui.colored_label(
            theme::WARN,
            format!(
                "! Queue unavailable: {reason}. Unsaved automatic cooks have session records only."
            ),
        );
    }
    let mut command = None;
    if ui
        .add_enabled(
            !state.graph.nodes.is_empty() && state.queue_unavailable_reason().is_none(),
            egui::Button::new("Queue current document"),
        )
        .on_hover_text(
            "FIFO, one worker; changed document/source identities interrupt pending intents",
        )
        .clicked()
    {
        command = Some(Command::Queue(None));
    }
    ui.add_enabled(false, egui::Button::new("Resume checkpoint"))
        .on_disabled_hover_text(
            "No verified checkpoint continuation adapter is available. Use an explicit rerun.",
        );
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("jobs-list")
        .show(ui, |ui| {
            for (group, test) in [
                ("Active", 0),
                ("Pending", 1),
                ("Done", 2),
                ("Failed / interrupted / cancelled", 3),
            ] {
                ui.strong(group);
                let mut count = 0;
                for record in state
                    .operations
                    .records
                    .iter()
                    .rev()
                    .filter(|r| match test {
                        0 => r.state.active(),
                        1 => r.state == Status::Pending,
                        2 => r.state == Status::Succeeded,
                        _ => r.state.terminal() && r.state != Status::Succeeded,
                    })
                {
                    count += 1;
                    let current = record.document_revision == state.document_revision()
                        && record.identity.starts_with(&format!(
                            "{}:",
                            ops::fingerprint(state.document_identity().as_bytes())
                        ));
                    row(
                        record,
                        ui,
                        &mut command,
                        state.queue_unavailable_reason().is_none(),
                        current,
                    );
                }
                if count == 0 {
                    ui.label(RichText::new("None").color(theme::TEXT_DIM));
                }
                ui.separator();
            }
        });
    if let Some(command) = command {
        let result = match command {
            Command::Queue(parent) => state.queue_cook(parent).map(|_| ()),
            Command::Cancel(id) => state.cancel_operation(&id),
        };
        if let Err(error) = result {
            state.error_text(format!("operations: {error}"));
        }
        ui.ctx().request_repaint();
    }
}

fn row(
    record: &Record,
    ui: &mut egui::Ui,
    command: &mut Option<Command>,
    saved: bool,
    current: bool,
) {
    let (glyph, color) = match record.state {
        Status::Succeeded => ("✓", theme::PASS),
        Status::Failed | Status::CleanupFailed => ("!", theme::FAIL_TEXT),
        Status::Interrupted | Status::CancellationRequested | Status::Stopping => {
            ("!", theme::WARN)
        }
        _ => ("•", theme::TEXT),
    };
    egui::CollapsingHeader::new(RichText::new(format!("{glyph} {} · {}", record.state.label(), record.run_id)).color(color))
        .id_salt(&record.run_id).default_open(record.state.active()).show(ui, |ui| {
        ui.monospace(format!("revision {} · {}", record.document_revision, record.identity));
        if !record.fresh || !current { ui.colored_label(theme::WARN, "! Historical or interrupted result; not applied to the current document."); }
        if let Some(parent) = &record.parent_run_id { ui.label(format!("Rerun of {parent}")); }
        if let Some(event) = record.events.iter().rev().find(|e| e.entered_nodes.is_some()) {
            ui.label(format!("{} node entries observed · last node {}", event.entered_nodes.unwrap_or(0), event.node_id.map_or_else(|| "unknown".into(), |id| id.to_string())));
        }
        if let Some(event) = record.events.last() { ui.label(&event.outcome); }
        ui.horizontal(|ui| {
            if record.state == Status::Pending || record.state == Status::Running {
                if ui.button("Request cancellation").clicked() { *command = Some(Command::Cancel(record.run_id.clone())); }
            } else if record.state.terminal() && ui.add_enabled(saved, egui::Button::new("Rerun current document")).on_disabled_hover_text("Save the scene first for durable recovery").clicked() {
                *command = Some(Command::Queue(Some(record.run_id.clone())));
            }
        });
        ui.label("Attempt directory (inputs and partial outputs are retained):");
        ui.monospace(record.output.work_directory.display().to_string());
        for path in &record.output.actual_paths { ui.monospace(format!("Output: {}", path.display())); }
        for (node, report) in &record.output.reports {
            egui::CollapsingHeader::new(format!("Report · node {node}")).id_salt((&record.run_id, node)).show(ui, |ui| {
                for (name, metric) in &report.metrics { ui.monospace(format!("{name}: {} {}", metric.value, metric.unit)); }
                ui.label("Inspect the QA view for gate limits and expected failures; job completion does not certify validation.");
            });
        }
        egui::CollapsingHeader::new("Backend logs (bounded discovery)")
            .id_salt((&record.run_id, "backend-logs"))
            .show(ui, |ui| {
                let logs = backend_logs(&record.output.work_directory);
                if logs.is_empty() { ui.label("No backend .log files found within the discovery bound."); }
                for path in logs {
                    egui::CollapsingHeader::new(path.strip_prefix(&record.output.work_directory).unwrap_or(&path).display().to_string())
                        .id_salt((&record.run_id, &path))
                        .show(ui, |ui| { ui.add(egui::Label::new(RichText::new(log_tail(&path)).monospace()).wrap()); });
                }
                ui.label("Discovery reads at most 512 entries and 8 directory levels, skips links, and shows at most 32 logs. Each tail is limited to 64 KiB.");
            });
        egui::CollapsingHeader::new("Log (last 64 KiB)").id_salt((&record.run_id, "log")).show(ui, |ui| {
            ui.monospace(record.log_path().display().to_string());
            let text = log_tail(&record.log_path());
            ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
        });
    });
}

fn backend_logs(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut folders = std::collections::VecDeque::from([(root.to_path_buf(), 0)]);
    let mut logs = Vec::new();
    let mut remaining = 512_usize;
    while let Some((folder, depth)) = folders.pop_front() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.take(remaining).flatten() {
            remaining = remaining.saturating_sub(1);
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() && depth < 8 {
                folders.push_back((path, depth + 1));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
                && path.file_name().is_none_or(|name| name != "operation.log")
            {
                logs.push(path);
                if logs.len() >= 32 {
                    logs.sort();
                    return logs;
                }
            }
        }
        if remaining == 0 {
            break;
        }
    }
    logs.sort();
    logs
}

fn log_tail(path: &std::path::Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let result = (|| -> std::io::Result<String> {
        let mut file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(64 * 1024)))?;
        let mut bytes = Vec::new();
        file.take(64 * 1024).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    })();
    result.unwrap_or_else(|e| {
        format!("Log unavailable: {e}. Operation events remain in the queue JSON.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jobs_panel_draws_empty_state_without_starting_work() {
        let context = egui::Context::default();
        let mut state = AppState::new(crate::registry::build_registry());
        let _ = context.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel(&mut state, ui));
        });
        assert!(state.operations.records.is_empty());
        assert!(state.operations.root().is_none());
    }
    #[test]
    fn backend_log_discovery_and_tails_use_real_bounded_files() {
        let root = std::env::temp_dir().join(format!(
            "vernon-job-logs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let folder = root.join("node/logs");
        std::fs::create_dir_all(&folder).unwrap();
        let solver = folder.join("solver.log");
        std::fs::write(&solver, vec![b'x'; 100_000]).unwrap();
        std::fs::write(root.join("operation.log"), "dispatcher").unwrap();
        std::fs::write(folder.join("mesh.dat"), "not a log").unwrap();
        assert_eq!(backend_logs(&root), vec![solver.clone()]);
        assert_eq!(log_tail(&solver).len(), 64 * 1024);
        std::fs::remove_file(&solver).unwrap();
        std::fs::remove_file(root.join("operation.log")).unwrap();
        std::fs::remove_file(folder.join("mesh.dat")).unwrap();
        std::fs::remove_dir(&folder).unwrap();
        std::fs::remove_dir(root.join("node")).unwrap();
        std::fs::remove_dir(&root).unwrap();
    }
}
