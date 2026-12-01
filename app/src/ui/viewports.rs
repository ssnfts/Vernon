//! Viewports: one view by default or the quad layout, splitters, label
//! menus, view cube, home grid, navigation (MMB pan, Alt+MMB orbit, wheel
//! zoom), the Select/Move/Rotate/Scale tools, the display modes on keys 1-4,
//! F to frame the selection and the contextual toolbar over the active view.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, UiBuilder,
};
use glam::{DQuat, DVec2, DVec3, IVec3, Vec3};
use vernon_core::{Aabb, Geometry};
use vernon_graph::{NodeId, ParamValue};

use super::icons::{self, Icon};
use super::{Tool, VernonApp};
use crate::hotkeys::{self, Action};
use crate::state::AppState;
use crate::theme;
use crate::viewport::camera::{Camera, OrbitMode, ViewKind};
use crate::viewport::grid::{self, GridSettings};
pub use crate::viewport::layout::Layout;
use crate::viewport::layout::QuadLayout;
use crate::viewport::gizmo;
use crate::viewport::mesh::{self, ColorBy, RenderMesh};
use crate::viewport::viewcube::{self, CompassHit};
use crate::viewport::{DrawItem, Shading, ViewParams};

const DEFAULT_KINDS: [ViewKind; 4] = [ViewKind::Top, ViewKind::Front, ViewKind::Left, ViewKind::Perspective];

pub struct Tile {
    pub kind: ViewKind,
    pub cam: Camera,
    pub shading: Shading,
    pub edged: bool,
    pub rect: Rect,
    history: Vec<Camera>,
    future: Vec<Camera>,
    anim: Option<ViewAnim>,
}

/// An animated view change: `cam` is already the destination; only what is
/// drawn runs from `from` to it.
#[derive(Debug, Clone, Copy)]
struct ViewAnim {
    from: Camera,
    /// Set by the first frame that shows it.
    start: Option<f64>,
}

impl Tile {
    fn new(kind: ViewKind) -> Self {
        Self {
            kind,
            cam: Camera::new(kind),
            shading: Shading::Shaded,
            edged: false,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(800.0, 450.0)),
            history: Vec::new(),
            future: Vec::new(),
            anim: None,
        }
    }

    /// The camera to draw at time `now`.
    fn shown_cam(&self, now: f64) -> Camera {
        match self.anim {
            Some(ViewAnim { from, start }) => {
                let t = start.map_or(0.0, |s| (now - s) / viewcube::TRANSITION_S);
                from.lerp(&self.cam, viewcube::ease(t))
            }
            None => self.cam,
        }
    }

    /// Advance the animation; true while it still runs.
    fn tick(&mut self, now: f64) -> bool {
        let Some(a) = &mut self.anim else {
            return false;
        };
        let start = *a.start.get_or_insert(now);
        if now - start >= viewcube::TRANSITION_S {
            self.anim = None;
            return false;
        }
        true
    }

    fn remember(&mut self) {
        self.anim = None;
        self.history.push(self.cam);
        if self.history.len() > 100 {
            self.history.remove(0);
        }
        self.future.clear();
    }

    fn size(&self) -> DVec2 {
        DVec2::new(self.rect.width().max(1.0) as f64, self.rect.height().max(1.0) as f64)
    }
}

struct CachedMesh {
    geo: Arc<Geometry>,
    color_by: ColorBy,
    mesh: Arc<RenderMesh>,
}

enum Drag {
    Pan,
    Orbit,
    Band { tile: usize, from: Pos2 },
    Tool { tile: usize, targets: Vec<(NodeId, DVec3, DVec3, f64)>, total: egui::Vec2, handle: Option<(usize, DVec3)> },
    Splitter,
    /// Orbiting by dragging the view cube.
    Cube { tile: usize },
    /// Turning the view by dragging the compass ring.
    Compass { tile: usize },
    /// Zoom region rectangle (Ctrl+W).
    Zoom { tile: usize, from: Pos2 },
}

pub struct Viewports {
    pub tiles: [Tile; 4],
    pub layout: QuadLayout,
    pub grid: GridSettings,
    pub show_grid: bool,
    pub show_gizmo: bool,
    /// View cube size: 0 Large, 1 Normal, 2 Small, 3 Tiny.
    pub cube_size: u8,
    pub show_compass: bool,
    /// Compass north angle in degrees; 0 points north along the cube's front.
    pub north_deg: f64,
    /// Run view changes as a short transition instead of jumping.
    pub animate_views: bool,
    /// The stored front view: rotation from cube axes to the world.
    pub front: DQuat,
    /// The next left drag in a viewport zooms to its rectangle.
    pub zoom_region: bool,
    pub orbit: OrbitMode,
    /// Cursor position on the construction plane of the hovered tile.
    pub cursor_world: Option<DVec3>,
    /// Grid square size in the active tile, for the status bar.
    pub grid_readout: f64,
    /// Show the contextual toolbar over the active view.
    pub toolbar: bool,
    /// Side-by-side comparison of two nodes' geometry.
    pub compare: super::compare::CompareState,
    /// The export dialog.
    pub export: super::export::ExportState,
    meshes: HashMap<NodeId, CachedMesh>,
    drag: Option<Drag>,
    fit_pending: bool,
}

impl Default for Viewports {
    fn default() -> Self {
        Self {
            tiles: DEFAULT_KINDS.map(Tile::new),
            // One view (the perspective tile) by default; Quad is a toggle.
            layout: QuadLayout {
                maximized: true,
                ..QuadLayout::default()
            },
            grid: GridSettings::default(),
            show_grid: true,
            show_gizmo: true,
            cube_size: 1,
            show_compass: true,
            north_deg: 0.0,
            animate_views: true,
            front: DQuat::IDENTITY,
            zoom_region: false,
            orbit: OrbitMode::Turntable,
            cursor_world: None,
            grid_readout: 10.0,
            toolbar: true,
            compare: Default::default(),
            export: Default::default(),
            meshes: HashMap::new(),
            drag: None,
            fit_pending: false,
        }
    }
}

impl Viewports {
    pub fn request_fit(&mut self) {
        self.fit_pending = true;
    }

