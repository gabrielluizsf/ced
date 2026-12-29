//! Botão de ligar e desligar.
use crate::i18n::tr;
use crate::theme::{mixc, Theme};
use eframe::egui::{CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2};

pub const SIZE: Vec2 = Vec2::new(32.0, 18.0);

/// `true` = clicado.
pub fn show(ui: &Ui, rect: Rect, id: Id, on: bool, t: &Theme) -> bool {
    let r = ui.interact(rect.expand(4.0), id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if on { tr("Turn off") } else { tr("Turn on") });
    let k = ui.ctx().animate_bool_with_time(id.with("slide"), on, 0.12);
    let off = mixc(t.bg, t.fg, if r.hovered() { 0.3 } else { 0.2 });
    let round = rect.height() / 2.0;
    ui.painter().rect_filled(rect, round, off.lerp_to_gamma(t.c_accent(), k));
    ui.painter().circle_filled(Pos2::new(rect.left() + round + k * (rect.width() - 2.0 * round), rect.center().y), round - 3.0, if on { t.c_bg() } else { t.c_fg() });
    r.clicked()
}
