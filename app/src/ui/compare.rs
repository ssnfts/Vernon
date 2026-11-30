//! Compare two nodes' geometry: split, slider or overlay views sharing one
//! camera, and a table of the metrics their own reports carry.
//!
//! Nothing here computes a quality number. The table lists report metrics as
//! the nodes produced them; the only arithmetic is B − A for a metric both
//! report in the same unit. Geometry counts are counted from the cooked
//! output and labelled as such.

use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, PointerButton, Rect, RichText, Sense, Stroke, Ui};
use glam::DVec2;
use vernon_core::{Aabb, Geometry, Metric, Report};
use vernon_graph::NodeId;

use super::VernonApp;
use crate::gate::metric_state;
use crate::state::AppState;
use crate::theme;
use crate::viewport::camera::{Camera, ViewKind};
use crate::viewport::mesh::{self, ColorBy, RenderMesh};
use crate::viewport::{DrawItem, Shading, ViewParams};

/// Renderer keys of the two compared meshes. Graph node ids count up from
/// zero, so these never meet an object's key and comparing never makes the
/// main views upload their meshes again.
const KEYS: [NodeId; 2] = [NodeId::MAX - 1, NodeId::MAX - 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompareMode {
    /// A on the left, B on the right, one camera.
    #[default]
    Split,
    /// B drawn over A right of a draggable divider.
    Slider,
    /// Both in one view, each in its own colour.
    Overlay,
}

impl CompareMode {
    pub const ALL: [CompareMode; 3] = [CompareMode::Split, CompareMode::Slider, CompareMode::Overlay];

    pub fn label(self) -> &'static str {
        match self {
            CompareMode::Split => "Split",
            CompareMode::Slider => "Slider",
            CompareMode::Overlay => "Overlay",
        }
    }
}

struct Slot {
    geo: Arc<Geometry>,
    color_by: ColorBy,
    mesh: Arc<RenderMesh>,
}

pub struct CompareState {
    pub open: bool,
    pub a: Option<NodeId>,
    pub b: Option<NodeId>,
    pub mode: CompareMode,
    /// Slider divider across the view, 0..1.
    pub slider: f32,
    cam: Camera,
    /// The pair the camera was last framed for.
    framed: Option<(NodeId, NodeId)>,
    slots: [Option<Slot>; 2],
    dragging_slider: bool,
}

impl Default for CompareState {
    fn default() -> Self {
        Self {
            open: false,
            a: None,
            b: None,
            mode: CompareMode::default(),
            slider: 0.5,
            cam: Camera::new(ViewKind::Perspective),
            framed: None,
            slots: [None, None],
            dragging_slider: false,
        }
    }
}

impl CompareState {
    /// Open the comparison of `a` (left, before) with `b` (right, after).
    pub fn open_pair(&mut self, a: NodeId, b: NodeId) {
        self.open = true;
        self.a = Some(a);
        self.b = Some(b);
    }
}

/// One line of the metric table.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricRow {
    pub name: String,
    pub a: Option<Metric>,
    pub b: Option<Metric>,
    /// B − A, only when both report the metric in the same unit.
    pub delta: Option<f64>,
}

/// The metrics of two reports side by side: A's in its order, then those
/// only B has. Values are copied, never estimated.
pub fn metric_rows(a: Option<&Report>, b: Option<&Report>) -> Vec<MetricRow> {
    let names = |r: Option<&Report>| -> Vec<String> { r.map(|r| r.metrics.keys().cloned().collect()).unwrap_or_default() };
    let (names_a, names_b) = (names(a), names(b));
    let mut rows: Vec<MetricRow> = Vec::new();
    for name in names_a.iter().chain(names_b.iter().filter(|n| !names_a.contains(n))) {
        let ma = a.and_then(|r| r.metrics.get(name.as_str())).cloned();
        let mb = b.and_then(|r| r.metrics.get(name.as_str())).cloned();
        let delta = match (&ma, &mb) {
            (Some(x), Some(y)) if x.unit == y.unit && x.value.is_finite() && y.value.is_finite() => Some(y.value - x.value),
            _ => None,
        };
        rows.push(MetricRow { name: name.clone(), a: ma, b: mb, delta });
    }
    rows
}

/// Nodes with geometry to compare, in creation order.
fn geometry_nodes(st: &AppState) -> Vec<NodeId> {
    st.graph.nodes.keys().copied().filter(|id| st.geometry(*id).is_some()).collect()
}

