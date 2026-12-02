//! Panel header: a title in the section face, an optional subtitle, and a
//! right-aligned slot for the panel's own actions.

use eframe::egui::{self, Layout, RichText, Ui};

use crate::theme;

/// Draw a header row. `actions` lays out right to left in the trailing
/// slot; its return value is passed through.
pub fn panel_header<R>(ui: &mut Ui, title: &str, subtitle: Option<&str>, actions: impl FnOnce(&mut Ui) -> R) -> R {
    let out = ui
        .horizontal(|ui| {
            ui.set_min_height(theme::CONTROL_HEIGHT + theme::SPACE_2);
            ui.vertical(|ui| {
                ui.label(RichText::new(title).text_style(theme::section_style()).color(theme::TEXT));
                if let Some(sub) = subtitle {
                    ui.label(RichText::new(sub).small().color(theme::TEXT_DIM));
                }
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), actions).inner
        })
        .inner;
    let y = ui.cursor().min.y;
    let r = ui.max_rect();
    ui.painter().hline(r.x_range(), y, egui::Stroke::new(1.0_f32, theme::BORDER));
    ui.add_space(theme::SPACE_2);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::{testing, Button};

    #[test]
    fn header_passes_action_through_and_reserves_height() {
        let ctx = testing::ctx();
        let pos = testing::frame(&ctx, vec![], |ui| {
            let top = ui.cursor().min.y;
            let rect = panel_header(ui, "Inspector", Some("2 nodes selected"), |ui| Button::ghost("Close").show(ui).rect);
            assert!(ui.cursor().min.y - top >= theme::CONTROL_HEIGHT);
            // Actions sit at the right edge.
            assert!(rect.max.x > ui.max_rect().center().x);
            rect.center()
        });
        let clicks = testing::click(&ctx, pos, |ui| {
            panel_header(ui, "Inspector", Some("2 nodes selected"), |ui| Button::ghost("Close").show(ui).clicked())
        });
        assert!(clicks.iter().any(|c| *c));
    }

    #[test]
    fn title_uses_heading_family() {
        let id = theme::text_styles()[&theme::section_style()].clone();
        assert_eq!(id.family, theme::heading_family());
        assert_eq!(id.size, 16.0);
    }
}
