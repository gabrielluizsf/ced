//! A coluna da esquerda: busca, filtro e uma linha por extensão.
use super::{key_of, line, listed, switch, Act, Only};
use crate::app::App;
use crate::ext::bundled::always_on;
use crate::ext::render::paint_icon;
use crate::ext::{ExtInfo, State};
use crate::i18n::tr;
use crate::theme::{mixc, with_alpha};
use eframe::egui::{self, CursorIcon, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

const ROW: f32 = 54.0;

impl App {
    pub(super) fn ext_list(&mut self, ui: &mut Ui, infos: &[ExtInfo], shown: Option<&ExtInfo>, act: &mut Option<Act>) {
        self.ext_find(ui);
        ui.add_space(8.0);
        self.ext_filter(ui);
        ui.add_space(8.0);
        let rest = ui.available_rect_before_wrap();
        let mut any = false;
        Self::scroll(ui, rest, "ext-list", |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for i in infos {
                let m = &i.manifest;
                let (name, about) = (self.ext_text(i, &m.name), self.ext_text(i, &m.description));
                if !listed(self.ext.view.only, &self.ext.view.find, i.bundled, [&name, &about, &m.id]) { continue; }
                any = true;
                self.ext_list_row(ui, i, &name, &about, shown.is_some_and(|s| key_of(s) == key_of(i)), act);
            }
            if !any { ui.add_space(20.0); ui.vertical_centered(|ui| ui.label(RichText::new(tr("Nothing found")).size(13.0).color(self.theme.c_dim()))); }
        });
    }

    fn ext_find(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
        let id = Id::new("ext-find");
        let edge = if ui.memory(|m| m.has_focus(id)) { t.c_accent() } else { t.c_line() };
        ui.painter().rect(rect, 8.0, mixc(t.bg, t.fg, 0.05), Stroke::new(1.0_f32, edge), StrokeKind::Inside);
        paint_icon(ui, Pos2::new(rect.left() + 17.0, rect.center().y), "search", t.c_dim(), 14.0);
        let field = Rect::from_min_max(Pos2::new(rect.left() + 30.0, rect.top() + 2.0), Pos2::new(rect.right() - 8.0, rect.bottom() - 2.0));
        ui.put(field, egui::TextEdit::singleline(&mut self.ext.view.find).id(id).frame(false).hint_text(RichText::new(tr("Search extensions")).color(with_alpha(t.c_dim(), 0.8))).font(FontId::proportional(13.0)).vertical_align(egui::Align::Center).desired_width(field.width()));
    }

    fn ext_filter(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (only, text) in [(Only::All, tr("All")), (Only::Added, tr("Installed")), (Only::BuiltIn, tr("Built-in"))] {
                let on = self.ext.view.only == only;
                let g = ui.painter().layout_no_wrap(text.into(), FontId::proportional(12.0), if on { t.c_accent() } else { t.c_dim() });
                let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(20.0, 8.0), Sense::click());
                let fill = if on { mixc(t.bg, t.accent, 0.16) } else if resp.hovered() { t.c_hover() } else { mixc(t.bg, t.fg, 0.04) };
                ui.painter().rect_filled(r, r.height() / 2.0, fill);
                ui.painter().galley(r.center() - g.size() / 2.0, g, t.c_fg());
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.ext.view.only = only; }
            }
        });
    }

    pub(super) fn ext_list_row(&self, ui: &mut Ui, i: &ExtInfo, name: &str, about: &str, picked: bool, act: &mut Option<Act>) {
        let t = self.theme;
        let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
        if picked { ui.painter().rect_filled(rect, 9.0, mixc(t.bg, t.accent, 0.12)); }
        else if row.hovered() { ui.painter().rect_filled(rect, 9.0, t.c_hover()); }
        let off = i.state == State::Off;
        let mid = rect.center().y;
        self.ext_tile(ui, i, Rect::from_center_size(Pos2::new(rect.left() + 27.0, mid), Vec2::splat(34.0)), if off { t.c_dim() } else { t.c_accent() });

        let mut right = rect.right() - 12.0;
        match &i.state {
            State::Failed(_) | State::Blocked(_) => { paint_icon(ui, Pos2::new(right - 8.0, mid), "alert", if matches!(i.state, State::Failed(_)) { t.c_err() } else { t.c_warn() }, 16.0); right -= 26.0; }
            // as que fazem parte do editor ficam sempre ligadas
            _ if always_on(&i.manifest.id) => {}
            _ => {
                let r = Rect::from_center_size(Pos2::new(right - switch::SIZE.x / 2.0, mid), switch::SIZE);
                if switch::show(ui, r, Id::new(("ext-switch", key_of(i))), !off, t) { *act = Some(Act::Turn(i.manifest.id.clone(), off)); }
                right -= switch::SIZE.x + 12.0;
            }
        }
        let left = rect.left() + 54.0;
        line(ui, Pos2::new(left, if about.is_empty() { mid } else { mid - 9.0 }), name, 14.0, if off { t.c_dim() } else { t.c_fg() }, right - left);
        line(ui, Pos2::new(left, mid + 10.0), about, 12.0, t.c_dim(), right - left);
        if act.is_none() && row.on_hover_cursor(CursorIcon::PointingHand).clicked() { *act = Some(Act::Pick(Some(key_of(i)))); }
    }
}
