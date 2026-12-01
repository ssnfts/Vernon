//! Section card: a raised, rounded block with a heading row, an optional
//! status chip, and a body that collapses. The collapse state is keyed by an
//! explicit id, never by the title text, so repeated titles stay separate.

use eframe::egui::{self, Frame, Id, Margin, RichText, Sense, Stroke, Ui, WidgetInfo, WidgetType};

use super::{focus_ring, status_chip, Status};
use crate::theme;

/// Result of drawing a card.
pub struct SectionResponse<R> {
    /// The body's return value, `None` while collapsed.
    pub body: Option<R>,
    /// Whether the card is open after this frame.
    pub open: bool,
    /// The heading row was clicked (and toggled the card).
    pub toggled: bool,
}

#[must_use]
pub struct SectionCard<'a> {
    id: Id,
    title: &'a str,
    status: Option<(Status, &'a str)>,
    default_open: bool,
    collapsible: bool,
}

impl<'a> SectionCard<'a> {
    /// `id` must identify the card's subject (node, report, setting group).
    pub fn new(id: Id, title: &'a str) -> Self {
        Self { id, title, status: None, default_open: true, collapsible: true }
    }
    pub fn status(mut self, status: Status, text: &'a str) -> Self {
        self.status = Some((status, text));
        self
    }
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }
    pub fn fixed(mut self) -> Self {
        self.collapsible = false;
        self
    }

    /// Whether the card with `id` is open (for the shell to persist).
    pub fn is_open(ctx: &egui::Context, id: Id, default_open: bool) -> bool {
        ctx.data(|d| d.get_temp::<bool>(id.with("open"))).unwrap_or(default_open)
    }

    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> SectionResponse<R> {
        let key = self.id.with("open");
        let mut open = !self.collapsible || Self::is_open(ui.ctx(), self.id, self.default_open);
        let mut toggled = false;
        let pad = theme::SPACE_3 as i8;
        let frame = Frame::new()
            .fill(theme::SURFACE_RAISED)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(theme::RADIUS_LG)
            .inner_margin(Margin::same(pad));
        let out = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let row = ui.horizontal(|ui| {
                    if self.collapsible {
                        let arrow = if open { "▾" } else { "▸" };
                        ui.label(RichText::new(arrow).color(theme::TEXT_DIM));
                    }
                    ui.label(RichText::new(self.title).text_style(theme::section_style()).color(theme::TEXT));
                    if let Some((s, t)) = self.status {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| status_chip(ui, s, t));
                    }
                });
                if self.collapsible {
                    let resp = ui.interact(row.response.rect, self.id.with("header"), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(WidgetType::CollapsingHeader, true, open, self.title));
                    focus_ring(ui, &resp, row.response.rect, theme::RADIUS_SM);
                    if resp.clicked() {
                        open = !open;
                        toggled = true;
                        ui.ctx().data_mut(|d| d.insert_temp(key, open));
                    }
                }
                if open {
                    ui.add_space(theme::SPACE_2);
                    Some(body(ui))
                } else {
                    None
                }
            })
            .inner;
        ui.add_space(theme::SPACE_2);
        SectionResponse { body: out, open, toggled }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::components::testing;

    #[test]
    fn header_click_toggles_and_hides_body() {
        let ctx = testing::ctx();
        let id = Id::new("node-7").with("mesh");
        let card = || SectionCard::new(id, "Mesh").status(Status::Pass, "");
        let r = testing::frame(&ctx, vec![], |ui| card().show(ui, |_| 42));
        assert_eq!((r.body, r.open), (Some(42), true));
        let pos = egui::pos2(60.0, 24.0);
        let rs = testing::click(&ctx, pos, |ui| card().show(ui, |_| 42));
        assert!(rs.iter().any(|r| r.toggled));
        let r = testing::frame(&ctx, vec![], |ui| card().show(ui, |_| 42));
        assert!(!r.open && r.body.is_none());
        assert!(!SectionCard::is_open(&ctx, id, true));
    }

    #[test]
    fn same_title_different_ids_are_independent() {
        let ctx = testing::ctx();
        let (a, b) = (Id::new("a"), Id::new("b"));
        ctx.data_mut(|d| d.insert_temp(a.with("open"), false));
        let (ra, rb) = testing::frame(&ctx, vec![], |ui| {
            (SectionCard::new(a, "Report").show(ui, |_| ()), SectionCard::new(b, "Report").show(ui, |_| ()))
        });
        assert!(!ra.open && rb.open);
    }

    #[test]
    fn fixed_card_ignores_stored_state() {
        let ctx = testing::ctx();
        let id = Id::new("f");
        ctx.data_mut(|d| d.insert_temp(id.with("open"), false));
        let r = testing::frame(&ctx, vec![], |ui| SectionCard::new(id, "Units").fixed().show(ui, |_| 1));
        assert_eq!(r.body, Some(1));
    }

    #[test]
    fn default_closed() {
        let ctx = testing::ctx();
        let r = testing::frame(&ctx, vec![], |ui| SectionCard::new(Id::new("c"), "Log").default_open(false).show(ui, |_| 1));
        assert!(r.body.is_none());
    }
}