/// The display mesh of `geo`, reusing the slot's or an existing view's.
fn slot_mesh(
    slot: &mut Option<Slot>,
    geo: Arc<Geometry>,
    color_by: ColorBy,
    reuse: impl Fn(&Arc<Geometry>, ColorBy) -> Option<Arc<RenderMesh>>,
) -> Arc<RenderMesh> {
    if let Some(s) = slot {
        if Arc::ptr_eq(&s.geo, &geo) && s.color_by == color_by {
            return s.mesh.clone();
        }
    }
    let mesh = reuse(&geo, color_by).unwrap_or_else(|| Arc::new(mesh::build(&geo, color_by)));
    *slot = Some(Slot { geo, color_by, mesh: mesh.clone() });
    mesh
}

pub fn show(app: &mut VernonApp, ctx: &egui::Context) {
    if !app.vp.compare.open {
        return;
    }
    let mut cmp = std::mem::take(&mut app.vp.compare);
    // Forget nodes that were deleted.
    for side in [&mut cmp.a, &mut cmp.b] {
        if side.is_some_and(|id| !app.st.graph.nodes.contains_key(&id)) {
            *side = None;
        }
    }
    let mut open = true;
    egui::Window::new("Compare")
        .open(&mut open)
        .default_size([760.0, 560.0])
        .min_size([420.0, 320.0])
        .resizable(true)
        .show(ctx, |ui| body(app, &mut cmp, ui));
    cmp.open = open;
    if !open {
        // Free the meshes; the renderer drops their buffers next frame.
        cmp.slots = [None, None];
    }
    app.vp.compare = cmp;
}

fn node_combo(ui: &mut Ui, st: &AppState, id: &str, value: &mut Option<NodeId>, nodes: &[NodeId]) {
    let text = value.map_or("(choose)".to_string(), |n| st.name(n).to_string());
    egui::ComboBox::from_id_salt(id).selected_text(text).width(170.0).show_ui(ui, |ui| {
        for n in nodes {
            ui.selectable_value(value, Some(*n), st.name(*n));
        }
    });
}

fn body(app: &mut VernonApp, cmp: &mut CompareState, ui: &mut Ui) {
    let nodes = geometry_nodes(&app.st);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("A").strong().color(theme::ACCENT));
        node_combo(ui, &app.st, "compare_a", &mut cmp.a, &nodes);
        if ui.button("⇄").on_hover_text("Swap A and B").clicked() {
            std::mem::swap(&mut cmp.a, &mut cmp.b);
            cmp.slots.swap(0, 1);
        }
        ui.label(RichText::new("B").strong().color(theme::AXIS_Z));
        node_combo(ui, &app.st, "compare_b", &mut cmp.b, &nodes);
        ui.separator();
        for m in CompareMode::ALL {
            ui.selectable_value(&mut cmp.mode, m, m.label());
        }
        ui.separator();
        if ui.button("Frame").on_hover_text("Frame both geometries").clicked() {
            cmp.framed = None;
        }
    });
    if let Some((text, tip)) = super::viewports::freshness(app.st.cook_status().as_ref()) {
        ui.label(RichText::new(text).color(theme::WARN)).on_hover_text(tip);
    }

    let (Some(a), Some(b)) = (cmp.a, cmp.b) else {
        ui.add_space(8.0);
        ui.label(RichText::new("Choose two nodes with geometry: A (before) and B (after).").color(theme::TEXT_DIM));
        return;
    };
    let geos = [app.st.geometry(a), app.st.geometry(b)];
    let h = (ui.available_height() * 0.6).max(200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::VIEWPORT_BG);

    match &geos {
        [Some(ga), Some(gb)] => {
            if cmp.framed != Some((a, b)) {
                let mut bb = Aabb::empty();
                for g in [ga, gb] {
                    let gbb = g.bounds();
                    bb.grow(gbb.min);
                    bb.grow(gbb.max);
                }
                let aspect = match cmp.mode {
                    CompareMode::Split => (rect.width() * 0.5) / rect.height().max(1.0),
                    _ => rect.width() / rect.height().max(1.0),
                } as f64;
                cmp.cam.fit(&bb, aspect, 1.15);
                cmp.framed = Some((a, b));
            }
            view(app, cmp, ui, rect, &resp, [ga.clone(), gb.clone()], [a, b]);
        }
        _ => {
            let missing: Vec<&str> =
                [(a, &geos[0]), (b, &geos[1])].iter().filter(|(_, g)| g.is_none()).map(|(n, _)| app.st.name(*n)).collect();
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("No cooked geometry yet from {}", missing.join(" and ")),
                FontId::proportional(13.0),
                theme::TEXT_DIM,
            );
        }
    }

    ui.add_space(4.0);
    egui::ScrollArea::vertical().id_salt("compare_table").show(ui, |ui| {
        geometry_facts(ui, &app.st, [a, b], &geos);
        ui.add_space(4.0);
        metric_table(ui, &app.st, a, b);
    });
}

