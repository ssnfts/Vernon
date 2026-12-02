//! Export dialog: write one object's displayed geometry to a file the user
//! names, in STL, OBJ, PLY, 3MF or STEP, with a unit and a scale. Every
//! write is checked first (cooked and finite geometry, what the format can
//! hold, size in the file, the target path) and the dialog never writes over
//! a file the scene reads. The writers are the existing ones (`vernon-io`
//! and the STEP writer of the surface stage); nothing else is written.
//!
//! The report CSV export stays in `scene_ops.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, RichText, Ui};
use vernon_core::Geometry;
use vernon_graph::NodeId;
use vernon_io::FileUnit;

use super::VernonApp;
use crate::theme;

/// STEP export stops above this many polygons (the writer's own limit).
const STEP_MAX_FACES: usize = 500_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportFormat {
    #[default]
    Stl,
    Obj,
    Ply,
    ThreeMf,
    Step,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 5] = [ExportFormat::Stl, ExportFormat::Obj, ExportFormat::Ply, ExportFormat::ThreeMf, ExportFormat::Step];

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Stl => "STL",
            ExportFormat::Obj => "OBJ",
            ExportFormat::Ply => "PLY",
            ExportFormat::ThreeMf => "3MF",
            ExportFormat::Step => "STEP",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Stl => "stl",
            ExportFormat::Obj => "obj",
            ExportFormat::Ply => "ply",
            ExportFormat::ThreeMf => "3mf",
            ExportFormat::Step => "step",
        }
    }

    fn accepts_ext(self, ext: &str) -> bool {
        let ext = ext.to_ascii_lowercase();
        match self {
            ExportFormat::Step => ext == "step" || ext == "stp",
            f => ext == f.ext(),
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            ExportFormat::Stl => "Triangles only; the usual file for slicers",
            ExportFormat::Obj => "Polygons, open polylines, normals, uv and colour",
            ExportFormat::Ply => "Polygons or a point cloud, with attributes",
            ExportFormat::ThreeMf => "Polygons with the unit stored in the file; one object per part",
            ExportFormat::Step => "A faceted shell for CAD, always in millimetres",
        }
    }

    /// Only polygons are written (no point clouds or polylines).
    fn surfaces_only(self) -> bool {
        matches!(self, ExportFormat::Stl | ExportFormat::ThreeMf | ExportFormat::Step)
    }

    fn has_ascii(self) -> bool {
        matches!(self, ExportFormat::Stl | ExportFormat::Ply)
    }
}

/// Length unit of the numbers in the written file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportUnit {
    #[default]
    Millimetre,
    Centimetre,
    Metre,
    Inch,
}

impl ExportUnit {
    pub const ALL: [ExportUnit; 4] = [ExportUnit::Millimetre, ExportUnit::Centimetre, ExportUnit::Metre, ExportUnit::Inch];

    pub fn symbol(self) -> &'static str {
        match self {
            ExportUnit::Millimetre => "mm",
            ExportUnit::Centimetre => "cm",
            ExportUnit::Metre => "m",
            ExportUnit::Inch => "in",
        }
    }

    fn file_unit(self) -> FileUnit {
        match self {
            ExportUnit::Millimetre => FileUnit::Millimetre,
            ExportUnit::Centimetre => FileUnit::Centimetre,
            ExportUnit::Metre => FileUnit::Metre,
            ExportUnit::Inch => FileUnit::Inch,
        }
    }

    fn to_mm(self) -> f64 {
        self.file_unit().to_mm()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Info,
    Warn,
    /// Stops the export.
    Block,
}

