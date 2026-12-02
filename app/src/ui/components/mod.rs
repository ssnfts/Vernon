//! Reusable presentation primitives for the workspace shell.
//!
//! Every component here only paints and reports what the user did. None of
//! them touches the document, starts a cook, probes a backend or calls a
//! tool: the owning view reads the returned response and dispatches.
//! Colours, spacing and type come from [`crate::theme`]; no literal RGB.
//!
//! - [`button`]: primary, secondary, ghost and danger buttons with a
//!   disabled reason.
//! - [`chip`]: status chip that always shows a glyph and a word.
//! - [`header`]: panel header with title, subtitle and trailing actions.
//! - [`numeric`]: number field with unit, range and reset.
//! - [`segmented`]: segmented control with arrow-key navigation.
//! - [`card`]: collapsible section card with a stable id.

// The shell, viewport and workflow packages consume these.
#![allow(dead_code)]

pub mod button;
pub mod card;
pub mod chip;
pub mod header;
pub mod numeric;
pub mod segmented;

// The public surface for the views that consume the components.
#[allow(unused_imports)]
pub use button::{Button, ButtonKind};
#[allow(unused_imports)]
pub use card::SectionCard;
#[allow(unused_imports)]
pub use chip::{status_chip, Status};
#[allow(unused_imports)]
pub use header::panel_header;
#[allow(unused_imports)]
pub use numeric::{NumericField, NumericResponse};
#[allow(unused_imports)]
pub use segmented::segmented;

use eframe::egui::{Rect, Response, Stroke, StrokeKind, Ui};

use crate::theme;

/// Paint the shared keyboard focus ring around `rect` when `resp` has focus.
pub fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, radius: u8) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            radius as f32 + 1.0,
            Stroke::new(theme::FOCUS_WIDTH, theme::FOCUS),
            StrokeKind::Outside,
        );
    }
}

/// Visual state of an interactive element, in priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interaction {
    Disabled,
    Pressed,
    Hovered,
    Idle,
}

impl Interaction {
    pub fn of(resp: &Response, enabled: bool) -> Self {
        if !enabled {
            Self::Disabled
        } else if resp.is_pointer_button_down_on() {
            Self::Pressed
        } else if resp.hovered() {
            Self::Hovered
        } else {
            Self::Idle
        }
    }
}

/// Headless egui driving for component tests.
#[cfg(test)]
pub mod testing {
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

    /// A themed context with a fixed screen.
    pub fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx
    }

    fn input(events: Vec<Event>) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events,
            ..Default::default()
        }
    }

    /// Run one frame with `events`, drawing `ui_fn` in a central panel.
    pub fn frame<R>(ctx: &egui::Context, events: Vec<Event>, mut ui_fn: impl FnMut(&mut egui::Ui) -> R) -> R {
        let mut out = None;
        let _ = ctx.run(input(events), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| out = Some(ui_fn(ui)));
        });
        out.expect("frame ran")
    }

    /// Frames that move the pointer to `pos`, press and release it.
    pub fn click_events(pos: Pos2) -> [Vec<Event>; 3] {
        let btn = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [vec![Event::PointerMoved(pos)], vec![btn(true)], vec![btn(false)]]
    }

    /// A key press (and release) event.
    pub fn key(key: egui::Key) -> Vec<Event> {
        let ev = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        vec![ev(true), ev(false)]
    }

    /// Click at `pos`, returning the value `ui_fn` returns on every frame.
    pub fn click<R>(ctx: &egui::Context, pos: Pos2, mut ui_fn: impl FnMut(&mut egui::Ui) -> R) -> Vec<R> {
        click_events(pos).into_iter().map(|ev| frame(ctx, ev, &mut ui_fn)).collect()
    }
}