    /// Single view (the active tile fills the canvas) or the four-view quad.
    /// Cameras, splitters and view history are kept either way.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout.set_mode(layout);
    }

    pub fn layout_mode(&self) -> Layout {
        self.layout.mode()
    }

    /// F: frame the selection (everything when nothing is selected) in the
    /// active view, as a view-history step.
    pub fn frame_selection(&mut self, st: &AppState) {
        let i = self.layout.active.min(3);
        let from = self.tiles[i].cam;
        self.zoom_extents(st, Some(i), true);
        self.transition(i, from);
    }

    /// The display mesh already built for `geo` in `color_by`, if any object
    /// shows it (so other views reuse it instead of building their own).
    pub fn cached_mesh(&self, geo: &Arc<Geometry>, color_by: ColorBy) -> Option<Arc<RenderMesh>> {
        self.meshes
            .values()
            .find(|c| Arc::ptr_eq(&c.geo, geo) && c.color_by == color_by)
            .map(|c| c.mesh.clone())
    }

    /// Frame the scene after the first object appears.
    pub fn request_fit_if_first(&mut self, st: &AppState) {
        if st.objects().len() == 1 {
            self.fit_pending = true;
        }
    }

    /// Zoom a tile about its centre by wheel `notches` (`[` and `]`).
    pub fn zoom_step(&mut self, tile: usize, notches: f64) {
        let t = &mut self.tiles[tile];
        t.remember();
        let size = t.size();
        t.cam.zoom_at(size * 0.5, size, notches);
    }

    pub fn set_view(&mut self, tile: usize, kind: ViewKind) {
        let front = self.front;
        let t = &mut self.tiles[tile];
        let from = t.cam;
        t.remember();
        t.kind = kind;
        t.cam.set_view(kind);
        if kind != ViewKind::User {
            t.cam.rot = (front * kind.rotation()).normalize();
        }
        self.transition(tile, from);
    }

    /// Show the change of a tile's camera from `from` as a transition.
    fn transition(&mut self, tile: usize, from: Camera) {
        let t = &mut self.tiles[tile];
        t.anim = (self.animate_views && from != t.cam).then_some(ViewAnim { from, start: None });
    }

    /// Store a tile's current view as the cube's Front (spec 2.4). The tile's
    /// camera stays where it is and now reads as Front.
    pub fn set_front(&mut self, tile: usize) {
        let t = &mut self.tiles[tile];
        self.front = viewcube::front_frame(t.cam.rot);
        if t.cam.ortho {
            t.kind = ViewKind::Front;
        }
    }

    /// Back to the standard front view; cameras stay where they are.
    pub fn reset_front(&mut self) {
        self.front = DQuat::IDENTITY;
    }

    /// A camera's rotation relative to the cube's axes.
    fn cube_rot(&self, cam: &Camera) -> DQuat {
        (self.front.inverse() * cam.rot).normalize()
    }

    /// Compass letter: look from that side, keeping the elevation.
    pub fn look_from(&mut self, tile: usize, letter: usize) {
        let dir = viewcube::compass_dirs(self.north_deg)[letter % 4];
        let rel = self.cube_rot(&self.tiles[tile].cam);
        let front = self.front;
        let t = &mut self.tiles[tile];
        let from = t.cam;
        t.remember();
        let rel = viewcube::look_from_heading(rel, dir);
        t.cam.rot = (front * rel).normalize();
        if t.kind != ViewKind::Perspective {
            t.kind = viewcube::facing(rel).and_then(viewcube::face_view).unwrap_or(ViewKind::User);
        }
        self.transition(tile, from);
    }

    /// Look at the target from view-cube region `s`: a face gives its named
    /// orthographic view, an edge or corner an angled view (perspective
    /// tiles stay perspective).
    pub fn orient(&mut self, tile: usize, s: IVec3) {
        self.tiles[tile].remember();
        self.orient_snapped(tile, s);
    }

    /// [`orient`](Self::orient) without a view-history entry (the cube drag
    /// already made one).
    fn orient_snapped(&mut self, tile: usize, s: IVec3) {
        let front = self.front;
        let t = &mut self.tiles[tile];
        let from = t.cam;
        match viewcube::face_view(s) {
            Some(kind) => {
                t.kind = kind;
                t.cam.set_view(kind);
            }
            None => {
                if t.kind != ViewKind::Perspective {
                    t.kind = ViewKind::User;
                    t.cam.set_view(ViewKind::User);
                }
            }
        }
        t.cam.rot = (front * viewcube::rotation_for(s)).normalize();
        self.transition(tile, from);
    }

    /// Home icon: the tile's default view, framed.
    fn home(&mut self, tile: usize, st: &AppState) {
        let front = self.front;
        let t = &mut self.tiles[tile];
        let from = t.cam;
        t.remember();
        t.kind = DEFAULT_KINDS[tile];
        t.cam.set_view(t.kind);
        t.cam.rot = (front * t.kind.rotation()).normalize();
        self.zoom_extents(st, Some(tile), false);
        self.transition(tile, from);
    }

    /// Roll arrow: turn the view 90 degrees about the view axis.
    pub fn roll(&mut self, tile: usize, clockwise: bool) {
        let t = &mut self.tiles[tile];
        let from = t.cam;
        t.remember();
        t.cam.rot = viewcube::roll(t.cam.rot, clockwise);
        if t.kind != ViewKind::Perspective {
            t.kind = ViewKind::User;
        }
        self.transition(tile, from);
    }

    pub fn view_undo(&mut self, tile: usize) {
        let t = &mut self.tiles[tile];
        if let Some(c) = t.history.pop() {
            t.anim = None;
            t.future.push(t.cam);
            t.cam = c;
        }
    }

    pub fn view_redo(&mut self, tile: usize) {
        let t = &mut self.tiles[tile];
        if let Some(c) = t.future.pop() {
            t.anim = None;
            t.history.push(t.cam);
            t.cam = c;
        }
    }

    /// Bounds of visible objects (selected only when asked and any are).
    pub fn bounds(&self, st: &AppState, selected_only: bool) -> Aabb {
        let mut b = Aabb::empty();
        let sel_any = st.selection.iter().any(|s| self.meshes.contains_key(s));
        for (id, c) in &self.meshes {
            if st.is_hidden(*id) || (selected_only && sel_any && !st.selection.contains(id)) || c.mesh.is_empty() {
                continue;
            }
            b.grow(c.mesh.min.as_dvec3());
            b.grow(c.mesh.max.as_dvec3());
        }
        b
    }

    /// Zoom extents for one tile, or all tiles with `None`.
    pub fn zoom_extents(&mut self, st: &AppState, tile: Option<usize>, selected_only: bool) {
        let b = self.bounds(st, selected_only);
        let range = match tile {
            Some(i) => i..i + 1,
            None => 0..4,
        };
        for i in range {
            let t = &mut self.tiles[i];
            t.remember();
            let aspect = (t.rect.width() / t.rect.height().max(1.0)) as f64;
            t.cam.fit(&b, aspect, 1.1);
        }
    }

    /// Refresh the display-mesh cache and return what to draw.
    fn items(&mut self, st: &AppState, color_by: ColorBy) -> Vec<DrawItem> {
        let objects = st.objects();
        self.meshes.retain(|id, _| objects.contains(id));
        let mut out = Vec::new();
        for obj in objects {
            let Some(geo) = st.geometry(st.display_node(obj)) else {
                self.meshes.remove(&obj);
                continue;
            };
            let fresh = match self.meshes.get(&obj) {
                Some(c) => !(Arc::ptr_eq(&c.geo, &geo) && c.color_by == color_by),
                None => true,
            };
            if fresh {
                let mesh = Arc::new(mesh::build(&geo, color_by));
                self.meshes.insert(obj, CachedMesh { geo, color_by, mesh });
            }
            if st.is_hidden(obj) {
                continue;
            }
            let c = st.color_of(obj);
            out.push(DrawItem {
                id: obj,
                mesh: self.meshes[&obj].mesh.clone(),
                color: Color32::from_rgb(c[0], c[1], c[2]),
                selected: st.selection.contains(&obj),
            });
        }
        out
    }
}

/// Display modes on keys 1-4. Shading is per view; the colour source is
/// shared by all views (it decides which display meshes are built).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadeMode {
    /// Lit surfaces in each object's own colour.
    Shaded,
    Wireframe,
    /// Surfaces coloured by a colour (`Cd`) or temperature (`temp_c`) attribute.
    Attribute,
    /// Surfaces coloured by deviation (`dist`, mm) with the legend.
    Diagnostic,
}

impl ShadeMode {
    pub const ALL: [ShadeMode; 4] = [ShadeMode::Shaded, ShadeMode::Wireframe, ShadeMode::Attribute, ShadeMode::Diagnostic];

    pub fn label(self) -> &'static str {
        match self {
            ShadeMode::Shaded => "Shaded",
            ShadeMode::Wireframe => "Wireframe",
            ShadeMode::Attribute => "Colour by attribute",
            ShadeMode::Diagnostic => "Deviation",
        }
    }

    /// Short label for the toolbar.
    pub fn short(self) -> &'static str {
        match self {
            ShadeMode::Shaded => "Shaded",
            ShadeMode::Wireframe => "Wire",
            ShadeMode::Attribute => "Attribute",
            ShadeMode::Diagnostic => "Deviation",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            ShadeMode::Shaded => "Lit surfaces in each object's own colour",
            ShadeMode::Wireframe => "Triangle edges only; the colour source is kept",
            ShadeMode::Attribute => "Colour from the Cd (colour) or temp_c (temperature) attribute; press again to switch between them",
            ShadeMode::Diagnostic => "Colour from the dist (deviation, mm) attribute, with its range in the legend",
        }
    }

    pub fn action(self) -> Action {
        match self {
            ShadeMode::Shaded => Action::ShadeShaded,
            ShadeMode::Wireframe => Action::ShadeWire,
            ShadeMode::Attribute => Action::ShadeColor,
            ShadeMode::Diagnostic => Action::ShadeDiagnostic,
        }
    }

    /// The mode a view is in.
    pub fn of(shading: Shading, color_by: ColorBy) -> Self {
        match (shading, color_by) {
            (Shading::Wireframe, _) => ShadeMode::Wireframe,
            (_, ColorBy::Object) => ShadeMode::Shaded,
            (_, ColorBy::Dist) => ShadeMode::Diagnostic,
            (_, ColorBy::Cd | ColorBy::TempC) => ShadeMode::Attribute,
        }
    }
}

/// Colour attributes key 3 steps through.
const ATTRIBUTE_COLOURS: [ColorBy; 2] = [ColorBy::Cd, ColorBy::TempC];

/// Key 3: the attribute colouring after `current` among those some shown
/// object carries (`have`, in [`ATTRIBUTE_COLOURS`] order). `None` when no
/// shown object carries one.
fn next_attribute(current: ColorBy, have: &[ColorBy]) -> Option<ColorBy> {
    let at = have.iter().position(|c| *c == current);
    match at {
        Some(k) => Some(have[(k + 1) % have.len()]),
        None => have.first().copied(),
    }
}

/// Keys 1-4 and F (dispatched from the keymap).
pub fn view_action(app: &mut VernonApp, a: Action) {
    match a {
        Action::ShadeShaded => set_shade(app, ShadeMode::Shaded),
        Action::ShadeWire => set_shade(app, ShadeMode::Wireframe),
        Action::ShadeColor => set_shade(app, ShadeMode::Attribute),
        Action::ShadeDiagnostic => set_shade(app, ShadeMode::Diagnostic),
        Action::FrameSelection => app.vp.frame_selection(&app.st),
        _ => {}
    }
}