impl Level {
    fn glyph(self) -> &'static str {
        match self {
            Level::Info => "○",
            Level::Warn => "⚠",
            Level::Block => "✖",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub level: Level,
    pub text: String,
}

fn check(level: Level, text: impl Into<String>) -> Check {
    Check { level, text: text.into() }
}

/// Everything the checks look at.
pub struct Plan<'a> {
    pub geo: Option<&'a Geometry>,
    /// A cook is running: what is shown may be replaced any moment.
    pub cooking: bool,
    /// The results are older than the parameters (and no cook is running).
    pub stale: bool,
    pub format: ExportFormat,
    pub unit: ExportUnit,
    pub scale: f64,
    pub target: &'a Path,
    pub replace_ok: bool,
    /// Files the scene reads (see `AppState::imported_sources`).
    pub protected: &'a [PathBuf],
}

/// Lower-cased absolute form with one separator style, for comparing paths
/// that may not exist yet.
fn lexical(p: &Path) -> String {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
    };
    let mut parts: Vec<String> = Vec::new();
    for c in abs.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                parts.pop();
            }
            c => parts.push(c.as_os_str().to_string_lossy().to_string()),
        }
    }
    let s = parts.join("/").replace('\\', "/");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// True when `target` names one of the `protected` files (the same file
/// through a link or another spelling counts too).
pub fn is_protected(target: &Path, protected: &[PathBuf]) -> bool {
    let canon = std::fs::canonicalize(target).ok();
    let lex = lexical(target);
    protected.iter().any(|p| {
        if let (Some(a), Ok(b)) = (&canon, std::fs::canonicalize(p)) {
            if *a == b {
                return true;
            }
        }
        lexical(p) == lex
    })
}

/// Checks before writing. Any [`Level::Block`] stops the export.
pub fn checks(plan: &Plan) -> Vec<Check> {
    let mut out = Vec::new();
    let f = plan.format;

    // The geometry.
    match plan.geo {
        None => out.push(check(Level::Block, "The object has no cooked geometry to write.")),
        Some(g) => {
            if plan.cooking {
                out.push(check(Level::Block, "Still cooking: export when the cook has finished, so the file matches the parameters."));
            } else if plan.stale {
                out.push(check(Level::Warn, "The geometry is older than the current parameters (the cook was stopped or has not run)."));
            }
            if g.points.is_empty() {
                out.push(check(Level::Block, "The geometry is empty."));
            } else if let Some(i) = g.points.iter().position(|p| !p.is_finite()) {
                out.push(check(Level::Block, format!("Point {i} has a non-finite coordinate; no file can hold it.")));
            }
            let polygons = g.prims.iter().filter(|p| p.closed).count();
            let polylines = g.prims.len() - polygons;
            if polygons == 0 && f.surfaces_only() {
                out.push(check(Level::Block, format!("{} holds surfaces only and this geometry has no polygons (a point cloud or curves). Use PLY or OBJ.", f.label())));
            } else if polygons == 0 && !g.points.is_empty() {
                out.push(check(Level::Info, "Written as points only (no polygons)."));
            }
            if polylines > 0 && f != ExportFormat::Obj {
                out.push(check(Level::Warn, format!("{polylines} open polyline(s) are left out: only OBJ keeps them.")));
            }
            if f == ExportFormat::Step && polygons > STEP_MAX_FACES {
                out.push(check(Level::Block, format!("{polygons} polygons is more than STEP export takes ({STEP_MAX_FACES}); reduce the mesh first.")));
            }
            if plan.scale.is_finite() && plan.scale > 0.0 && !g.points.is_empty() {
                let s = g.bounds().size() * plan.scale;
                let u = if f == ExportFormat::Step { ExportUnit::Millimetre } else { plan.unit };
                let k = 1.0 / u.to_mm();
                out.push(check(
                    Level::Info,
                    format!("Size in the file: {:.4} × {:.4} × {:.4} {}", s.x * k, s.y * k, s.z * k, u.symbol()),
                ));
                let largest = s.max_element();
                if largest > 0.0 && largest < 1.0 {
                    out.push(check(Level::Warn, format!("The largest side is {largest:.4} mm: very small for a part. Check the unit and scale.")));
                } else if largest > 20_000.0 {
                    out.push(check(Level::Warn, format!("The largest side is {:.1} m: very large for a part. Check the unit and scale.", largest / 1000.0)));
                }
            }
        }
    }

    // Unit and scale.
    if !(plan.scale.is_finite() && plan.scale > 0.0) {
        out.push(check(Level::Block, "The scale must be a number above zero."));
    } else if plan.scale != 1.0 {
        out.push(check(Level::Warn, format!("Every coordinate is multiplied by {}.", plan.scale)));
    }
    if f == ExportFormat::Step {
        out.push(check(Level::Info, "STEP is written in millimetres as a faceted shell (one flat face per polygon)."));
    } else if plan.unit != ExportUnit::Millimetre {
        out.push(check(
            Level::Info,
            format!("Numbers are written in {} (Vernon works in mm; 1 {} = {} mm).", plan.unit.symbol(), plan.unit.symbol(), plan.unit.to_mm()),
        ));
    }

    // The target.
    let t = plan.target;
    let name = t.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let stem_empty = !t.file_stem().is_some_and(|s| !s.to_string_lossy().trim().is_empty());
    if name.trim().is_empty() || stem_empty {
        out.push(check(Level::Block, "Choose a file name."));
        return out;
    }
    let ext = t.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    if !f.accepts_ext(&ext) {
        out.push(check(Level::Block, format!("A {} file name ends in .{}.", f.label(), f.ext())));
    }
    match t.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(d) if d.is_dir() => {}
        Some(d) => out.push(check(Level::Block, format!("The folder {} does not exist.", d.display()))),
        None => out.push(check(Level::Block, "Choose a folder.")),
    }
    if is_protected(t, plan.protected) {
        out.push(check(Level::Block, "The scene reads this file (an imported source or the scene itself). Vernon never writes over it; choose another name."));
    } else if t.is_dir() {
        out.push(check(Level::Block, "That name is a folder."));
    } else if t.exists() {
        if plan.replace_ok {
            out.push(check(Level::Warn, "The existing file will be replaced."));
        } else {
            out.push(check(Level::Block, "A file with this name exists. Tick Replace to write over it, or choose another name."));
        }
    }
    out
}

