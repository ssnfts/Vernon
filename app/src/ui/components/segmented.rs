//! Segmented control: a row of mutually exclusive options. The selected
//! segment has the selection fill and an accent underline; Left/Right move
//! the selection while any segment has keyboard focus.

use eframe::egui::{self, Align2, Id, Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo, WidgetType};

use super::{focus_ring, Interaction};
use crate::theme;

/// Index after a Left (-1) or Right (+1) step, clamped at the ends.
pub fn step(selected: usize, len: usize, delta: i32) -> usize {
    if len == 0 {
        return 0;
    }
    (selected as i64 + delta as i64).clamp(0, len as i64 - 1) as usize
}

/// Draw the control. Returns true when `selected` changed.
pub fn segmented(ui: &mut Ui, id: Id, selected: &mut usize, options: &[&str]) -> bool {
    let before = *selected;
    if options.is_empty() {
        return false;
    }
    *selected = (*selected).min(options.len() - 1);
    let font = TextStyle::Button.resolve(ui.style());
    let enabled = ui.is_enabled();
    let mut any_focus = false;
    let track = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::SPACE_0_5;
            for (i, label) in options.iter().enumerate() {
                let galley = ui.painter().layout_no_wrap((*label).to_owned(), font.clone(), theme::TEXT);
                let size = egui::vec2(galley.size().x + 2.0 * theme::SPACE_3, theme::CONTROL_HEIGHT - 4.0);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let resp = ui.interact(rect, id.with(i), Sense::click());
                let on = i == *selected;
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, enabled, on, *label));
                if resp.clicked() {
                    *selected = i;
                }
                if resp.has_focus() {
                    any_focus = true;
                    // Left/Right belong to this control, not to egui's
                    // directional focus navigation.
                    let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
                    ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
                }
                let fill = match (on, Interaction::of(&resp, enabled)) {
                    (true, _) => theme::ACCENT_MUTED,
                    (false, Interaction::Hovered | Interaction::Pressed) => theme::SURFACE_HOVER,
                    _ => egui::Color32::TRANSPARENT,
                };
                let text = if !enabled {
                    theme::DISABLED
                } else if on {
                    theme::TEXT
                } else {
                    theme::TEXT_DIM
                };
                let r = theme::RADIUS_SM;
                ui.painter().rect_filled(rect, r as f32, fill);
                if on {
                    let y = rect.bottom() - 1.0;
                    ui.painter().hline(rect.shrink2(egui::vec2(theme::SPACE_2, 0.0)).x_range(), y, Stroke::new(2.0_f32, theme::ACCENT));
                }
                let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min;
                ui.painter().galley_with_override_text_color(pos, galley, text);
                focus_ring(ui, &resp, rect, r);
            }
        })
        .response
        .rect;
    ui.painter().rect_stroke(track.expand(2.0), theme::RADIUS_MD as f32, Stroke::new(1.0_f32, theme::INPUT_BORDER), StrokeKind::Inside);
    if any_focus && enabled {
        let delta = ui.input(|i| {
            i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32
        });
        if delta != 0 {
            *selected = step(*selected, options.len(), delta);
            ui.memory_mut(|m| m.request_focus(id.with(*selected)));
        }
    }
    *selected != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::testing;

    const OPTS: [&str; 3] = ["Split", "Slider", "Overlay"];

    #[test]
    fn step_clamps() {
        assert_eq!(step(0, 3, -1), 0);
        assert_eq!(step(0, 3, 1), 1);
        assert_eq!(step(2, 3, 1), 2);
        assert_eq!(step(0, 0, 1), 0);
    }

    #[test]
    fn click_selects_segment() {
        let ctx = testing::ctx();
        let id = Id::new("seg");
        let mut sel = 0;
        testing::frame(&ctx, vec![], |ui| segmented(ui, id, &mut sel, &OPTS));
        let third = ctx.read_response(id.with(2)).expect("segment 2 drawn").rect.center();
        let changed = testing::click(&ctx, third, |ui| segmented(ui, id, &mut sel, &OPTS));
        assert_eq!(sel, 2);
        assert!(changed.iter().any(|c| *c));
    }

    #[test]
    fn arrow_keys_move_selection() {
        let ctx = testing::ctx();
        let id = Id::new("seg");
        let mut sel = 0;
        testing::frame(&ctx, vec![], |ui| segmented(ui, id, &mut sel, &OPTS));
        ctx.memory_mut(|m| m.request_focus(id.with(0)));
        testing::frame(&ctx, vec![], |ui| segmented(ui, id, &mut sel, &OPTS));
        testing::frame(&ctx, testing::key(egui::Key::ArrowRight), |ui| segmented(ui, id, &mut sel, &OPTS));
        assert_eq!(sel, 1);
        testing::frame(&ctx, testing::key(egui::Key::ArrowLeft), |ui| segmented(ui, id, &mut sel, &OPTS));
        assert_eq!(sel, 0);
    }

    #[test]
    fn out_of_range_selection_is_clamped() {
        let ctx = testing::ctx();
        let mut sel = 9;
        testing::frame(&ctx, vec![], |ui| segmented(ui, Id::new("s"), &mut sel, &OPTS));
        assert_eq!(sel, 2);
        let mut sel = 0;
        assert!(!testing::frame(&ctx, vec![], |ui| segmented(ui, Id::new("e"), &mut sel, &[])));
    }
}