/// Switch the active view to display mode `mode`. A colour mode no shown
/// object can use is still selected (objects keep their own colour) and the
/// log says why nothing changed colour.
pub fn set_shade(app: &mut VernonApp, mode: ShadeMode) {
    let i = app.vp.layout.active.min(3);
    let shown: Vec<Arc<Geometry>> = app
        .st
        .objects()
        .into_iter()
        .filter(|o| !app.st.is_hidden(*o))
        .filter_map(|o| app.st.geometry(app.st.display_node(o)))
        .collect();
    let carried = |c: ColorBy| shown.iter().any(|g| mesh::carries(g, c));
    let t = &mut app.vp.tiles[i];
    match mode {
        ShadeMode::Shaded => {
            t.shading = Shading::Shaded;
            app.color_by = ColorBy::Object;
        }
        ShadeMode::Wireframe => t.shading = Shading::Wireframe,
        ShadeMode::Attribute => {
            t.shading = Shading::Shaded;
            let have: Vec<ColorBy> = ATTRIBUTE_COLOURS.into_iter().filter(|c| carried(*c)).collect();
            match next_attribute(app.color_by, &have) {
                Some(c) => app.color_by = c,
                None => {
                    app.color_by = ColorBy::Cd;
                    app.st.info_text("colour by attribute: no shown object has a Cd (colour) or temp_c (temperature) attribute, so objects keep their own colour");
                }
            }
        }
        ShadeMode::Diagnostic => {
            t.shading = Shading::Shaded;
            app.color_by = ColorBy::Dist;
            if !carried(ColorBy::Dist) {
                app.st.info_text("deviation: no shown object has a dist attribute yet; run a deviation check on it first. Objects keep their own colour");
            }
        }
    }
}

/// Shortcut text of a view kind's menu entry, from the keymap in effect.
fn view_shortcut(k: ViewKind) -> String {
    let a = match k {
        ViewKind::Top => Action::ViewTop,
        ViewKind::Bottom => Action::ViewBottom,
        ViewKind::Front => Action::ViewFront,
        ViewKind::Left => Action::ViewLeft,
        ViewKind::Perspective => Action::ViewPerspective,
        ViewKind::User => Action::ViewUser,
        _ => return String::new(),
    };
    hotkeys::shortcut_for(a)
}

/// Menu text with its shortcut, when it has one.
fn with_key(text: &str, a: Action) -> String {
    let key = hotkeys::shortcut_for(a);
    if key.is_empty() {
        text.to_string()
    } else {
        format!("{text}   {key}")
    }
}

fn to_screen(rect: Rect, s: DVec2) -> Pos2 {
    rect.min + vec2(s.x as f32, s.y as f32)
}

/// What the pointer is over on the view cube.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CubeHit {
    /// One of the 26 regions (face, edge or corner).
    Region(IVec3),
    Home,
    /// Roll arrow; true = clockwise.
    Roll(bool),
    /// Face-view triangle towards the neighbouring face (0 up, 1 right,
    /// 2 down, 3 left).
    Neighbour(usize),
    Compass(CompassHit),
}

/// Settings of the view cube as drawn in a tile.
#[derive(Debug, Clone, Copy)]
struct CubeLook {
    half: f32,
    alpha: f32,
    /// Camera rotation relative to the cube's axes.
    rot: DQuat,
    /// North angle when the compass is shown.
    compass: Option<f64>,
}

fn cube_centre(rect: Rect, half: f32) -> Pos2 {
    pos2(rect.right() - half * 2.2 - 16.0, rect.top() + half * 2.2 + 14.0)
}

/// Area of the cube that starts an orbit drag.
fn cube_area(rect: Rect, half: f32) -> Rect {
    Rect::from_center_size(cube_centre(rect, half), vec2(half * 2.6, half * 2.6))
}

/// View cube (spec 2.4): the world-aligned cube seen from the tile camera
/// with face labels, the home mark, and in a face view the roll arrows and
/// the triangles to the neighbouring faces. Returns what `at` is over; the
/// hovered part is highlighted. `alpha` dims the cube in inactive tiles.
fn view_cube(painter: &Painter, rect: Rect, look: CubeLook, at: Option<Pos2>) -> Option<CubeHit> {
    let CubeLook { half, alpha, rot, compass } = look;
    let c = cube_centre(rect, half);
    let inv = rot.inverse();
    let screen = |w: DVec3| {
        let v = inv * w;
        c + vec2(v.x as f32, -v.y as f32) * half
    };
    let fade = |col: Color32| col.gamma_multiply(alpha);
    let face_view = viewcube::facing(rot);

    // What the pointer is over: home, roll arrows, triangles, then the cube.
    let home = pos2(c.x - half * 1.75, c.y - half * 1.75);
    let rolls = [(false, c + vec2(half * 0.85, -half * 1.85)), (true, c + vec2(half * 1.85, -half * 0.85))];
    let tri_dirs = [vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0)];
    let tri_at = |k: usize| c + tri_dirs[k] * half * 1.5;
    let hit = at.and_then(|p| {
        if p.distance(home) < 8.0 {
            return Some(CubeHit::Home);
        }
        if face_view.is_some() {
            if let Some((cw, _)) = rolls.iter().find(|(_, q)| p.distance(*q) < 8.0) {
                return Some(CubeHit::Roll(*cw));
            }
            if let Some(k) = (0..4).find(|k| p.distance(tri_at(*k)) < 7.0) {
                return Some(CubeHit::Neighbour(k));
            }
        }
        let d = p - c;
        let d = DVec2::new(d.x as f64, d.y as f64);
        viewcube::pick(d, half as f64, rot).map(CubeHit::Region).or_else(|| {
            compass.and_then(|n| viewcube::compass_hit(d, half as f64, rot, n)).map(CubeHit::Compass)
        })
    });

    // Compass ring under the cube, letters on its outside.
    if let Some(north) = compass {
        let hot = matches!(hit, Some(CubeHit::Compass(CompassHit::Ring)));
        let st = Stroke::new(if hot { 2.0_f32 } else { 1.2 }, fade(if hot { theme::ACCENT } else { theme::TEXT_DIM }));
        let ring: Vec<Pos2> = (0..=48)
            .map(|k| screen(viewcube::compass_point(k as f64 / 48.0 * std::f64::consts::TAU)))
            .collect();
        painter.add(egui::Shape::line(ring, st));
        for (k, (d, label)) in viewcube::compass_dirs(north).into_iter().zip(["N", "E", "S", "W"]).enumerate() {
            let hot = hit == Some(CubeHit::Compass(CompassHit::Letter(k)));
            let col = if hot || k == 0 { theme::ACCENT } else { theme::TEXT_DIM };
            let font = FontId::proportional((half * 0.42).max(8.0));
            painter.text(screen(viewcube::compass_letter(d)), Align2::CENTER_CENTER, label, font, fade(col));
        }
    }

    // Faces, far first.
    let mut faces: Vec<(f64, IVec3)> = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z]
        .into_iter()
        .map(|n| ((inv * n.as_dvec3()).z, n))
        .filter(|(d, _)| *d > 1e-6)
        .collect();
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let base = theme::mix(theme::SURFACE, theme::TEXT, 0.18);
    let edge = Stroke::new(1.0_f32, fade(theme::TEXT_DIM));
    for (_, n) in &faces {
        let nv = n.as_dvec3();
        let (u, v) = (DVec3::new(nv.y.abs(), nv.z.abs(), nv.x.abs()), DVec3::new(nv.z.abs(), nv.x.abs(), nv.y.abs()));
        let pts: Vec<Pos2> = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)]
            .into_iter()
            .map(|(a, b)| screen(nv + u * a + v * b))
            .collect();
        let hot = hit == Some(CubeHit::Region(*n));
        let fill = if hot { theme::mix(base, theme::ACCENT, 0.55) } else { base };
        painter.add(egui::Shape::convex_polygon(pts, fade(fill), edge));
        let font = FontId::proportional((half * 0.36).max(7.0));
        painter.text(screen(nv), Align2::CENTER_CENTER, viewcube::face_label(*n), font, fade(theme::TEXT));
    }
    // Edge or corner under the pointer.
    if let Some(CubeHit::Region(s)) = hit {
        if viewcube::order(s) > 1 {
            painter.circle_filled(screen(s.as_dvec3() * 0.92), half * 0.17, fade(theme::ACCENT));
        }
    }
    // World axes from the cube's lower corner.
    let o = DVec3::new(-1.0, -1.0, -1.0) * 1.08;
    for (a, col) in [(DVec3::X, theme::AXIS_X), (DVec3::Y, theme::AXIS_Y), (DVec3::Z, theme::AXIS_Z)] {
        painter.line_segment([screen(o), screen(o + a * 0.9)], Stroke::new(1.5_f32, fade(col)));
    }
    // Home mark.
    let hot = hit == Some(CubeHit::Home);
    let st = Stroke::new(1.3_f32, fade(if hot { theme::ACCENT } else { theme::TEXT_DIM }));
    painter.line_segment([home + vec2(-6.0, 0.0), home + vec2(0.0, -6.0)], st);
    painter.line_segment([home + vec2(0.0, -6.0), home + vec2(6.0, 0.0)], st);
    painter.rect_stroke(Rect::from_min_max(home + vec2(-4.0, 0.0), home + vec2(4.0, 6.0)), 0.0, st, StrokeKind::Middle);
    // Face view: roll arrows and neighbour triangles.
    if face_view.is_some() {
        for (cw, q) in rolls {
            let hot = hit == Some(CubeHit::Roll(cw));
            let icon = if cw { Icon::RollRight } else { Icon::RollLeft };
            let col = fade(if hot { theme::ACCENT } else { theme::TEXT_DIM });
            icons::paint(painter, Rect::from_center_size(q, vec2(14.0, 14.0)), icon, col);
        }
        for (k, d) in tri_dirs.into_iter().enumerate() {
            let t = tri_at(k);
            let side = vec2(-d.y, d.x) * 5.0;
            let hot = hit == Some(CubeHit::Neighbour(k));
            let col = fade(if hot { theme::ACCENT } else { theme::TEXT_DIM });
            painter.add(egui::Shape::convex_polygon(vec![t + d * 4.0, t - d * 2.0 + side, t - d * 2.0 - side], col, Stroke::NONE));
        }
    }
    hit
}

