//! O campo de licenças em Ajustes: fechado é uma linha; aberto, busca e lista. O texto de cada uma abre num popup.
use super::{list, Lib};
use crate::app::App;
use crate::ext::render::paint_icon;
use crate::i18n::{tr, tr_args};
use crate::theme::{mixc, with_alpha, Theme};
use eframe::egui::{self, Align2, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

const ROW: f32 = 32.0;
/// Altura da lista. É também a mínima: dentro de outra rolagem ela encolheria até caber só duas linhas.
const LIST: f32 = 260.0;

pub struct LicensesState { pub open: bool, pub query: String, pub chosen: Option<usize> }

impl LicensesState { pub const fn new() -> LicensesState { LicensesState { open: false, query: String::new(), chosen: None } } }

/// Procura no nome e na licença.
pub fn found(libs: &[Lib], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    libs.iter().enumerate().filter(|(_, l)| l.name.to_lowercase().contains(&q) || l.license.to_lowercase().contains(&q)).map(|(i, _)| i).collect()
}

impl App {
    pub fn licenses_section(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let st = &mut self.licenses;
        ui.add_space(10.0);
        ui.label(RichText::new(tr("LICENSES")).size(11.0).color(t.c_dim()));
        ui.add_space(4.0);
        egui::Frame::new().fill(mixc(t.bg, t.fg, 0.035)).corner_radius(8.0).show(ui, |ui| {
            let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
            if r.hovered() { ui.painter().rect_filled(rect, 8.0, t.c_hover()); }
            let y = rect.center().y;
            paint_icon(ui, Pos2::new(rect.left() + 26.0, y), "file-text", t.c_accent(), 18.0);
            ui.painter().text(Pos2::new(rect.left() + 54.0, y), Align2::LEFT_CENTER, tr("Libraries used and their licenses"), FontId::proportional(13.5), t.c_fg());
            ui.painter().text(Pos2::new(rect.right() - 36.0, y), Align2::RIGHT_CENTER, "Ced: MIT", FontId::proportional(11.5), t.c_dim());
            paint_icon(ui, Pos2::new(rect.right() - 18.0, y), if st.open { "chevron-down" } else { "chevron-right" }, t.c_dim(), 12.0);
            if r.clicked() { st.open = !st.open; }
            if st.open { egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 2, bottom: 12 }).show(ui, |ui| body(ui, st, t)); }
        });
    }

    /// O popup com o texto. `true` = estava aberto: o Esc fechou só ele, e não a tela de Ajustes.
    pub fn license_popup(&mut self, ctx: &egui::Context, esc: bool) -> bool {
        let t = self.theme;
        let all = list();
        let Some(l) = self.licenses.chosen.and_then(|i| all.libs.get(i)) else { return false };
        let frame = egui::Frame::new().fill(t.c_panel()).stroke(Stroke::new(1.0_f32, with_alpha(t.c_accent(), 0.5))).corner_radius(12.0).inner_margin(18.0);
        let shown = egui::Modal::new(Id::new("license-popup")).frame(frame).show(ctx, |ui| {
            ui.set_width(600.0);
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new(&l.name).size(17.0).strong().color(t.c_fg()));
                ui.label(RichText::new(&l.version).size(12.0).color(t.c_dim()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = crate::svgicons::sized_button(ui, crate::svgicons::Icon::X, tr("Close"), t, false, 24.0, 12.0).clicked();
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(&l.license).size(12.5).color(t.c_accent2()));
                if l.url.starts_with("https://") && ui.link(RichText::new(&l.url).size(11.5)).clicked() { crate::platform::open_external(&l.url); }
            });
            ui.add_space(10.0);
            egui::Frame::new().fill(t.c_bg()).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(("license-text", &l.name, &l.version)).max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (n, x) in l.texts.iter().filter_map(|n| all.texts.get(*n)).enumerate() {
                        if n > 0 { ui.separator(); }
                        ui.add(egui::Label::new(RichText::new(x).monospace().size(12.0).color(t.c_fg())).selectable(true));
                    }
                });
            });
            close
        });
        if esc || shown.inner || shown.should_close() { self.licenses.chosen = None; }
        true
    }
}

fn body(ui: &mut Ui, st: &mut LicensesState, t: &Theme) {
    let all = list();
    let shown = found(&all.libs, &st.query);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.query).id(Id::new("licenses-search")).hint_text(RichText::new(tr("Search by name or license")).color(with_alpha(t.c_dim(), 0.8))).margin(egui::Margin::symmetric(10, 6)).desired_width(260.0));
        ui.label(RichText::new(tr_args("{n} of {total}", &[("n", &shown.len()), ("total", &all.libs.len())])).size(11.5).color(t.c_dim()));
    });
    ui.add_space(4.0);
    // altura fixa por linha: só as que aparecem são montadas
    egui::ScrollArea::vertical().id_salt("licenses-list").max_height(LIST).min_scrolled_height(LIST).auto_shrink([false, true]).show_rows(ui, ROW, shown.len(), |ui, rows| {
        for &i in &shown[rows] {
            let l = &all.libs[i];
            let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
            if r.hovered() { ui.painter().rect_filled(rect, 6.0, t.c_hover()); }
            let y = rect.center().y;
            let g = ui.painter().layout_no_wrap(tr("Open license").into(), FontId::proportional(11.5), t.c_accent());
            let b = Rect::from_min_max(Pos2::new(rect.right() - g.size().x - 24.0, y - 11.0), Pos2::new(rect.right() - 6.0, y + 11.0));
            let open = ui.interact(b, Id::new(("license-open", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().rect(b, 11.0, mixc(t.bg, t.accent, if open.hovered() { 0.25 } else { 0.08 }), Stroke::new(1.0_f32, mixc(t.bg, t.accent, 0.4)), StrokeKind::Inside);
            ui.painter().galley(b.center() - g.size() / 2.0, g, t.c_accent());
            let middle = rect.left() + (b.left() - rect.left()) * 0.55;
            let clip = |a: f32, b: f32| ui.painter().with_clip_rect(Rect::from_x_y_ranges(a..=b, rect.y_range()).intersect(ui.clip_rect()));
            let left = clip(rect.left(), middle - 8.0);
            let name = left.text(Pos2::new(rect.left() + 8.0, y), Align2::LEFT_CENTER, &l.name, FontId::proportional(13.0), t.c_fg());
            left.text(Pos2::new(name.right() + 8.0, y), Align2::LEFT_CENTER, &l.version, FontId::proportional(11.0), t.c_dim());
            clip(middle, b.left() - 8.0).text(Pos2::new(middle, y), Align2::LEFT_CENTER, &l.license, FontId::proportional(11.5), t.c_dim());
            if open.clicked() { st.chosen = Some(i); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_name_and_by_license() {
        let l = super::super::parse(r#"{"libs":[{"name":"abc","version":"1","license":"MIT","texts":[0]},{"name":"Fonte","license":"OFL-1.1","texts":[0,9]}],"texts":["t"]}"#);
        assert_eq!((found(&l.libs, ""), found(&l.libs, " fon "), found(&l.libs, "mit"), found(&l.libs, "nada")), (vec![0, 1], vec![1], vec![0], vec![]));
        assert_eq!((l.libs[0].texts.as_slice(), l.texts[0].as_str()), (&[0][..], "t"));
    }
}
