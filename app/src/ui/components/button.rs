//! Text buttons in four roles. A disabled button keeps its label and shows
//! why it is disabled in readable secondary text, never only in a tooltip.

use eframe::egui::{self, Align2, Color32, Response, Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo, WidgetType};

use super::{focus_ring, Interaction};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one main action of a view: solid accent fill, dark text.
    Primary,
    /// Ordinary action: raised fill with an input border.
    Secondary,
    /// Quiet action: no fill until hovered.
    Ghost,
    /// Destructive or consequential action.
    Danger,
}

/// Fill, text colour and border for a button in a given state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonColors {
    pub fill: Color32,
    pub text: Color32,
    pub stroke: Color32,
}

/// The colour rules, kept pure so they can be checked without a frame.
pub fn colors(kind: ButtonKind, state: Interaction) -> ButtonColors {
    use ButtonKind::*;
    use Interaction::*;
    let c = |fill, text, stroke| ButtonColors { fill, text, stroke };
    if state == Disabled {
        // Disabled loses its role colour but keeps a readable label.
        return c(theme::SURFACE, theme::DISABLED, theme::BORDER);
    }
    match (kind, state) {
        (Primary, Idle) => c(theme::ACCENT, theme::ON_ACCENT, theme::ACCENT),
        (Primary, _) => c(theme::ACCENT_HOVER, theme::ON_ACCENT, theme::ACCENT_HOVER),
        (Secondary, Idle) => c(theme::SURFACE_RAISED, theme::TEXT, theme::INPUT_BORDER),
        (Secondary, Hovered) => c(theme::SURFACE_HOVER, theme::TEXT, theme::TEXT_DIM),
        (Secondary, _) => c(theme::SURFACE_ACTIVE, theme::TEXT, theme::TEXT_DIM),
        (Ghost, Idle) => c(Color32::TRANSPARENT, theme::TEXT, Color32::TRANSPARENT),
        (Ghost, Hovered) => c(theme::SURFACE_HOVER, theme::TEXT, Color32::TRANSPARENT),
        (Ghost, _) => c(theme::SURFACE_ACTIVE, theme::TEXT, Color32::TRANSPARENT),
        (Danger, Idle) => c(theme::SURFACE_RAISED, theme::FAIL_TEXT, theme::FAIL),
        (Danger, _) => c(theme::FAIL, theme::ON_ACCENT, theme::FAIL),
    }
}

/// A text button. Build it, then call [`Button::show`].
#[must_use]
pub struct Button<'a> {
    kind: ButtonKind,
    label: &'a str,
    enabled: bool,
    reason: Option<&'a str>,
    min_width: f32,
}

impl<'a> Button<'a> {
    pub fn new(kind: ButtonKind, label: &'a str) -> Self {
        Self { kind, label, enabled: true, reason: None, min_width: 0.0 }
    }
    pub fn primary(label: &'a str) -> Self {
        Self::new(ButtonKind::Primary, label)
    }
    pub fn secondary(label: &'a str) -> Self {
        Self::new(ButtonKind::Secondary, label)
    }
    pub fn ghost(label: &'a str) -> Self {
        Self::new(ButtonKind::Ghost, label)
    }
    pub fn danger(label: &'a str) -> Self {
        Self::new(ButtonKind::Danger, label)
    }
    /// Disable the button and say why. The reason is drawn beside it.
    pub fn disabled_because(mut self, reason: &'a str) -> Self {
        self.enabled = false;
        self.reason = Some(reason);
        self
    }
    /// Enable or disable without a reason (prefer [`Self::disabled_because`]).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = self.enabled && ui.is_enabled();
        let font = TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(self.label.to_owned(), font, theme::TEXT);
        let pad = egui::vec2(theme::SPACE_3, 0.0);
        let size = egui::vec2((galley.size().x + 2.0 * pad.x).max(self.min_width), theme::CONTROL_HEIGHT);
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(size, sense);
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, self.label));
        if ui.is_rect_visible(rect) {
            let col = colors(self.kind, Interaction::of(&resp, enabled));
            let r = theme::RADIUS_SM;
            ui.painter().rect(rect, r as f32, col.fill, Stroke::new(1.0_f32, col.stroke), StrokeKind::Inside);
            let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min;
            ui.painter().galley_with_override_text_color(pos, galley, col.text);
            focus_ring(ui, &resp, rect, r);
        }
        if let (false, Some(reason)) = (enabled, self.reason) {
            ui.label(egui::RichText::new(reason).small().color(theme::TEXT_DIM));
            return resp.on_disabled_hover_text(reason);
        }
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::testing;
    use ButtonKind::*;
    use Interaction::*;

    #[test]
    fn every_state_is_readable() {
        for kind in [Primary, Secondary, Ghost, Danger] {
            for state in [Idle, Hovered, Pressed, Disabled] {
                let c = colors(kind, state);
                // Transparent fills sit on the panel surface.
                let bg = if c.fill == Color32::TRANSPARENT { theme::SURFACE } else { c.fill };
                let r = theme::contrast_ratio(c.text, bg);
                assert!(r >= 4.5, "{kind:?}/{state:?}: {r:.2}");
            }
        }
    }

    #[test]
    fn primary_uses_dark_text_on_accent() {
        assert_eq!(colors(Primary, Idle).fill, theme::ACCENT);
        assert_eq!(colors(Primary, Idle).text, theme::ON_ACCENT);
    }

    #[test]
    fn click_reports_and_disabled_does_not() {
        let ctx = testing::ctx();
        let pos = egui::pos2(30.0, 20.0);
        let first = testing::frame(&ctx, vec![], |ui| Button::primary("Cook all").show(ui).rect);
        assert!(first.contains(pos), "button at {first:?}");
        assert_eq!(first.height(), theme::CONTROL_HEIGHT);
        let clicks = testing::click(&ctx, pos, |ui| Button::primary("Cook all").show(ui).clicked());
        assert!(clicks.iter().any(|c| *c));

        let ctx = testing::ctx();
        let clicks =
            testing::click(&ctx, pos, |ui| Button::danger("Delete").disabled_because("Nothing selected").show(ui).clicked());
        assert!(clicks.iter().all(|c| !c));
    }

    #[test]
    fn disabled_reason_is_visible_text() {
        let ctx = testing::ctx();
        testing::frame(&ctx, vec![], |ui| {
            let before = ui.cursor().min.y;
            Button::secondary("Run").disabled_because("Solver path not set").show(ui);
            // The reason took vertical space below the button.
            assert!(ui.cursor().min.y - before > theme::CONTROL_HEIGHT);
        });
    }

    #[test]
    fn keyboard_focus_then_enter_clicks() {
        let ctx = testing::ctx();
        let id = testing::frame(&ctx, vec![], |ui| Button::secondary("Apply").show(ui).id);
        ctx.memory_mut(|m| m.request_focus(id));
        let mut clicked = false;
        for ev in [vec![], testing::key(egui::Key::Enter)] {
            clicked |= testing::frame(&ctx, ev, |ui| Button::secondary("Apply").show(ui).clicked());
        }
        assert!(clicked);
    }
}