pub fn show(app: &mut VernonApp, ctx: &egui::Context) {
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(theme::SURFACE_DEEP))
        .show(ctx, |ui| {
            let area = ui.max_rect();
            let items = app.vp.items(&app.st, app.color_by);
            let tiles = app.vp.layout.tiles(area);
            for (i, r) in tiles.iter().enumerate() {
                if let Some(r) = r {
                    app.vp.tiles[i].rect = *r;
                }
            }
            if app.vp.fit_pending && !items.is_empty() {
                app.vp.fit_pending = false;
                app.vp.zoom_extents(&app.st, None, false);
            }
            app.vp.cursor_world = None;
            let now = ui.input(|inp| inp.time);
            for t in &mut app.vp.tiles {
                if t.tick(now) {
                    ui.ctx().request_repaint();
                }
            }
            for (i, r) in tiles.iter().enumerate() {
                if let Some(r) = r {
                    tile_ui(app, ui, i, *r, &items);
                }
            }
            splitters(app, ui, area);
            if app.st.graph.nodes.is_empty() && !app.guided.onboarding.open {
                welcome(app, ui.ctx(), area);
            }
        });
}

/// Width of the start panel's content: 380 px, narrower when the viewport
/// area is (a small window with wide side panels), never below 200.
fn welcome_width(area_width: f32) -> f32 {
    (area_width - 40.0).clamp(200.0, 380.0)
}

/// Start panel over an empty scene: the two ways in. It is centred in the
/// viewport area (the central panel, so side panels are excluded) and kept
/// inside it.
fn welcome(app: &mut VernonApp, ctx: &egui::Context, area: Rect) {
    let width = welcome_width(area.width());
    let button = [width - 20.0, 32.0];
    egui::Area::new(egui::Id::new("welcome_panel"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(area.center())
        .constrain_to(area)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(width);
                ui.label(RichText::new("Welcome to Vernon").heading());
                ui.label(
                    RichText::new("The scene is empty. Pick a start:")
                        .color(theme::TEXT_DIM),
                );
                ui.add_space(6.0);
                if ui.add_sized(button, egui::Button::new("Open the demo (body-kit pipeline)")).clicked() {
                    app.replace_with_demo();
                }
                ui.label(RichText::new("A car panel goes through scan, clean, surface, split and checks. Cook runs by itself.").small().color(theme::TEXT_DIM));
                ui.add_space(6.0);
                if ui.add_sized(button, egui::Button::new("Import a mesh or scan (OBJ, STL, PLY, 3MF, XYZ, E57, LAS)")).clicked() {
                    app.open_dialog(super::FileMode::Import);
                }
                ui.label(RichText::new("Lengths are read in millimetres; Vernon reports the size so you can spot a unit mix-up.").small().color(theme::TEXT_DIM));
                ui.add_space(6.0);
                if ui.button("Open a saved scene (.vrn)").clicked() {
                    app.file_open();
                }
            });
        });
}

fn splitters(app: &mut VernonApp, ui: &mut Ui, area: Rect) {
    let bars = app.vp.layout.splitters(area);
    for (axis, bar) in bars.iter().enumerate() {
        if bar.width() <= 0.0 {
            continue;
        }
        let resp = ui.interact(bar.expand(2.0), ui.id().with(("split", axis)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(if axis == 0 {
                CursorIcon::ResizeHorizontal
            } else {
                CursorIcon::ResizeVertical
            });
        }
        if resp.drag_started() {
            app.vp.drag = Some(Drag::Splitter);
        }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let v = if axis == 0 { p.x } else { p.y };
                app.vp.layout.drag_splitter(axis, v, area);
            }
        }
        if resp.drag_stopped() {
            app.vp.drag = None;
        }
        if resp.double_clicked() {
            app.vp.layout.split[axis] = 0.5;
        }
    }
}

fn label_menus(app: &mut VernonApp, ui: &mut Ui, i: usize, rect: Rect) {
    let area = Rect::from_min_size(rect.min + vec2(4.0, 3.0), vec2(rect.width() - 8.0, 22.0));
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        let v = &mut ui.style_mut().visuals.widgets;
        v.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.inactive.bg_stroke = Stroke::NONE;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let small = |s: &str| RichText::new(s).size(12.0).color(theme::TEXT);
            ui.menu_button(small("[ View ]"), |ui| {
                let mode = app.vp.layout_mode();
                for l in [Layout::Single, Layout::Quad] {
                    let text = if l == mode { l.label().to_string() } else { with_key(l.label(), Action::Maximize) };
                    if ui.radio(mode == l, text).clicked() {
                        app.vp.layout.active = i;
                        app.vp.set_layout(l);
                    }
                }
                ui.checkbox(&mut app.vp.toolbar, "Show Toolbar");
                ui.checkbox(&mut app.vp.show_grid, "Show Grid (G)");
                ui.checkbox(&mut app.vp.show_gizmo, "Show View Cube");
                ui.checkbox(&mut app.vp.show_compass, "Show Compass");
                ui.checkbox(&mut app.vp.animate_views, "Animate View Changes");
                if ui.button("Set Current View as Front").clicked() {
                    app.vp.set_front(i);
                }
                if ui.button("Reset Front").clicked() {
                    app.vp.reset_front();
                }
                if ui.button(with_key("Frame Selection", Action::FrameSelection)).clicked() {
                    app.vp.layout.active = i;
                    app.vp.frame_selection(&app.st);
                }
                if ui.button("Reset View").clicked() {
                    let t = &mut app.vp.tiles[i];
                    t.remember();
                    t.kind = DEFAULT_KINDS[i];
                    t.cam = Camera::new(t.kind);
                    app.vp.zoom_extents(&app.st, Some(i), false);
                }
                if ui.button("Reset Layout").clicked() {
                    app.vp.layout.reset();
                }
            });
            let kind = app.vp.tiles[i].kind;
            ui.menu_button(small(&format!("[ {} ]", kind.label())), |ui| {
                for k in ViewKind::MENU {
                    let key = view_shortcut(k);
                    let text = if key.is_empty() { k.label().to_string() } else { format!("{}   {key}", k.label()) };
                    if ui.selectable_label(kind == k, text).clicked() {
                        app.vp.set_view(i, k);
                    }
                }
            });
            let t = &app.vp.tiles[i];
            let mode = ShadeMode::of(t.shading, app.color_by);
            let shade = format!(
                "[ {}{} ]",
                mode.label(),
                if t.edged && t.shading == Shading::Shaded { " + Edges" } else { "" }
            );
            ui.menu_button(small(&shade), |ui| {
                for m in ShadeMode::ALL {
                    if ui.radio(mode == m, with_key(m.label(), m.action())).on_hover_text(m.help()).clicked() {
                        app.vp.layout.active = i;
                        set_shade(app, m);
                    }
                }
                ui.separator();
                ui.checkbox(&mut app.vp.tiles[i].edged, with_key("Edged Faces", Action::ToggleEdges));
            });
        });
    });
}