#[allow(clippy::too_many_arguments)]
fn view(app: &mut VernonApp, cmp: &mut CompareState, ui: &mut Ui, rect: Rect, resp: &egui::Response, geos: [Arc<Geometry>; 2], ids: [NodeId; 2]) {
    let overlay = cmp.mode == CompareMode::Overlay;
    // Overlay tells the two apart by colour, so attribute colours are off.
    let color_by = if overlay { ColorBy::Object } else { app.color_by };
    let [ga, gb] = geos;
    let [s0, s1] = &mut cmp.slots;
    let ma = slot_mesh(s0, ga, color_by, |g, c| app.vp.cached_mesh(g, c));
    let mb = slot_mesh(s1, gb, color_by, |g, c| app.vp.cached_mesh(g, c));
    let colors = if overlay {
        [theme::ACCENT, theme::AXIS_Z]
    } else {
        ids.map(|n| {
            let c = app.st.color_of(n);
            Color32::from_rgb(c[0], c[1], c[2])
        })
    };
    let item = |k: usize, mesh: Arc<RenderMesh>| DrawItem { id: KEYS[k], mesh, color: colors[k], selected: false };
    let (ia, ib) = (item(0, ma.clone()), item(1, mb.clone()));

    let split_x = rect.left() + rect.width() * cmp.slider.clamp(0.02, 0.98);
    navigate(cmp, ui, resp, rect, split_x);

    let params = ViewParams { camera: cmp.cam, shading: Shading::Shaded, edged: false, grid: None, overlay: Vec::new() };
    let painter = ui.painter_at(rect);
    let label = |p: &egui::Painter, at: egui::Pos2, align: Align2, text: String, col: Color32| {
        p.text(at, align, text, FontId::proportional(12.0), col);
    };
    let (na, nb) = (app.st.name(ids[0]).to_string(), app.st.name(ids[1]).to_string());
    match cmp.mode {
        CompareMode::Split => {
            let half = (rect.width() - 2.0) * 0.5;
            let left = Rect::from_min_size(rect.min, vec2(half, rect.height()));
            let right = Rect::from_min_size(pos2(rect.right() - half, rect.top()), vec2(half, rect.height()));
            app.backend.paint(&painter, left, &params, &[ia]);
            app.backend.paint(&painter, right, &params, &[ib]);
            painter.vline(rect.center().x, rect.y_range(), Stroke::new(2.0_f32, theme::SURFACE_DEEP));
            label(&painter, left.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("A  {na}"), theme::TEXT);
            label(&painter, right.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("B  {nb}"), theme::TEXT);
        }
        CompareMode::Slider => {
            app.backend.paint(&painter, rect, &params, &[ia]);
            let right = Rect::from_min_max(pos2(split_x, rect.top()), rect.max);
            let clipped = painter.with_clip_rect(right);
            clipped.rect_filled(right, 0.0, theme::VIEWPORT_BG);
            app.backend.paint(&clipped, rect, &params, &[ib]);
            painter.vline(split_x, rect.y_range(), Stroke::new(2.0_f32, theme::ACCENT));
            painter.circle_filled(pos2(split_x, rect.center().y), 6.0, theme::ACCENT);
            label(&painter, rect.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("A  {na}"), theme::TEXT);
            label(&painter, rect.right_top() + vec2(-6.0, 4.0), Align2::RIGHT_TOP, format!("B  {nb}"), theme::TEXT);
        }
        CompareMode::Overlay => {
            app.backend.paint(&painter, rect, &params, &[ia, ib]);
            label(&painter, rect.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("A  {na}"), theme::ACCENT);
            label(&painter, rect.left_top() + vec2(6.0, 20.0), Align2::LEFT_TOP, format!("B  {nb}"), theme::AXIS_Z);
        }
    }
    if ma.is_decimated() || mb.is_decimated() {
        label(
            &painter,
            rect.left_bottom() + vec2(6.0, -4.0),
            Align2::LEFT_BOTTOM,
            format!("Simplified for display above {} triangles; counts below are of the full geometry", mesh::MAX_DISPLAY_TRIS),
            theme::TEXT_DIM,
        );
    }
    label(
        &painter,
        rect.right_bottom() + vec2(-6.0, -4.0),
        Align2::RIGHT_BOTTOM,
        "Drag: orbit · Right/middle drag: pan · Wheel: zoom".to_string(),
        theme::TEXT_DIM,
    );
}

