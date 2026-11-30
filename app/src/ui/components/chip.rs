//! Status chip: a glyph and a word, so meaning never rests on colour alone.
//!
//! The chip only presents a state the caller already derived from real
//! evidence (a report gate, an operation record). It never infers one.

use eframe::egui::{self, Color32, Response, Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo, WidgetType};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Pass,
    Warning,
    Fail,
    /// A failure the scene declares as expected; never shown as a pass.
    ExpectedFailure,
    Info,
    Running,
    Queued,
    CancelRequested,
    Cancelled,
    Stale,
    Unvalidated,
    Unavailable,
    Neutral,
}

impl Status {
    pub const ALL: [Status; 13] = [
        Status::Pass,
        Status::Warning,
        Status::Fail,
        Status::ExpectedFailure,
        Status::Info,
        Status::Running,
        Status::Queued,
        Status::CancelRequested,
        Status::Cancelled,
        Status::Stale,
        Status::Unvalidated,
        Status::Unavailable,
        Status::Neutral,
    ];

    /// The shape that carries the state without colour.
    pub fn glyph(self) -> &'static str {
        match self {
            Status::Pass => "✔",
            Status::Warning => "⚠",
            Status::Fail => "✖",
            Status::ExpectedFailure => "⊘",
            Status::Info => "ℹ",
            Status::Running => "▶",
            Status::Queued => "⋯",
            Status::CancelRequested => "◼",
            Status::Cancelled => "■",
            Status::Stale => "↻",
            Status::Unvalidated => "?",
            Status::Unavailable => "—",
            Status::Neutral => "•",
        }
    }

    /// Default word shown when the caller passes no text.
    pub fn word(self) -> &'static str {
        match self {
            Status::Pass => "Pass",
            Status::Warning => "Warning",
            Status::Fail => "Fail",
            Status::ExpectedFailure => "Expected failure",
            Status::Info => "Info",
            Status::Running => "Running",
            Status::Queued => "Queued",
            Status::CancelRequested => "Cancel requested",
            Status::Cancelled => "Cancelled",
            Status::Stale => "Stale",
            Status::Unvalidated => "Unvalidated",
            Status::Unavailable => "Unavailable",
            Status::Neutral => "Idle",
        }
    }

    /// Text and glyph colour. Accent is reserved for selection and focus,
    /// so no state borrows it.
    pub fn color(self) -> Color32 {
        match self {
            Status::Pass => theme::SUCCESS,
            Status::Warning | Status::ExpectedFailure => theme::WARNING,
            Status::Fail => theme::FAIL_TEXT,
            Status::Info | Status::Running | Status::CancelRequested => theme::INFO,
            Status::Queued | Status::Cancelled | Status::Stale | Status::Unvalidated => theme::TEXT_DIM,
            Status::Unavailable | Status::Neutral => theme::TEXT_DIM,
        }
    }
}

/// The label a chip shows: the caller's text, or the status word if empty.
pub fn chip_text(status: Status, text: &str) -> String {
    let t = text.trim();
    let word = if t.is_empty() { status.word() } else { t };
    format!("{} {}", status.glyph(), word)
}

/// Draw a status chip. `text` may be empty to use the status word.
pub fn status_chip(ui: &mut Ui, status: Status, text: &str) -> Response {
    let label = chip_text(status, text);
    let font = TextStyle::Small.resolve(ui.style());
    let color = status.color();
    let galley = ui.painter().layout_no_wrap(label.clone(), font, color);
    let pad = egui::vec2(theme::SPACE_2, theme::SPACE_0_5);
    let size = galley.size() + 2.0 * pad;
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
    if ui.is_rect_visible(rect) {
        let r = theme::RADIUS_SM as f32;
        ui.painter().rect(
            rect,
            r,
            theme::SURFACE_RAISED,
            Stroke::new(1.0_f32, theme::mix(color, theme::SURFACE_RAISED, 0.6)),
            StrokeKind::Inside,
        );
        ui.painter().galley(rect.min + pad, galley, color);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::testing;
    use std::collections::HashSet;

    #[test]
    fn glyph_and_text_always_present() {
        for s in Status::ALL {
            let t = chip_text(s, "");
            assert!(t.starts_with(s.glyph()), "{s:?}");
            assert!(t.len() > s.glyph().len() + 1, "{s:?} has a word");
            assert_eq!(chip_text(s, "  "), t);
        }
        assert_eq!(chip_text(Status::Pass, "Cd 0.31 ≤ 0.35"), "✔ Cd 0.31 ≤ 0.35");
    }

    #[test]
    fn states_are_distinct_without_colour() {
        let glyphs: HashSet<_> = Status::ALL.iter().map(|s| s.glyph()).collect();
        let words: HashSet<_> = Status::ALL.iter().map(|s| s.word()).collect();
        assert_eq!(glyphs.len(), Status::ALL.len());
        assert_eq!(words.len(), Status::ALL.len());
    }

    #[test]
    fn expected_failure_never_looks_like_a_pass() {
        assert_ne!(Status::ExpectedFailure.color(), Status::Pass.color());
        assert_ne!(Status::ExpectedFailure.glyph(), Status::Pass.glyph());
    }

    #[test]
    fn colours_readable_on_chip_fill() {
        for s in Status::ALL {
            let r = theme::contrast_ratio(s.color(), theme::SURFACE_RAISED);
            assert!(r >= 4.5, "{s:?}: {r:.2}");
            assert_ne!(s.color(), theme::ACCENT);
        }
    }

    #[test]
    fn glyphs_render_with_bundled_fonts() {
        let ctx = testing::ctx();
        testing::frame(&ctx, vec![], |ui| {
            for s in Status::ALL {
                let r = status_chip(ui, s, "");
                assert!(r.rect.width() > 20.0 && r.rect.height() > 10.0, "{s:?}");
            }
        });
        // Every glyph has a real outline in some registered font (not the
        // replacement box).
        ctx.fonts(|f| {
            for s in Status::ALL {
                let c = s.glyph().chars().next().unwrap();
                assert!(f.has_glyph(&egui::FontId::proportional(12.0), c), "{s:?} glyph {c}");
            }
        });
    }
}
