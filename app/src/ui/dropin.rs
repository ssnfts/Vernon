//! OS drop events route through the same file commands as the existing dialog.
use super::{FileMode, VernonApp};
use crate::unsaved::Pending;
use eframe::egui;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropKind {
    Scene,
    Geometry,
}
pub fn classify(path: &Path) -> Result<DropKind, &'static str> {
    if !path.is_file() {
        return Err("Drop an existing local file; folders and virtual files are unsupported");
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if ext.eq_ignore_ascii_case("vrn") {
        return Ok(DropKind::Scene);
    }
    if vernon_io::Format::extensions()
        .iter()
        .any(|x| ext.eq_ignore_ascii_case(x))
    {
        return Ok(DropKind::Geometry);
    }
    Err("Unsupported import. Use a scene, mesh or scan format supported by the Import dialog")
}
pub fn queue_scene(app: &mut VernonApp, path: PathBuf) {
    queue(app, path, false);
}
pub fn queue_template(app: &mut VernonApp, path: PathBuf) {
    queue(app, path, true);
}
fn queue(app: &mut VernonApp, path: PathBuf, template: bool) {
    if app.guided.pending_scene.is_some()
        || app.file_dialog.is_some()
        || app.guard.prompt.is_some()
        || app.guard.after_save.is_some()
    {
        app.st
            .error_text("Finish the current file action before opening another scene");
        return;
    }
    app.guided.pending_scene = Some(super::workflow::SceneRequest { path, template });
    let step = app.guard.request(Pending::Open, app.st.dirty);
    app.step(step);
}
pub fn load_template(st: &mut crate::state::AppState, path: &Path) -> Result<(), String> {
    let template = super::wizard::templates()
        .into_iter()
        .find(|template| template.path == path)
        .ok_or("Unknown shipped template")?;
    instantiate_template(st, &template)
}
pub fn instantiate_template(
    st: &mut crate::state::AppState,
    template: &super::wizard::Template,
) -> Result<(), String> {
    st.load_vrn(template.contents)?;
    // A new project is unsaved; sample folders never become its output root.
    st.dirty = true;
    Ok(())
}
pub fn handle(app: &mut VernonApp, ctx: &egui::Context) {
    if app.guided.pending_scene.is_some() {
        if app
            .file_dialog
            .as_ref()
            .is_some_and(|d| d.mode == FileMode::Open)
        {
            if let Some(path) = app.guided.pending_scene.take() {
                app.file_dialog = None;
                if path.template {
                    match load_template(&mut app.st, &path.path) {
                        Ok(()) => {
                            app.study = crate::study::Study::default();
                            app.vp.request_fit();
                        }
                        Err(error) => app.st.error_text(error),
                    }
                } else {
                    app.file_chosen(FileMode::Open, path.path);
                }
            }
        } else if app.file_dialog.is_none()
            && app.guard.prompt.is_none()
            && app.guard.after_save.is_none()
        {
            // A cancelled unsaved/save-as prompt cancels the queued scene too.
            app.guided.pending_scene = None;
        }
    }
    let files = ctx.input_mut(|input| std::mem::take(&mut input.raw.dropped_files));
    if files.is_empty() {
        return;
    }
    let paths: Vec<_> = files
        .into_iter()
        .filter_map(|file| {
            if file.path.is_none() {
                app.st.error_text(
                    "Virtual file drops are unsupported; choose a local file through Import",
                );
            }
            file.path
        })
        .collect();
    if app.file_dialog.is_some() || app.guard.prompt.is_some() || app.guard.after_save.is_some() {
        app.st
            .error_text("Finish the current file action before importing dropped files");
        return;
    }
    let scenes = paths
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("vrn"))
        })
        .count();
    if scenes > 0 && paths.len() != 1 {
        app.st
            .error_text("Drop one scene at a time; import mesh and scan files in a separate drop");
        return;
    }
    for path in paths {
        match classify(&path) {
            Ok(DropKind::Scene) => queue_scene(app, path),
            Ok(DropKind::Geometry) => app.file_chosen(FileMode::Import, path),
            Err(error) => app.st.error_text(error),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_real_files_and_refuses_write_only_formats() {
        let dir = std::env::temp_dir().join(format!("vernon-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, want) in [
            ("part.STL", Some(DropKind::Geometry)),
            ("project.vrn", Some(DropKind::Scene)),
            ("part.step", None),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, []).unwrap();
            assert_eq!(classify(&path).ok(), want);
            std::fs::remove_file(path).unwrap();
        }
        assert!(classify(&dir).is_err());
        std::fs::remove_dir(dir).unwrap();
    }
}