/// Orbit with the left button, pan with the right or middle, zoom with the
/// wheel; in slider mode a left drag that starts on the divider moves it.
fn navigate(cmp: &mut CompareState, ui: &mut Ui, resp: &egui::Response, rect: Rect, split_x: f32) {
    let size = DVec2::new(rect.width().max(1.0) as f64, rect.height().max(1.0) as f64);
    if resp.drag_started_by(PointerButton::Primary) {
        cmp.dragging_slider = cmp.mode == CompareMode::Slider
            && resp.interact_pointer_pos().is_some_and(|p| (p.x - split_x).abs() < 8.0);
    }
    let d = resp.drag_delta();
    let delta = DVec2::new(d.x as f64, d.y as f64);
    if resp.dragged_by(PointerButton::Primary) {
        if cmp.dragging_slider {
            if let Some(p) = resp.interact_pointer_pos() {
                cmp.slider = ((p.x - rect.left()) / rect.width().max(1.0)).clamp(0.02, 0.98);
            }
        } else {
            let pivot = cmp.cam.target;
            cmp.cam.orbit_turntable(delta, pivot);
        }
    }
    if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
        cmp.cam.pan(delta, size.y);
    }
    if resp.drag_stopped() {
        cmp.dragging_slider = false;
    }
    if resp.contains_pointer() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            if let Some(h) = resp.hover_pos() {
                let px = DVec2::new((h.x - rect.min.x) as f64, (h.y - rect.min.y) as f64);
                cmp.cam.zoom_at(px, size, scroll as f64 / 50.0);
            }
        }
    }
    if cmp.mode == CompareMode::Slider {
        if let Some(p) = resp.hover_pos() {
            if (p.x - split_x).abs() < 8.0 {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
    }
}

/// Point and primitive counts and bounding-box size of each side.
fn geometry_facts(ui: &mut Ui, st: &AppState, ids: [NodeId; 2], geos: &[Option<Arc<Geometry>>; 2]) {
    ui.label(RichText::new("Geometry (counted from the cooked output)").strong());
    egui::Grid::new("compare_geometry").num_columns(4).striped(true).show(ui, |ui| {
        for h in ["", "Points", "Primitives", "Size X × Y × Z (mm)"] {
            ui.label(RichText::new(h).color(theme::TEXT_DIM));
        }
        ui.end_row();
        for (k, (id, g)) in ids.iter().zip(geos).enumerate() {
            ui.label(format!("{}  {}", ["A", "B"][k], st.name(*id)));
            match g {
                Some(g) => {
                    let s = g.bounds().size();
                    ui.label(RichText::new(g.point_count().to_string()).monospace());
                    ui.label(RichText::new(g.prim_count().to_string()).monospace());
                    ui.label(RichText::new(format!("{:.3} × {:.3} × {:.3}", s.x, s.y, s.z)).monospace());
                }
                None => {
                    ui.label(RichText::new("no geometry").color(theme::TEXT_DIM));
                    ui.label("");
                    ui.label("");
                }
            }
            ui.end_row();
        }
    });
}

fn metric_cell(ui: &mut Ui, m: Option<&Metric>) {
    match m {
        Some(m) => {
            let s = metric_state(m);
            let col = match s {
                crate::gate::GateState::Pass => theme::PASS,
                crate::gate::GateState::Fail => theme::FAIL_TEXT,
                _ => theme::TEXT,
            };
            let limit = m.limit.map(|l| format!(" (limit {l})")).unwrap_or_default();
            ui.label(RichText::new(format!("{} {} {}", m.value, m.unit, s.glyph())).monospace().color(col))
                .on_hover_text(format!("{}{limit}", s.text()));
        }
        None => {
            ui.label(RichText::new("—").color(theme::TEXT_DIM));
        }
    }
}

/// Metrics from the two nodes' own reports.
fn metric_table(ui: &mut Ui, st: &AppState, a: NodeId, b: NodeId) {
    let (ra, rb) = (st.report(a), st.report(b));
    ui.label(RichText::new("Report metrics").strong());
    for (side, id, r) in [("A", a, &ra), ("B", b, &rb)] {
        let text = match r {
            Some(r) => format!("{side}: {} report \"{}\"", st.name(id), r.title),
            None => format!("{side}: {} has no report", st.name(id)),
        };
        ui.label(RichText::new(text).color(theme::TEXT_DIM));
    }
    let rows = metric_rows(ra.as_deref(), rb.as_deref());
    if rows.is_empty() {
        ui.label(RichText::new("Neither node reports metrics, so there is nothing to tabulate. Compare the nodes that check them (their reports appear here).").color(theme::TEXT_DIM));
        return;
    }
    egui::Grid::new("compare_metrics").num_columns(4).striped(true).show(ui, |ui| {
        for h in ["Metric", "A", "B", "B − A"] {
            ui.label(RichText::new(h).color(theme::TEXT_DIM));
        }
        ui.end_row();
        for row in &rows {
            ui.label(&row.name);
            metric_cell(ui, row.a.as_ref());
            metric_cell(ui, row.b.as_ref());
            match (row.delta, &row.a) {
                (Some(d), Some(m)) => ui.label(RichText::new(format!("{d:+} {}", m.unit)).monospace()),
                _ => ui.label(RichText::new("—").color(theme::TEXT_DIM)),
            };
            ui.end_row();
        }
    });
    ui.label(
        RichText::new("Values as each node reported them. B − A is shown only where both report the metric in the same unit.")
            .small()
            .color(theme::TEXT_DIM),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(title: &str, metrics: &[(&str, f64, &str)]) -> Report {
        let mut r = Report::new(title);
        for (n, v, u) in metrics {
            r.metric(*n, Metric::new(*v, *u));
        }
        r
    }

    #[test]
    fn metric_rows_copy_values_and_only_subtract_like_units() {
        let a = report("before", &[("hausdorff", 2.0, "mm"), ("area", 10.0, "mm^2"), ("holes", 3.0, "")]);
        let b = report("after", &[("holes", 0.0, ""), ("hausdorff", 0.5, "mm"), ("area", 0.001, "m^2"), ("faces", 9.0, "")]);
        let rows = metric_rows(Some(&a), Some(&b));
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["hausdorff", "area", "holes", "faces"], "A's order, then B's extras");
        assert_eq!(rows[0].delta, Some(-1.5));
        assert_eq!(rows[0].a.as_ref().unwrap().value, 2.0);
        assert_eq!(rows[1].delta, None, "different units are not subtracted");
        assert_eq!(rows[2].delta, Some(-3.0));
        assert!(rows[3].a.is_none() && rows[3].delta.is_none());
    }

    #[test]
    fn missing_reports_give_one_sided_or_no_rows() {
        let a = report("a", &[("x", 1.0, "mm")]);
        assert!(metric_rows(None, None).is_empty());
        let rows = metric_rows(Some(&a), None);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].b.is_none() && rows[0].delta.is_none());
        let rows = metric_rows(None, Some(&a));
        assert!(rows[0].a.is_none() && rows[0].b.is_some());
    }

    #[test]
    fn compared_meshes_never_use_an_object_key_and_are_reused() {
        let mut st = AppState::new(crate::registry::build_registry());
        let b = st.create("geo.box").unwrap();
        assert!(!KEYS.contains(&b));
        st.cook_all();
        let geo = st.geometry(b).unwrap();
        let mut slot = None;
        let m1 = slot_mesh(&mut slot, geo.clone(), ColorBy::Object, |_, _| None);
        let m2 = slot_mesh(&mut slot, geo.clone(), ColorBy::Object, |_, _| panic!("rebuilt an unchanged mesh"));
        assert!(Arc::ptr_eq(&m1, &m2));
        let shared = Arc::new(mesh::build(&geo, ColorBy::Dist));
        let m3 = slot_mesh(&mut slot, geo, ColorBy::Dist, |_, _| Some(shared.clone()));
        assert!(Arc::ptr_eq(&m3, &shared), "a view's mesh is reused");
        assert!(geometry_nodes(&st).contains(&b));
    }
}
