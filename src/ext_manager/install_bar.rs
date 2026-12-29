//! O campo de instalar por link ou pasta.
use super::{line, typed, Typed};
use crate::app::App;
use crate::ext::render::paint_icon;
use crate::i18n::tr;
use crate::theme::{col, mixc, with_alpha};
use eframe::egui::{self, FontId, Id, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

const BAR: f32 = 38.0;

impl App {
    /// Um campo só: o ícone e o nome à direita mostram o que foi reconhecido, sem instruções na tela.
    pub(super) fn ext_install_bar(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), BAR), Sense::hover());
        let id = Id::new("ext-link");
        let focus = ui.memory(|m| m.has_focus(id));
        let kind = typed(&self.ext.link);
        let edge = if self.ext.bad { t.c_err() } else if focus { t.c_accent() } else { t.c_line() };
        ui.painter().rect(rect, 9.0, mixc(t.bg, t.fg, 0.05), Stroke::new(if focus { 1.5_f32 } else { 1.0 }, edge), StrokeKind::Inside);
        let (icon, tint) = match &kind { Typed::Folder => ("folder", t.c_accent()), Typed::Repo(_) => ("git-branch", t.c_accent()), _ => ("link", t.c_dim()) };
        paint_icon(ui, Pos2::new(rect.left() + 20.0, rect.center().y), icon, tint, 16.0);

        let mut right = rect.right() - 6.0;
        let mut go = false;
        if self.ext.fetching {
            ui.put(Rect::from_center_size(Pos2::new(right - 14.0, rect.center().y), Vec2::splat(18.0)), egui::Spinner::new().size(16.0).color(t.c_accent()));
            right -= 32.0;
        } else if kind != Typed::Empty {
            let g = ui.painter().layout_no_wrap(tr("Install").into(), FontId::proportional(13.0), t.c_bg());
            let b = Rect::from_min_max(Pos2::new(right - g.size().x - 24.0, rect.top() + 6.0), Pos2::new(right, rect.bottom() - 6.0));
            let r = ui.interact(b, Id::new("ext-install"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().rect_filled(b, 6.0, if r.hovered() { mixc(t.accent, t.fg, 0.2) } else { t.c_accent() });
            ui.painter().galley(b.center() - g.size() / 2.0, g, t.c_bg());
            go = r.clicked();
            right = b.left() - 10.0;
        }
        // com o endereço comprido, o que importa é "dono/projeto"
        if let Typed::Repo(name) = &kind {
            let w = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(12.5), t.c_accent()).size().x.min(rect.width() * 0.35);
            line(ui, Pos2::new(right - w, rect.center().y), name, 12.5, t.c_accent(), w + 1.0);
            right -= w + 12.0;
        }
        let field = Rect::from_min_max(Pos2::new(rect.left() + 36.0, rect.top() + 4.0), Pos2::new(right, rect.bottom() - 4.0));
        let r = ui.put(field, egui::TextEdit::singleline(&mut self.ext.link).id(id).frame(false).hint_text(RichText::new(tr("Paste a link or a folder")).color(with_alpha(t.c_dim(), 0.8))).font(FontId::proportional(13.5)).vertical_align(egui::Align::Center).desired_width(field.width()));
        if r.changed() { self.ext.note(false, String::new()); }
        if go || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) { self.ext_fetch(); }

        if !self.ext.msg.is_empty() {
            let (icon, c) = if self.ext.bad { ("alert", t.c_err()) } else if self.ext.fetching { ("download", t.c_dim()) } else { ("check", col(t.str_)) };
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(24.0, 20.0), Sense::hover());
                paint_icon(ui, r.center(), icon, c, 14.0);
                ui.label(RichText::new(&self.ext.msg).size(12.0).color(c));
            });
        }
    }
}