/// Write `geo` as planned. The caller has run [`checks`] and found no block.
fn write(geo: &Geometry, format: ExportFormat, unit: ExportUnit, scale: f64, ascii: bool, name: &str, target: &Path) -> Result<(), String> {
    let scaled;
    let geo = if scale != 1.0 {
        let mut g = geo.clone();
        for p in &mut g.points {
            *p *= scale;
        }
        scaled = g;
        &scaled
    } else {
        geo
    };
    match format {
        ExportFormat::Step => {
            use vernon_nodes_surface::step::{write_step, StepOptions};
            let opts = StepOptions { name: name.to_string(), ..StepOptions::default() };
            let (text, _) = write_step(Some(geo), None, &opts)?;
            crate::state::write_atomic(target, text.as_bytes())
        }
        _ => {
            let opts = vernon_io::WriteOptions { unit: unit.file_unit(), ascii: ascii && format.has_ascii(), ..Default::default() };
            vernon_io::write(target, geo, &opts).map_err(|e| e.to_string())
        }
    }
}

#[derive(Default)]
pub struct ExportState {
    pub open: bool,
    pub node: Option<NodeId>,
    pub format: ExportFormat,
    pub unit: ExportUnit,
    pub scale: f64,
    pub ascii: bool,
    pub dir: String,
    pub name: String,
    pub replace_ok: bool,
    /// Outcome of the last export: (ok, text).
    pub result: Option<(bool, String)>,
    /// Folder listing for `dir`: (folder, entries as (name, is_dir)).
    listing: Option<(String, Vec<(String, bool)>)>,
}

impl ExportState {
    fn target(&self) -> PathBuf {
        Path::new(self.dir.trim()).join(self.name.trim())
    }
}

/// A file name from an object name: letters, digits, `-`, `_` and `.`.
fn safe_stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    let s = s.trim_matches(['.', '_']).to_string();
    if s.is_empty() {
        "export".into()
    } else {
        s
    }
}

