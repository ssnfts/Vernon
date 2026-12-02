//! Number field with a visible label, explicit unit, a range and a reset.
//!
//! The field edits a local `f64`; the caller decides what a change means
//! (usually a `set_param` on the document). Values are clamped into the
//! range, and the range is shown on hover beside the unit.

use std::ops::RangeInclusive;

use eframe::egui::{DragValue, Response, RichText, Ui};

use super::Button;
use crate::theme;

/// What happened to the field this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NumericResponse {
    /// The value changed by dragging, typing or reset.
    pub changed: bool,
    /// The reset control was used.
    pub reset: bool,
    /// The editor lost focus after an edit (commit point for undo grouping).
    pub committed: bool,
}

#[must_use]
pub struct NumericField<'a> {
    label: &'a str,
    unit: &'a str,
    range: RangeInclusive<f64>,
    default: Option<f64>,
    decimals: usize,
    speed: f64,
}

impl<'a> NumericField<'a> {
    pub fn new(label: &'a str, unit: &'a str) -> Self {
        Self { label, unit, range: f64::NEG_INFINITY..=f64::INFINITY, default: None, decimals: 3, speed: 0.1 }
    }
    pub fn range(mut self, range: RangeInclusive<f64>) -> Self {
        self.range = range;
        self
    }
    /// The value the reset control restores. Without it there is no reset.
    pub fn default_value(mut self, v: f64) -> Self {
        self.default = Some(v);
        self
    }
    pub fn decimals(mut self, d: usize) -> Self {
        self.decimals = d;
        self
    }
    pub fn speed(mut self, s: f64) -> Self {
        self.speed = s;
        self
    }

    /// Hover text describing the unit and range, e.g. `Range 0 – 50 mm`.
    pub fn range_text(&self) -> String {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let f = |v: f64| if v.is_finite() { format!("{v}") } else if v > 0.0 { "∞".into() } else { "−∞".into() };
        let unit = if self.unit.is_empty() { String::new() } else { format!(" {}", self.unit) };
        format!("Range {} – {}{unit}", f(lo), f(hi))
    }

    pub fn show(self, ui: &mut Ui, value: &mut f64) -> NumericResponse {
        let mut out = NumericResponse::default();
        // A NaN from a bad file would stick; put it back into range.
        if !value.is_finite() {
            *value = self.default.unwrap_or(clamp_finite(0.0, &self.range));
            out.changed = true;
        }
        let range_text = self.range_text();
        ui.horizontal(|ui| {
            let label = ui.label(RichText::new(self.label).color(theme::TEXT));
            let suffix = if self.unit.is_empty() { String::new() } else { format!(" {}", self.unit) };
            let drag: Response = ui
                .add_sized(
                    [ui.available_width().clamp(64.0, 140.0), theme::CONTROL_HEIGHT],
                    DragValue::new(value)
                        .range(self.range.clone())
                        .speed(self.speed)
                        .max_decimals(self.decimals)
                        .suffix(suffix)
                        .custom_formatter(|v, _| format!("{v:.*}", self.decimals)),
                )
                .labelled_by(label.id)
                .on_hover_text(&range_text);
            out.changed |= drag.changed();
            out.committed |= drag.lost_focus() || drag.drag_stopped();
            if let Some(d) = self.default {
                let at_default = (*value - d).abs() <= f64::EPSILON * d.abs().max(1.0);
                let reset = if at_default {
                    Button::ghost("↺").enabled(false).show(ui)
                } else {
                    Button::ghost("↺").show(ui)
                };
                let reset = reset.on_hover_text(format!("Reset to {d}{}", if self.unit.is_empty() { "" } else { " " }) + self.unit);
                if reset.clicked() {
                    *value = d;
                    out.changed = true;
                    out.reset = true;
                    out.committed = true;
                }
            }
        });
        out
    }
}

fn clamp_finite(v: f64, range: &RangeInclusive<f64>) -> f64 {
    v.clamp(*range.start(), *range.end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::testing;
    use eframe::egui;

    #[test]
    fn range_text_includes_unit() {
        let f = NumericField::new("Wall", "mm").range(0.4..=5.0);
        assert_eq!(f.range_text(), "Range 0.4 – 5 mm");
        assert_eq!(NumericField::new("Ratio", "").range_text(), "Range −∞ – ∞");
    }

    #[test]
    fn reset_restores_default() {
        let ctx = testing::ctx();
        let mut v = 3.0;
        let field = || NumericField::new("Wall", "mm").range(0.4..=5.0).default_value(1.2);
        // Find the reset button: the right-most widget in the row.
        let row = testing::frame(&ctx, vec![], |ui| ui.scope(|ui| field().show(ui, &mut v)).response.rect);
        let reset_pos = row.right_center() - egui::vec2(8.0, 0.0);
        let resps = testing::click(&ctx, reset_pos, |ui| field().show(ui, &mut v));
        assert!(resps.iter().any(|r| r.reset && r.changed && r.committed), "{resps:?}");
        assert_eq!(v, 1.2);
    }

    #[test]
    fn no_reset_without_default_and_nan_is_repaired() {
        let ctx = testing::ctx();
        let mut v = f64::NAN;
        let r = testing::frame(&ctx, vec![], |ui| NumericField::new("Gap", "mm").range(1.0..=2.0).show(ui, &mut v));
        assert!(r.changed && !r.reset);
        assert_eq!(v, 1.0);
        let mut v = f64::NAN;
        testing::frame(&ctx, vec![], |ui| NumericField::new("Gap", "mm").default_value(1.5).show(ui, &mut v));
        assert_eq!(v, 1.5);
    }

    #[test]
    fn out_of_range_value_is_clamped() {
        let ctx = testing::ctx();
        let mut v = 99.0;
        testing::frame(&ctx, vec![], |ui| NumericField::new("Wall", "mm").range(0.4..=5.0).show(ui, &mut v));
        testing::frame(&ctx, vec![], |ui| NumericField::new("Wall", "mm").range(0.4..=5.0).show(ui, &mut v));
        assert!(v <= 5.0, "{v}");
    }
}