/// Gizmo of the active tool, with its centre: the middle of the selected
/// unlocked objects. The select tool has none.
fn gizmo_of(app: &VernonApp, items: &[DrawItem]) -> Option<(gizmo::Kind, DVec3)> {
    let kind = match app.tool {
        Tool::Select => return None,
        Tool::Move => gizmo::Kind::Move,
        Tool::Rotate => gizmo::Kind::Rotate,
        Tool::Scale => gizmo::Kind::Scale,
    };
    let mut b = Aabb::empty();
    for it in items.iter().filter(|it| it.selected && !app.st.is_locked(it.id) && !it.mesh.is_empty()) {
        b.grow(it.mesh.min.as_dvec3());
        b.grow(it.mesh.max.as_dvec3());
    }
    (!b.is_empty()).then(|| (kind, b.center()))
}

fn tile_ui(app: &mut VernonApp, ui: &mut Ui, i: usize, rect: Rect, items: &[DrawItem]) {
    let resp = ui.interact(rect, ui.id().with(("tile", i)), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::VIEWPORT_BG);
    let active = app.vp.layout.active == i;
    let size = app.vp.tiles[i].size();
    let hover = resp.hover_pos();

    // Activate on any press inside the tile.
    if resp.contains_pointer() && ui.input(|inp| inp.pointer.any_pressed()) {
        app.vp.layout.active = i;
    }

    // Grid and scene.
    let now = ui.input(|inp| inp.time);
    let shown = app.vp.tiles[i].shown_cam(now);
    let grid_geo = app.vp.show_grid.then(|| {
        Arc::new(grid::build(&shown, app.vp.tiles[i].kind, size, &app.vp.grid))
    });
    if let (true, Some(g)) = (active, &grid_geo) {
        app.vp.grid_readout = g.spacing;
    }
    let view = ViewParams {
        camera: shown,
        shading: app.vp.tiles[i].shading,
        edged: app.vp.tiles[i].edged,
        grid: grid_geo,
        overlay: gizmo_of(app, items)
            .map(|(kind, c)| {
                let cam = &app.vp.tiles[i].cam;
                let hot = match &app.vp.drag {
                    Some(Drag::Tool { tile, handle, .. }) if *tile == i => handle.map(|h| h.0),
                    _ => hover.and_then(|h| {
                        gizmo::hit(kind, cam, c, size, DVec2::new((h.x - rect.min.x) as f64, (h.y - rect.min.y) as f64))
                    }),
                };
                let colors = [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z];
                gizmo::segments(kind, cam, c, size.y, colors, hot, theme::ACCENT)
            })
            .unwrap_or_default(),
    };
    app.backend.paint(&painter, rect, &view, items);

    // Cursor readout on the construction plane.
    if let Some(h) = hover {
        let (n, _, _) = grid::plane_of(app.vp.tiles[i].kind, app.vp.tiles[i].cam.back());
        let px = DVec2::new((h.x - rect.min.x) as f64, (h.y - rect.min.y) as f64);
        app.vp.cursor_world = app.vp.tiles[i].cam.plane_point(px, size, n, 0.0);
    }

    // View cube (handles its own clicks and drags before picking).
    let click_pos = if resp.clicked_by(PointerButton::Primary) {
        resp.interact_pointer_pos()
    } else {
        None
    };
    let mut gizmo_hit = false;
    if app.vp.show_gizmo {
        let half = viewcube::size_px(app.vp.cube_size);
        let alpha = if active { 1.0 } else { viewcube::INACTIVE_OPACITY };
        let cam = app.vp.tiles[i].cam;
        let rot = app.vp.cube_rot(&shown);
        let compass = app.vp.show_compass.then_some(app.vp.north_deg);
        let look = CubeLook { half, alpha, rot, compass };
        let under = view_cube(&painter, rect, look, click_pos.or(hover));
        if let (Some(_), Some(h)) = (click_pos, under) {
            gizmo_hit = true;
            match h {
                CubeHit::Home => app.vp.home(i, &app.st),
                CubeHit::Region(s) => app.vp.orient(i, s),
                CubeHit::Roll(cw) => app.vp.roll(i, cw),
                CubeHit::Neighbour(k) => {
                    let rel = app.vp.cube_rot(&cam);
                    app.vp.orient(i, viewcube::neighbour(rel, k));
                }
                CubeHit::Compass(CompassHit::Letter(k)) => app.vp.look_from(i, k),
                CubeHit::Compass(CompassHit::Ring) => {}
            }
        }
        // Dragging the cube orbits; letting go near a region snaps to it.
        // Dragging the compass ring only turns the view.
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(p) = resp.interact_pointer_pos() {
                let d = p - cube_centre(rect, half);
                let d = DVec2::new(d.x as f64, d.y as f64);
                let on_ring = compass.is_some_and(|n| viewcube::compass_hit(d, half as f64, rot, n).is_some());
                if cube_area(rect, half).contains(p) {
                    app.vp.tiles[i].remember();
                    app.vp.drag = Some(Drag::Cube { tile: i });
                } else if on_ring {
                    app.vp.tiles[i].remember();
                    app.vp.drag = Some(Drag::Compass { tile: i });
                }
            }
        }
        if matches!(app.vp.drag, Some(Drag::Compass { tile }) if tile == i) {
            gizmo_hit = true;
            if resp.dragged_by(PointerButton::Primary) {
                let d = resp.drag_delta();
                let t = &mut app.vp.tiles[i];
                let pivot = t.cam.target;
                t.cam.orbit_turntable(DVec2::new(d.x as f64, 0.0), pivot);
                if t.kind != ViewKind::Perspective {
                    t.kind = ViewKind::User;
                }
            }
            if resp.drag_stopped_by(PointerButton::Primary) {
                app.vp.drag = None;
            }
        }
        if matches!(app.vp.drag, Some(Drag::Cube { tile }) if tile == i) {
            gizmo_hit = true;
            if resp.dragged_by(PointerButton::Primary) {
                let d = resp.drag_delta();
                let t = &mut app.vp.tiles[i];
                let pivot = t.cam.target;
                t.cam.orbit_turntable(DVec2::new(d.x as f64, d.y as f64), pivot);
                if t.kind != ViewKind::Perspective {
                    t.kind = ViewKind::User;
                }
            }
            if resp.drag_stopped_by(PointerButton::Primary) {
                app.vp.drag = None;
                let rel = app.vp.cube_rot(&app.vp.tiles[i].cam);
                if let Some(s) = viewcube::snap(rel * DVec3::Z, viewcube::SNAP_DEG) {
                    app.vp.orient_snapped(i, s);
                }
            }
        }
    }

    navigate(app, ui, &resp, i, rect);
    tools(app, ui, &resp, i, rect, items, gizmo_hit, &painter, &view);

    // Quad-style context menu: right-click activates without changing selection.
    resp.context_menu(|ui| {
        app.vp.layout.active = i;
        ui.label(RichText::new("Transform").small().color(theme::TEXT_DIM));
        for (tool, text) in [(Tool::Select, "Select   Q"), (Tool::Move, "Move   W"), (Tool::Rotate, "Rotate   E"), (Tool::Scale, "Scale   R")] {
            if ui.selectable_label(app.tool == tool, text).clicked() {
                app.tool = tool;
            }
        }
        ui.separator();
        ui.label(RichText::new("Display").small().color(theme::TEXT_DIM));
        if ui.button("Hide Selection   Alt+H").clicked() {
            app.hide_selected();
        }
        if ui.button("Hide Unselected   Alt+I").clicked() {
            app.st.hide_unselected();
        }
        if ui.button("Unhide All   Alt+U").clicked() {
            app.unhide_all();
        }
        let iso = if app.isolated.is_empty() { "Isolate Selection   Alt+Q" } else { "End Isolate   Alt+Q" };
        if ui.button(iso).clicked() {
            app.toggle_isolate();
        }
        if ui.button("Zoom Extents   Z").clicked() {
            app.vp.zoom_extents(&app.st, Some(i), true);
        }
        if ui.button("Zoom Region   Ctrl+W").clicked() {
            app.vp.zoom_region = true;
        }
        if ui.button("Set Current View as Front").clicked() {
            app.vp.set_front(i);
        }
        ui.separator();
        if ui.add_enabled(!app.st.selection.is_empty(), egui::Button::new("Delete   Del")).clicked() {
            app.st.delete_selected();
        }
        if ui.button("Properties (Modify panel)").clicked() {
            app.tab = super::PanelTab::Modify;
            if app.shell.aerospace() {
                app.shell.show_tab(super::shell::RightTab::Inspector); // redesign-wire: B
            }
        }
    });

    label_menus(app, ui, i, rect);
    if active && app.vp.toolbar && !app.st.graph.nodes.is_empty() {
        let legend_shown = app.color_by != ColorBy::Object && app.color_by != ColorBy::Cd && items.iter().any(|it| it.mesh.range.is_some());
        context_toolbar(app, ui.ctx(), toolbar_area(rect, legend_shown));
    }

    // Colour legend in the active tile.
    if active && app.color_by != ColorBy::Object && app.color_by != ColorBy::Cd {
        if let Some((lo, hi)) = items.iter().find_map(|it| it.mesh.range) {
            legend(&painter, rect, lo, hi, app.color_by);
        }
    }
    // Decimation note.
    let decimated: usize = items.iter().filter(|it| it.mesh.is_decimated()).count();
    if decimated > 0 && active {
        painter.text(
            rect.left_bottom() + vec2(6.0, -6.0),
            Align2::LEFT_BOTTOM,
            format!("{decimated} object(s) decimated for display (>{} tris)", mesh::MAX_DISPLAY_TRIS),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    }
    let border = if active {
        Stroke::new(2.0_f32, theme::ACCENT)
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(0x2A, 0x2A, 0x2A))
    };
    painter.rect_stroke(rect, 0.0, border, StrokeKind::Inside);
}