/// Open the dialog for the primary selection.
pub fn open(app: &mut VernonApp) {
    let e = &mut app.vp.export;
    e.open = true;
    e.result = None;
    e.replace_ok = false;
    e.node = app.st.primary();
    if e.scale == 0.0 {
        e.scale = 1.0;
    }
    if e.dir.trim().is_empty() {
        let dir = app
            .st
            .path
            .as_ref()
            .and_then(|p| p.parent().map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        e.dir = dir.display().to_string();
    }
    if let Some(n) = e.node {
        e.name = format!("{}.{}", safe_stem(app.st.name(n)), e.format.ext());
    }
}

/// Folders and files with `ext` in `dir`, folders first, by name.
fn list_dir(dir: &Path, ext: &[&str]) -> Vec<(String, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, bool)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let is_dir = e.file_type().ok()?.is_dir();
            let keep = is_dir
                || Path::new(&name).extension().is_some_and(|x| ext.iter().any(|w| x.eq_ignore_ascii_case(w)));
            (keep && !name.starts_with('.')).then_some((name, is_dir))
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    out
}

pub fn show(app: &mut VernonApp, ctx: &egui::Context) {
    if !app.vp.export.open {
        return;
    }
    let mut e = std::mem::take(&mut app.vp.export);
    let mut open = true;
    egui::Window::new("Export")
        .open(&mut open)
        .default_width(460.0)
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| body(app, &mut e, ui));
    e.open &= open;
    app.vp.export = e;
}

fn body(app: &mut VernonApp, e: &mut ExportState, ui: &mut Ui) {
    let objects = app.st.objects();
    if e.node.is_some_and(|n| !app.st.graph.nodes.contains_key(&n)) {
        e.node = None;
    }
    egui::Grid::new("export_form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label("Object");
        let text = e.node.map_or("(choose)".to_string(), |n| app.st.name(n).to_string());
        egui::ComboBox::from_id_salt("export_object").selected_text(text).width(220.0).show_ui(ui, |ui| {
            for o in &objects {
                ui.selectable_value(&mut e.node, Some(*o), app.st.name(*o));
            }
        });
        ui.end_row();

        ui.label("Format");
        ui.horizontal(|ui| {
            for f in ExportFormat::ALL {
                if ui.selectable_label(e.format == f, f.label()).on_hover_text(f.help()).clicked() && e.format != f {
                    let old = e.format;
                    e.format = f;
                    // Keep the name, swap a matching extension.
                    let p = Path::new(&e.name);
                    if p.extension().is_some_and(|x| old.accepts_ext(&x.to_string_lossy())) {
                        e.name = p.with_extension(f.ext()).to_string_lossy().to_string();
                    }
                    e.listing = None;
                }
            }
        });
        ui.end_row();

        ui.label("Unit");
        let step = e.format == ExportFormat::Step;
        ui.add_enabled_ui(!step, |ui| {
            egui::ComboBox::from_id_salt("export_unit").selected_text(if step { "mm" } else { e.unit.symbol() }).show_ui(ui, |ui| {
                for u in ExportUnit::ALL {
                    ui.selectable_value(&mut e.unit, u, u.symbol());
                }
            });
        })
        .response
        .on_disabled_hover_text("STEP files are always written in millimetres");
        ui.end_row();

        ui.label("Scale");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut e.scale).speed(0.01).range(1e-6..=1e6).max_decimals(6));
            if ui.add_enabled(e.scale != 1.0, egui::Button::new("Reset")).clicked() {
                e.scale = 1.0;
            }
        });
        ui.end_row();

        if e.format.has_ascii() {
            ui.label("Encoding");
            ui.checkbox(&mut e.ascii, "Text (ASCII) instead of binary");
            ui.end_row();
        }

        ui.label("Folder");
        ui.horizontal(|ui| {
            if ui.add(egui::TextEdit::singleline(&mut e.dir).desired_width(300.0)).changed() {
                e.listing = None;
            }
            let parent = Path::new(e.dir.trim()).parent().map(|p| p.display().to_string());
            if ui.add_enabled(parent.is_some(), egui::Button::new("Up")).clicked() {
                if let Some(p) = parent {
                    e.dir = p;
                    e.listing = None;
                }
            }
        });
        ui.end_row();

        ui.label("File name");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut e.name).desired_width(240.0));
            let p = Path::new(&e.name);
            let ok = p.extension().is_some_and(|x| e.format.accepts_ext(&x.to_string_lossy()));
            if !ok && !e.name.trim().is_empty() && ui.button(format!("Use .{}", e.format.ext())).clicked() {
                e.name = p.with_extension(e.format.ext()).to_string_lossy().to_string();
            }
        });
        ui.end_row();
    });

    // Folder contents, read again only when the folder changes.
    let dir = e.dir.trim().to_string();
    if !e.listing.as_ref().is_some_and(|(d, _)| *d == dir) {
        let ext: &[&str] = match e.format {
            ExportFormat::Step => &["step", "stp"],
            f => &[f.ext()],
        };
        e.listing = Some((dir.clone(), list_dir(Path::new(&dir), ext)));
    }
    let mut enter: Option<String> = None;
    egui::ScrollArea::vertical().id_salt("export_listing").max_height(120.0).show(ui, |ui| {
        let entries = e.listing.as_ref().map(|(_, v)| v.as_slice()).unwrap_or_default();
        if entries.is_empty() {
            ui.label(RichText::new("No folders or matching files here.").small().color(theme::TEXT_DIM));
        }
        for (name, is_dir) in entries {
            let text = if *is_dir { format!("▸ {name}") } else { name.clone() };
            if ui.selectable_label(!*is_dir && *name == e.name, text).clicked() {
                if *is_dir {
                    enter = Some(Path::new(&dir).join(name).display().to_string());
                } else {
                    e.name = name.clone();
                }
            }
        }
    });
    if let Some(d) = enter {
        e.dir = d;
        e.listing = None;
    }

    let target = e.target();
    if target.exists() && !target.is_dir() {
        ui.checkbox(&mut e.replace_ok, "Replace the existing file");
    } else {
        e.replace_ok = false;
    }

    // Checks.
    let geo: Option<Arc<Geometry>> = e.node.and_then(|n| app.st.geometry(app.st.display_node(n)));
    let status = app.st.cook_status();
    let protected = app.st.imported_sources();
    let plan = Plan {
        geo: geo.as_deref(),
        cooking: status.as_ref().is_some_and(|s| s.busy),
        stale: status.as_ref().is_some_and(|s| s.stale),
        format: e.format,
        unit: e.unit,
        scale: e.scale,
        target: &target,
        replace_ok: e.replace_ok,
        protected: &protected,
    };
    let list = checks(&plan);
    ui.separator();
    ui.label(RichText::new("Before writing").strong());
    for c in &list {
        let col = match c.level {
            Level::Block => theme::FAIL_TEXT,
            Level::Warn => theme::WARN,
            Level::Info => theme::TEXT_DIM,
        };
        ui.label(RichText::new(format!("{} {}", c.level.glyph(), c.text)).color(col));
    }
    let blocked = list.iter().any(|c| c.level == Level::Block);

    ui.separator();
    ui.horizontal(|ui| {
        let export = ui
            .add_enabled(!blocked, egui::Button::new(format!("Export {}", e.format.label())))
            .on_disabled_hover_text("Fix the items marked ✖ first");
        if export.clicked() {
            if let (Some(g), Some(n)) = (&geo, e.node) {
                let name = app.st.name(n).to_string();
                // D's source-alias guard runs before any byte is written (C's own check stays).
                let r = app.st.validate_output_path(&target) // redesign-wire: D
                    .and_then(|()| write(g, e.format, e.unit, e.scale, e.ascii, &name, &target));
                e.result = Some(match r {
                    Ok(()) => {
                        let unit = if e.format == ExportFormat::Step { "mm" } else { e.unit.symbol() };
                        let text = format!("exported {name} to {} ({}, {unit}, scale {})", target.display(), e.format.label(), e.scale);
                        app.st.info_text(text.clone());
                        // Observation for the guided Deliver step; only after a successful write.
                        if let Err(why) = crate::ui::workflow::record_delivery(&app.st, &mut app.guided, &target) { // redesign-wire: F
                            app.st.info_text(format!("Deliver step not recorded: {why}"));
                        }
                        e.replace_ok = false;
                        e.listing = None;
                        (true, text)
                    }
                    Err(err) => {
                        let text = format!("export failed: {err}");
                        app.st.error_text(text.clone());
                        (false, text)
                    }
                });
            }
        }
        if ui.button("Close").clicked() {
            e.open = false;
        }
    });
    if let Some((ok, text)) = &e.result {
        ui.label(RichText::new(text).color(if *ok { theme::PASS } else { theme::FAIL_TEXT }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use vernon_core::Prim;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(tag: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("vernon_export_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }

    fn plan<'a>(geo: Option<&'a Geometry>, target: &'a Path, protected: &'a [PathBuf]) -> Plan<'a> {
        Plan {
            geo,
            cooking: false,
            stale: false,
            format: ExportFormat::Stl,
            unit: ExportUnit::Millimetre,
            scale: 1.0,
            target,
            replace_ok: false,
            protected,
        }
    }

    fn blocks(list: &[Check]) -> Vec<&str> {
        list.iter().filter(|c| c.level == Level::Block).map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_good_plan_passes_and_reports_the_size_in_the_file_unit() {
        let d = tmp("good");
        let g = Geometry::make_box(DVec3::new(100.0, 50.0, 20.0));
        let t = d.0.join("part.stl");
        let mut p = plan(Some(&g), &t, &[]);
        assert!(blocks(&checks(&p)).is_empty(), "{:?}", checks(&p));
        p.unit = ExportUnit::Centimetre;
        p.scale = 2.0;
        let list = checks(&p);
        assert!(blocks(&list).is_empty());
        assert!(list.iter().any(|c| c.text.contains("20.0000 × 10.0000 × 4.0000 cm")), "{list:?}");
        assert!(list.iter().any(|c| c.level == Level::Warn && c.text.contains("multiplied by 2")));
    }

    #[test]
    fn never_writes_over_an_imported_source_even_with_replace() {
        let d = tmp("source");
        let src = d.0.join("Scan.STL");
        std::fs::write(&src, b"solid x").unwrap();
        let g = Geometry::make_box(DVec3::splat(10.0));
        let protected = vec![src.clone()];
        let other_spelling = d.0.join(".").join("Scan.STL");
        let mut p = plan(Some(&g), &other_spelling, &protected);
        p.replace_ok = true;
        assert!(blocks(&checks(&p)).iter().any(|b| b.contains("never writes over")), "{:?}", checks(&p));
        // A derived file that is not a source may be replaced, but only when asked.
        let out = d.0.join("out.stl");
        std::fs::write(&out, b"old").unwrap();
        let mut p = plan(Some(&g), &out, &protected);
        assert!(blocks(&checks(&p)).iter().any(|b| b.contains("Tick Replace")));
        p.replace_ok = true;
        assert!(blocks(&checks(&p)).is_empty());
    }

    #[test]
    fn format_and_geometry_problems_block() {
        let d = tmp("format");
        let cloud = Geometry::from_points(vec![DVec3::ZERO, DVec3::X]);
        let t = d.0.join("cloud.stl");
        assert!(blocks(&checks(&plan(Some(&cloud), &t, &[]))).iter().any(|b| b.contains("no polygons")));
        let t = d.0.join("cloud.ply");
        let mut p = plan(Some(&cloud), &t, &[]);
        p.format = ExportFormat::Ply;
        assert!(blocks(&checks(&p)).is_empty(), "a point cloud goes to PLY");
        // Wrong extension, missing folder, empty name, no geometry, cooking, bad scale.
        let g = Geometry::make_box(DVec3::splat(10.0));
        let t = d.0.join("box.obj");
        assert!(blocks(&checks(&plan(Some(&g), &t, &[]))).iter().any(|b| b.contains("ends in .stl")));
        let t = d.0.join("missing").join("box.stl");
        assert!(blocks(&checks(&plan(Some(&g), &t, &[]))).iter().any(|b| b.contains("does not exist")));
        let t = d.0.join("");
        assert!(!blocks(&checks(&plan(Some(&g), &t, &[]))).is_empty());
        let t = d.0.join("box.stl");
        assert!(blocks(&checks(&plan(None, &t, &[]))).iter().any(|b| b.contains("no cooked geometry")));
        let mut p = plan(Some(&g), &t, &[]);
        p.cooking = true;
        assert!(blocks(&checks(&p)).iter().any(|b| b.contains("Still cooking")));
        p.cooking = false;
        p.scale = 0.0;
        assert!(blocks(&checks(&p)).iter().any(|b| b.contains("above zero")));
        p.scale = f64::NAN;
        assert!(!blocks(&checks(&p)).is_empty());
        let mut bad = g.clone();
        bad.points[0].x = f64::INFINITY;
        assert!(blocks(&checks(&plan(Some(&bad), &t, &[]))).iter().any(|b| b.contains("non-finite")));
    }

    #[test]
    fn polylines_warn_outside_obj_and_step_takes_stp_in_mm() {
        let d = tmp("lines");
        let mut g = Geometry::make_box(DVec3::splat(10.0));
        g.add_prim(Prim::polyline(vec![0, 1]));
        let t = d.0.join("box.stl");
        assert!(checks(&plan(Some(&g), &t, &[])).iter().any(|c| c.level == Level::Warn && c.text.contains("polyline")));
        let t = d.0.join("box.stp");
        let mut p = plan(Some(&g), &t, &[]);
        p.format = ExportFormat::Step;
        p.unit = ExportUnit::Inch;
        let list = checks(&p);
        assert!(blocks(&list).is_empty(), "{list:?}");
        assert!(list.iter().any(|c| c.text.contains(" mm") && c.text.starts_with("Size in the file")), "STEP ignores the unit");
    }

    #[test]
    fn writes_scaled_files_in_every_format() {
        let d = tmp("write");
        let g = Geometry::make_box(DVec3::splat(10.0));
        for f in ExportFormat::ALL {
            let t = d.0.join(format!("box.{}", f.ext()));
            write(&g, f, ExportUnit::Millimetre, 2.0, false, "box", &t).unwrap();
            assert!(std::fs::metadata(&t).unwrap().len() > 0, "{}", f.label());
            if f != ExportFormat::Step {
                let back = vernon_io::read(&t, &Default::default()).unwrap();
                let s = back.bounds().size();
                assert!((s.x - 20.0).abs() < 1e-3, "{}: {s}", f.label());
            }
        }
        // Centimetres: the numbers in the file are a tenth.
        let t = d.0.join("cm.obj");
        write(&g, ExportFormat::Obj, ExportUnit::Centimetre, 1.0, false, "box", &t).unwrap();
        let back = vernon_io::read(&t, &Default::default()).unwrap();
        assert!((back.bounds().size().x - 1.0).abs() < 1e-9);
        let step = std::fs::read_to_string(d.0.join("box.step")).unwrap();
        assert!(step.starts_with("ISO-10303-21;"));
    }

    #[test]
    fn file_stems_are_safe() {
        assert_eq!(safe_stem("Front splitter / v2"), "Front_splitter___v2");
        assert_eq!(safe_stem("..."), "export");
        assert_eq!(safe_stem("kit.part"), "kit.part");
    }
}