/// Where the contextual toolbar may sit in a view: under the label menus,
/// above the decimation note, left of the colour legend when one is shown.
/// The toolbar is centred on the bottom of this area.
fn toolbar_area(rect: Rect, legend_shown: bool) -> Rect {
    let right = rect.right() - 8.0 - if legend_shown { 160.0 } else { 0.0 };
    Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 30.0), pos2(right.max(rect.left() + 8.0), rect.bottom() - 22.0))
}

/// Words (with a glyph) for results that are not current, from the cook
/// state; `None` when what is shown is current.
pub fn freshness(cs: Option<&crate::state::CookStatus>) -> Option<(&'static str, &'static str)> {
    let cs = cs?;
    Some(if cs.busy {
        ("○ Updating", "A cook is running; the views show the last finished results until it ends")
    } else if cs.stopped {
        ("⚠ Stopped", "The cook was stopped; the views show results older than the current parameters")
    } else if cs.stale {
        ("⚠ Stale", "The views show results older than the current parameters")
    } else {
        return None;
    })
}

/// The floating toolbar over the active view. It acts on the selection
/// (tools, frame, isolate, hide, measure, compare, export) and on the view
/// (display mode, single or quad). It is its own layer, so a click on it
/// never reaches the view below; it reads cached state only and builds no
/// geometry.
fn context_toolbar(app: &mut VernonApp, ctx: &egui::Context, area: Rect) {
    if area.width() < 160.0 || area.height() < 40.0 {
        return;
    }
    egui::Area::new(egui::Id::new("viewport_context_toolbar"))
        .order(egui::Order::Middle)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(area.center_bottom())
        .constrain_to(area)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .fill(theme::SURFACE_RAISED)
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.set_max_width(area.width() - 16.0);
                    ui.horizontal_wrapped(|ui| toolbar_contents(app, ui));
                });
        });
}

fn toolbar_contents(app: &mut VernonApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let sel = app.st.selection.clone();
    let what = match sel.len() {
        0 => "No selection".to_string(),
        1 => app.st.name(sel[0]).to_string(),
        n => format!("{n} objects"),
    };
    ui.label(RichText::new(what).strong().color(theme::TEXT));
    if let Some((text, tip)) = freshness(app.st.cook_status().as_ref()) {
        ui.label(RichText::new(text).color(theme::WARN)).on_hover_text(tip);
    }
    ui.separator();

    if !sel.is_empty() {
        for (tool, name, action) in [
            (Tool::Select, "Select", Action::ToolSelect),
            (Tool::Move, "Move", Action::ToolMove),
            (Tool::Rotate, "Rotate", Action::ToolRotate),
            (Tool::Scale, "Scale", Action::ToolScale),
        ] {
            if ui.selectable_label(app.tool == tool, name).on_hover_text(with_key(tool.prompt(), action)).clicked() {
                app.tool = tool;
            }
        }
        ui.separator();
    }

    let i = app.vp.layout.active.min(3);
    let mode = ShadeMode::of(app.vp.tiles[i].shading, app.color_by);
    for m in ShadeMode::ALL {
        if ui.selectable_label(mode == m, m.short()).on_hover_text(with_key(m.help(), m.action())).clicked() {
            set_shade(app, m);
        }
    }
    ui.separator();

    let frame_tip = if sel.is_empty() { "Frame everything in this view" } else { "Frame the selection in this view" };
    if ui.button("Frame").on_hover_text(with_key(frame_tip, Action::FrameSelection)).clicked() {
        app.vp.frame_selection(&app.st);
    }
    if !sel.is_empty() {
        let iso = if app.isolated.is_empty() { "Isolate" } else { "End isolate" };
        if ui.button(iso).on_hover_text(with_key("Hide everything but the selection", Action::Isolate)).clicked() {
            app.toggle_isolate();
        }
        if ui.button("Hide").on_hover_text(with_key("Hide the selection", Action::HideSelected)).clicked() {
            app.hide_selected();
        }
        ui.menu_button("Measure", |ui| measure(app, ui, &sel));
        let pair = (sel.len() == 2).then(|| (sel[0], sel[1]));
        let compare = ui
            .add_enabled(pair.is_some(), egui::Button::new("Compare"))
            .on_hover_text("Compare the two selected objects side by side, with their reports")
            .on_disabled_hover_text("Select exactly two objects to compare them");
        if let (true, Some((a, b))) = (compare.clicked(), pair) {
            let (a, b) = (app.st.display_node(a), app.st.display_node(b));
            app.vp.compare.open_pair(a, b);
        }
        let export = ui
            .add_enabled(sel.len() == 1, egui::Button::new("Export…"))
            .on_hover_text("Write the selected object's geometry to a file you choose")
            .on_disabled_hover_text("Select one object to export it");
        if export.clicked() {
            super::export::open(app);
        }
    }
    if app.isolated.is_empty() && !app.st.scene.hidden.is_empty() && ui.button("Unhide all").clicked() {
        app.unhide_all();
    }
    ui.separator();
    let layout = app.vp.layout_mode();
    let next = layout.toggled();
    if ui.button(next.label()).on_hover_text(with_key(&format!("Switch to {}", next.label().to_lowercase()), Action::Maximize)).clicked() {
        app.vp.set_layout(next);
    }
}

/// Sizes of the selected objects and the distance between the first two,
/// from their displayed geometry (millimetres, Z up).
fn measure(app: &VernonApp, ui: &mut Ui, sel: &[NodeId]) {
    let geos: Vec<(NodeId, Arc<Geometry>)> =
        sel.iter().filter_map(|id| app.st.geometry(app.st.display_node(*id)).map(|g| (*id, g))).collect();
    if geos.is_empty() {
        ui.label(RichText::new("The selection has no geometry yet.").color(theme::TEXT_DIM));
        return;
    }
    egui::Grid::new("toolbar_measure").num_columns(4).striped(true).show(ui, |ui| {
        for h in ["Object", "Size X", "Size Y", "Size Z"] {
            ui.label(RichText::new(h).color(theme::TEXT_DIM));
        }
        ui.end_row();
        for (id, g) in geos.iter().take(8) {
            let s = g.bounds().size();
            ui.label(app.st.name(*id));
            for v in [s.x, s.y, s.z] {
                ui.label(RichText::new(format!("{v:.3} mm")).monospace());
            }
            ui.end_row();
        }
    });
    if geos.len() > 8 {
        ui.label(RichText::new(format!("and {} more", geos.len() - 8)).color(theme::TEXT_DIM));
    }
    if let [(_, a), (_, b), ..] = geos.as_slice() {
        let d = (a.bounds().center() - b.bounds().center()).length();
        ui.label(RichText::new(format!("Centre distance (first two): {d:.3} mm")).monospace());
    }
    ui.label(RichText::new("Bounding-box sizes of the displayed geometry.").small().color(theme::TEXT_DIM));
}

fn legend(painter: &Painter, rect: Rect, lo: f64, hi: f64, by: ColorBy) {
    let r = Rect::from_min_size(rect.right_bottom() + vec2(-150.0, -40.0), vec2(120.0, 10.0));
    let n = 24;
    for k in 0..n {
        let c = mesh::ramp(k as f64 / (n - 1) as f64);
        let w = r.width() / n as f32;
        painter.rect_filled(
            Rect::from_min_size(pos2(r.left() + w * k as f32, r.top()), vec2(w + 0.5, r.height())),
            0.0,
            Color32::from_rgb(c[0], c[1], c[2]),
        );
    }
    let unit = if by == ColorBy::TempC { "°C" } else { "mm" };
    let f = FontId::proportional(10.0);
    painter.text(r.left_bottom() + vec2(0.0, 2.0), Align2::LEFT_TOP, format!("{lo:.2}"), f.clone(), theme::TEXT);
    painter.text(r.right_bottom() + vec2(0.0, 2.0), Align2::RIGHT_TOP, format!("{hi:.2} {unit}"), f.clone(), theme::TEXT);
    painter.text(r.left_top() - vec2(0.0, 2.0), Align2::LEFT_BOTTOM, by.label(), f, theme::TEXT_DIM);
}

fn navigate(app: &mut VernonApp, ui: &mut Ui, resp: &egui::Response, i: usize, rect: Rect) {
    let size = app.vp.tiles[i].size();
    let alt = ui.input(|inp| inp.modifiers.alt);
    // Wheel zoom about the cursor.
    if resp.contains_pointer() {
        let scroll = ui.input(|inp| inp.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            app.vp.tiles[i].anim = None;
            if let Some(h) = resp.hover_pos() {
                let px = DVec2::new((h.x - rect.min.x) as f64, (h.y - rect.min.y) as f64);
                app.vp.tiles[i].cam.zoom_at(px, size, scroll as f64 / 50.0);
            }
        }
    }
    if resp.drag_started_by(PointerButton::Middle) {
        app.vp.tiles[i].remember();
        app.vp.drag = Some(if alt { Drag::Orbit } else { Drag::Pan });
    }
    if resp.dragged_by(PointerButton::Middle) {
        let d = resp.drag_delta();
        let delta = DVec2::new(d.x as f64, d.y as f64);
        let orbit = alt || matches!(app.vp.drag, Some(Drag::Orbit));
        let t = &mut app.vp.tiles[i];
        if orbit {
            let pivot = t.cam.target;
            match app.vp.orbit {
                OrbitMode::Turntable => t.cam.orbit_turntable(delta, pivot),
                OrbitMode::Arcball => {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let p1 = DVec2::new((p.x - rect.min.x) as f64, (p.y - rect.min.y) as f64);
                        t.cam.orbit_arcball(p1 - delta, p1, size, pivot);
                    }
                }
            }
            if t.kind.is_ortho() && t.kind != ViewKind::User {
                t.kind = ViewKind::User;
            }
            ui.ctx().set_cursor_icon(CursorIcon::AllScroll);
        } else {
            t.cam.pan(delta, size.y);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
    }
    if resp.drag_stopped_by(PointerButton::Middle) {
        app.vp.drag = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn tools(
    app: &mut VernonApp,
    ui: &mut Ui,
    resp: &egui::Response,
    i: usize,
    rect: Rect,
    items: &[DrawItem],
    gizmo_hit: bool,
    painter: &Painter,
    view: &ViewParams,
) {
    let size = app.vp.tiles[i].size();
    let (ctrl, alt) = ui.input(|inp| (inp.modifiers.ctrl || inp.modifiers.command, inp.modifiers.alt));
    let to_px = |p: Pos2| DVec2::new((p.x - rect.min.x) as f64, (p.y - rect.min.y) as f64);

    if gizmo_hit || matches!(app.vp.drag, Some(Drag::Cube { .. } | Drag::Compass { .. })) {
        return;
    }
    // Zoom region (Ctrl+W): the next left drag frames its rectangle.
    if app.vp.zoom_region {
        if resp.drag_started_by(PointerButton::Primary) {
            let from = resp.interact_pointer_pos().unwrap_or(rect.center());
            app.vp.drag = Some(Drag::Zoom { tile: i, from });
        }
        if let (Some(Drag::Zoom { tile, from }), Some(p)) = (&app.vp.drag, resp.interact_pointer_pos()) {
            if *tile == i {
                let r = Rect::from_two_pos(*from, p);
                painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, theme::ACCENT), StrokeKind::Inside);
            }
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            if let (Some(Drag::Zoom { tile, from }), Some(p)) = (app.vp.drag.take(), resp.interact_pointer_pos()) {
                if tile == i {
                    let t = &mut app.vp.tiles[i];
                    t.remember();
                    t.cam.zoom_region(to_px(from), to_px(p), size);
                }
            }
            app.vp.zoom_region = false;
        }
        ui.ctx().set_cursor_icon(CursorIcon::ZoomIn);
        return;
    }
    // Click: pick (locked objects cannot be picked; selection lock keeps
    // the selection).
    if resp.clicked_by(PointerButton::Primary) && !app.selection_locked {
        if let Some(p) = resp.interact_pointer_pos() {
            let cam = app.vp.tiles[i].cam;
            let pickable: Vec<DrawItem> = items.iter().filter(|it| !app.st.is_locked(it.id)).cloned().collect();
            let ppp = ui.ctx().pixels_per_point();
            let hit = app.backend.pick(rect, view, &pickable, p, 4.0, ppp).unwrap_or_else(|| {
                let (o, d) = cam.ray(to_px(p), size);
                let tol = 4.0 * cam.world_per_pixel(size.y);
                pickable
                    .iter()
                    .filter_map(|it| mesh::pick(&it.mesh, o, d, tol).map(|t| (t, it.id)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, id)| id)
            });
            match (hit, ctrl, alt) {
                (Some(id), true, _) => app.st.toggle_select(id),
                (Some(id), _, true) => app.st.selection.retain(|s| *s != id),
                (Some(id), _, _) => app.st.select_only(id),
                (None, false, false) => app.st.clear_selection(),
                _ => {}
            }
        }
    }

    // Drag with the left button: rubber band or transform tool.
    if resp.drag_started_by(PointerButton::Primary) {
        let from = resp.interact_pointer_pos().unwrap_or(rect.center());
        if app.tool == Tool::Select || app.st.selection.is_empty() {
            if !app.selection_locked {
                app.vp.drag = Some(Drag::Band { tile: i, from });
            }
        } else {
            // On a gizmo handle the drag is constrained to its axis.
            let handle = gizmo_of(app, items).and_then(|(kind, c)| {
                gizmo::hit(kind, &app.vp.tiles[i].cam, c, size, to_px(from)).map(|axis| (axis, c))
            });
            // One undo entry for the drag, however many transforms it adds.
            let objects = app.st.selection.clone();
            let (targets, errors) = app.st.as_one_undo_step(|st| {
                let mut targets = Vec::new();
                let mut errors = Vec::new();
                for obj in objects {
                    if st.is_locked(obj) {
                        continue;
                    }
                    match st.ensure_transform(obj) {
                        Ok(t) => {
                            let p = &st.graph.nodes[&t].params;
                            let tr = p.vec3("translate").unwrap_or_default();
                            let ro = p.vec3("rotate").unwrap_or_default();
                            let sc = p.float("scale").unwrap_or(1.0);
                            targets.push((t, tr, ro, sc));
                        }
                        Err(e) => errors.push(e),
                    }
                }
                (targets, errors)
            });
            for e in errors {
                app.st.error_text(e);
            }
            app.vp.drag = Some(Drag::Tool {
                tile: i,
                targets,
                total: egui::Vec2::ZERO,
                handle,
            });
        }
    }
    if resp.dragged_by(PointerButton::Primary) {
        let delta = resp.drag_delta();
        let cam = app.vp.tiles[i].cam;
        let snap = app.snap.then_some(app.vp.grid_readout);
        let angle_snap = app.angle_snap;
        let tool = app.tool;
        match &mut app.vp.drag {
            Some(Drag::Band { tile, from }) if *tile == i => {
                if let Some(p) = resp.interact_pointer_pos() {
                    let r = Rect::from_two_pos(*from, p);
                    painter.rect_filled(r, 0.0, theme::ACCENT.gamma_multiply(0.08));
                    painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, theme::ACCENT), StrokeKind::Inside);
                }
            }
            Some(Drag::Tool { tile, targets, total, handle }) if *tile == i => {
                *total += delta;
                let w = cam.world_per_pixel(size.y);
                let drag = DVec2::new(total.x as f64, total.y as f64);
                for (id, tr, ro, sc) in targets.iter() {
                    match tool {
                        Tool::Move => {
                            let mut v = match handle {
                                Some((axis, c)) => {
                                    let mut d = DVec3::ZERO;
                                    d[*axis] = gizmo::axis_drag(&cam, *c, *axis, drag, size);
                                    *tr + d
                                }
                                None => *tr + (cam.right() * total.x as f64 - cam.up() * total.y as f64) * w,
                            };
                            if let Some(s) = snap {
                                v = (v / s).round() * s;
                            }
                            app.st.set_param_silent(*id, "translate", ParamValue::Vec3(v));
                        }
                        Tool::Rotate => {
                            let axis = handle.map_or(2, |h| h.0);
                            let mut a = ro[axis] + total.x as f64 * 0.5;
                            if angle_snap {
                                a = (a / 5.0).round() * 5.0;
                            }
                            let mut v = *ro;
                            v[axis] = a;
                            app.st.set_param_silent(*id, "rotate", ParamValue::Vec3(v));
                        }
                        Tool::Scale => {
                            let f = (-(total.y as f64) * 0.01).exp();
                            app.st.set_param_silent(*id, "scale", ParamValue::Float((sc * f).clamp(0.001, 1000.0)));
                        }
                        Tool::Select => {}
                    }
                }
            }
            _ => {}
        }
    }
    if resp.drag_stopped_by(PointerButton::Primary) {
        if let Some(Drag::Band { tile, from }) = app.vp.drag.take() {
            if tile == i {
                if let Some(p) = resp.interact_pointer_pos() {
                    let r = Rect::from_two_pos(from, p);
                    let cam = app.vp.tiles[i].cam;
                    let inside: Vec<NodeId> = items
                        .iter()
                        .filter(|it| !app.st.is_locked(it.id))
                        .filter(|it| {
                            let c: Vec3 = it.mesh.center();
                            cam.project(c.as_dvec3(), size)
                                .is_some_and(|(s, _)| r.contains(to_screen(rect, s)))
                        })
                        .map(|it| it.id)
                        .collect();
                    if !ctrl {
                        app.st.clear_selection();
                    }
                    for id in inside {
                        if !app.st.selection.contains(&id) {
                            app.st.selection.push(id);
                        }
                    }
                }
            }
        } else {
            app.vp.drag = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::build_registry;

    #[test]
    fn start_panel_fits_narrow_viewport_areas() {
        assert_eq!(welcome_width(1200.0), 380.0);
        assert_eq!(welcome_width(300.0), 260.0);
        assert_eq!(welcome_width(100.0), 200.0);
    }

    /// Spec golden 12: scene undo (Ctrl+Z) and viewport undo (Shift+Z) are
    /// separate histories.
    #[test]
    fn golden_undo_split() {
        let mut st = AppState::new(build_registry());
        let b = st.create("geo.box").unwrap();
        let t = st.ensure_transform(b).unwrap();
        let moved = |st: &AppState| st.graph.nodes[&t].params.vec3("translate").unwrap();
        let mut vp = Viewports::default();
        let cam0 = vp.tiles[3].cam;

        // Move the object (scene history), then orbit the perspective tile.
        let offset = DVec3::new(10.0, 0.0, 0.0);
        st.set_param(t, "translate", ParamValue::Vec3(offset), 100.0);
        vp.tiles[3].remember();
        vp.tiles[3].cam.orbit_turntable(DVec2::new(40.0, 10.0), DVec3::ZERO);
        let cam1 = vp.tiles[3].cam;
        assert_ne!(cam0, cam1);

        // Ctrl+Z reverts the move and leaves the camera.
        assert!(st.undo());
        assert_eq!(moved(&st), DVec3::ZERO);
        assert_eq!(vp.tiles[3].cam, cam1);

        // Shift+Z reverts the orbit and leaves the object.
        assert!(st.redo());
        vp.view_undo(3);
        assert_eq!(vp.tiles[3].cam, cam0);
        assert_eq!(moved(&st), offset);
        vp.view_redo(3);
        assert_eq!(vp.tiles[3].cam, cam1);
    }

    #[test]
    fn view_changes_animate_from_the_old_camera_to_the_new() {
        let mut vp = Viewports::default();
        let before = vp.tiles[0].cam;
        vp.orient(0, IVec3::X);
        let after = vp.tiles[0].cam;
        assert_eq!(after.rot, ViewKind::Front.rotation(), "the state changes at once");
        // Before the first frame, the old view is still what is drawn.
        assert_eq!(vp.tiles[0].shown_cam(5.0), before);
        assert!(vp.tiles[0].tick(5.0));
        assert_eq!(vp.tiles[0].shown_cam(5.0), before);
        // Half way in time is half way in angle (the easing is symmetric).
        let mid = vp.tiles[0].shown_cam(5.0 + viewcube::TRANSITION_S / 2.0);
        let total = before.rot.angle_between(after.rot);
        assert!((mid.rot.angle_between(before.rot) - total / 2.0).abs() < 1e-9);
        // Then it ends on exactly the new view.
        assert!(!vp.tiles[0].tick(5.0 + viewcube::TRANSITION_S + 0.01));
        assert_eq!(vp.tiles[0].shown_cam(9.0), after);
        // Off: the view just jumps.
        vp.animate_views = false;
        vp.orient(0, IVec3::Y);
        assert!(vp.tiles[0].anim.is_none());
        // Navigating cancels a running transition.
        vp.animate_views = true;
        vp.orient(0, IVec3::Z);
        assert!(vp.tiles[0].anim.is_some());
        vp.zoom_step(0, 1.0);
        assert!(vp.tiles[0].anim.is_none());
    }

    #[test]
    fn current_view_can_become_the_front_of_the_cube() {
        let mut vp = Viewports { animate_views: false, ..Default::default() };
        vp.orient(1, IVec3::Y);
        let stored = vp.tiles[1].cam;
        vp.set_front(1);
        assert_eq!(vp.tiles[1].cam, stored, "storing does not move the camera");
        assert_eq!(vp.tiles[1].kind, ViewKind::Front);
        assert_eq!(viewcube::facing(vp.cube_rot(&stored)), Some(IVec3::X));
        // The Front region and the Front command now give the stored view.
        vp.orient(0, IVec3::X);
        assert!(vp.tiles[0].cam.rot.dot(stored.rot).abs() > 1.0 - 1e-9);
        vp.set_view(2, ViewKind::Front);
        assert!(vp.tiles[2].cam.rot.dot(stored.rot).abs() > 1.0 - 1e-9);
        // The neighbours follow: the cube's Left is 90 degrees round from it.
        vp.orient(0, IVec3::Y);
        assert!((vp.tiles[0].cam.back() + DVec3::X).length() < 1e-9);
        // Top stays on top.
        vp.orient(0, IVec3::Z);
        assert!((vp.tiles[0].cam.back() - DVec3::Z).length() < 1e-9);
        // The grid still lies in the plane the rotated side view faces.
        let g = grid::build(&vp.tiles[2].cam, vp.tiles[2].kind, DVec2::new(400.0, 300.0), &vp.grid);
        assert!(g.segments.iter().all(|s| s.a.y == 0.0 && s.b.y == 0.0));
        // Reset restores the standard views, leaving cameras alone.
        let cam = vp.tiles[2].cam;
        vp.reset_front();
        assert_eq!(vp.tiles[2].cam, cam);
        vp.orient(0, IVec3::X);
        assert!((vp.tiles[0].cam.back() - DVec3::X).length() < 1e-9);
    }

    #[test]
    fn compass_letters_turn_the_view_and_keep_elevation() {
        let mut vp = Viewports { animate_views: false, ..Default::default() };
        let elev = vp.tiles[3].cam.back().z;
        vp.look_from(3, 3); // West: +Y at a north angle of 0.
        let b = vp.tiles[3].cam.back();
        assert!((b.z - elev).abs() < 1e-9);
        assert!(b.y > 0.0 && b.x.abs() < 1e-9);
        assert_eq!(vp.tiles[3].kind, ViewKind::Perspective);
        // North angle 90 moves north onto +Y.
        vp.north_deg = 90.0;
        vp.look_from(1, 0);
        assert!((vp.tiles[1].cam.back() - DVec3::Y).length() < 1e-9);
        assert_eq!(vp.tiles[1].kind, ViewKind::Left, "still a face view");
    }

    #[test]
    fn view_cube_orients_rolls_and_keeps_history() {
        let mut vp = Viewports::default();
        // A face gives the named view; an edge in an orthographic tile a
        // user view; a corner in the perspective tile stays perspective.
        vp.orient(0, -IVec3::Y);
        assert_eq!(vp.tiles[0].kind, ViewKind::Right);
        vp.orient(0, IVec3::new(1, 0, 1));
        assert_eq!(vp.tiles[0].kind, ViewKind::User);
        assert!((vp.tiles[0].cam.back() - DVec3::new(1.0, 0.0, 1.0).normalize()).length() < 1e-12);
        vp.orient(3, IVec3::ONE);
        assert_eq!(vp.tiles[3].kind, ViewKind::Perspective);
        assert!(!vp.tiles[3].cam.ortho);
        // Four clockwise rolls of a face view come back to it.
        vp.orient(1, IVec3::NEG_Y);
        let front = vp.tiles[1].cam.rot;
        for _ in 0..4 {
            vp.roll(1, true);
        }
        assert!(vp.tiles[1].cam.rot.dot(front).abs() > 1.0 - 1e-9);
        // Each step is one view-undo entry.
        vp.view_undo(1);
        vp.view_undo(1);
        vp.view_undo(1);
        vp.view_undo(1);
        assert!(vp.tiles[1].cam.rot.dot(front).abs() > 1.0 - 1e-9);
    }
}
