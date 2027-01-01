//! Barra de cima. O usuário arrasta os ícones para a ordem que quiser, inclusive de um lado para o outro do título.
use crate::app::{App, Modal};
use crate::i18n::{tr, tr_args};
use crate::svgicons::{self, Icon};
use crate::ui::take_key;
use crate::{keymap, titlebar};
use eframe::egui::{self, Align, CursorIcon, Key, PointerButton, Response, RichText, Sense, Stroke, Ui, Vec2};

/// O espaço livre com o título: o que vem antes fica à esquerda dele, o que vem depois, à direita.
pub const GAP: &str = "|";
const BEFORE: [&str; 4] = ["open_file", "open_folder", "test", "run"];
const AFTER: [&str; 3] = [GAP, "theme", "settings"];

#[derive(Default)]
pub struct Bar {
    /// O ícone que o mouse está levando e a ordem de antes, para o `Esc`.
    moving: Option<(String, Vec<String>)>,
    /// Onde ficou o meio de cada item visível no último quadro, da esquerda para a direita.
    places: Vec<(String, f32)>,
}

#[cfg(test)]
impl Bar { pub fn at(&self, id: &str) -> egui::Pos2 { egui::Pos2::new(self.places.iter().find(|p| p.0 == id).unwrap().1, 21.0) } }

/// A ordem salva, com o que ela ainda não conhece ao lado do vizinho de fábrica. Um item que sumiu
/// (extensão desligada) guarda o lugar.
pub fn arrange(saved: &[String], default: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in saved { if !out.contains(s) { out.push(s.clone()); } }
    let mut at = 0;
    for d in default {
        match out.iter().position(|x| x == d) { Some(i) => at = i + 1, None => { out.insert(at, d.clone()); at += 1; } }
    }
    out
}

/// Põe `id` logo depois do último item visível cujo meio ficou para trás do mouse.
pub fn place(order: &mut Vec<String>, id: &str, places: &[(String, f32)], x: f32) {
    order.retain(|o| o != id);
    let find = |id: &str| order.iter().position(|o| o == id);
    let others = || places.iter().filter(|(p, _)| p != id);
    let at = match others().take_while(|(_, mid)| *mid <= x).last() { Some((p, _)) => find(p).map(|i| i + 1), None => others().next().and_then(|(p, _)| find(p)) };
    order.insert(at.unwrap_or(order.len()), id.to_string());
}

impl App {
    fn bar_default(&self) -> Vec<String> {
        BEFORE.iter().map(|s| s.to_string()).chain(self.ext.host.panels().into_iter().map(|p| p.key)).chain(AFTER.iter().map(|s| s.to_string())).collect()
    }

    /// A ordem em uso, com os itens escondidos.
    pub(crate) fn bar_order(&self) -> Vec<String> { arrange(&self.s.bar, &self.bar_default()) }

    pub(crate) fn ui_top(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        self.bar_drag(ctx);
        let order = self.bar_order();
        let mut left: Vec<(String, f32)> = Vec::new();
        egui::TopBottomPanel::top("top").frame(egui::Frame::new().fill(t.c_panel()).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    crate::orb::paint(ui.painter(), r, self.orb_phase(), t, 1.0);
                    let brand = ui.add(egui::Label::new(RichText::new("CED").strong().size(15.0).color(t.c_accent())).selectable(false));
                    titlebar::drag_region(ui, r.union(brand.rect), "titlebar-brand");
                    ui.add_space(8.0);
                    let center_width = (ui.available_width() - 132.0).max(0.0);
                    ui.allocate_ui_with_layout(Vec2::new(center_width, 28.0), egui::Layout::left_to_right(Align::Center), |ui| {
                        titlebar::drag_region(ui, ui.available_rect_before_wrap(), "titlebar-free");
                        let visible = order.iter().filter(|id| id.as_str() != GAP && self.bar_shows(id)).count();
                        let group_width = visible as f32 * 28.0 + visible.saturating_sub(1) as f32 * ui.spacing().item_spacing.x;
                        ui.add_space(((center_width - group_width) / 2.0).max(0.0));
                        for id in order.iter().filter(|id| id.as_str() != GAP) { self.bar_item(ui, id, &mut left); }
                    });
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        titlebar::window_buttons(ui, t);
                        self.update_button(ui);
                    });
                });
            });
        self.bar.places = left;
        if self.bar.moving.is_some() { ctx.set_cursor_icon(CursorIcon::Grabbing); }
    }

    /// Leva o ícone com o mouse; soltar guarda a ordem e `Esc` desiste.
    fn bar_drag(&mut self, ctx: &egui::Context) {
        let Some((id, before)) = self.bar.moving.take() else { return };
        if take_key(ctx, Key::Escape, false, false, false) { self.s.bar = before; return; }
        let mut order = self.bar_order();
        if let Some(p) = ctx.pointer_latest_pos() { place(&mut order, &id, &self.bar.places, p.x); }
        self.s.bar = order;
        if ctx.input(|i| i.pointer.primary_down()) { self.bar.moving = Some((id, before)); return; }
        if self.s.bar == self.bar_default() { self.s.bar.clear(); }
        if self.s.bar != before { self.save_settings(); }
    }

    fn bar_item(&mut self, ui: &mut Ui, id: &str, places: &mut Vec<(String, f32)>) {
        // um item escondido não ocupa nem o espaço entre os ícones
        if !self.bar_shows(id) { return; }
        let r = ui.push_id(("bar", id), |ui| self.bar_button(ui, id)).inner;
        // quem só aceita clique deixaria o arrasto passar para a barra, que move a janela
        let Some(r) = r.map(|r| r.interact(Sense::drag())) else { return };
        places.push((id.to_string(), r.rect.center().x));
        if r.drag_started_by(PointerButton::Primary) { self.bar.moving = Some((id.to_string(), self.s.bar.clone())); }
        if self.bar.moving.as_ref().is_some_and(|m| m.0 == id) {
            ui.painter().rect_stroke(r.rect, 5.0, Stroke::new(1.5_f32, self.theme.c_accent()), egui::epaint::StrokeKind::Inside);
        }
    }

    fn bar_shows(&self, id: &str) -> bool {
        match id { "test" | "run" => self.root.is_some(), _ => BEFORE.contains(&id) || AFTER.contains(&id) || self.ext.host.panels().iter().any(|p| p.key == id) && (self.root.is_some() || !self.ext_needs_folder(id)) }
    }

    /// `None`: não aparece agora (sem projeto aberto, extensão desligada).
    fn bar_button(&mut self, ui: &mut Ui, id: &str) -> Option<Response> {
        let t = self.theme;
        let key = |s: &Self, id: &str| keymap::label(s.keys.accel(id));
        Some(match id {
            "open_file" => {
                let r = svgicons::drag_button(ui, Icon::FileOpen, &tr_args("Open file  ({key})", &[("key", &key(self, "open_file"))]), t);
                if r.clicked() { self.open_file_dialog(); }
                r
            }
            "open_folder" => {
                let r = svgicons::drag_button(ui, Icon::FolderOpen, &tr_args("Open folder  ({key})", &[("key", &key(self, "open_folder"))]), t);
                if r.clicked() { self.open_folder_dialog(); }
                r
            }
            "test" | "run" if self.root.is_none() => return None,
            "test" => {
                let r = svgicons::button(ui, Icon::Flask, tr("Test"), t, false);
                if r.clicked() { self.do_test(); }
                r
            }
            "run" => {
                let r = svgicons::primary(ui, Icon::Play, &tr_args("Run  ({key})", &[("key", &key(self, "run"))]), t);
                if r.clicked() { self.do_run(false); }
                r
            }
            "settings" => {
                let r = svgicons::button(ui, Icon::Sliders, tr("Settings and shortcuts"), t, false);
                if r.clicked() { self.modal = Some(Modal::Settings); }
                r
            }
            "theme" => {
                let r = svgicons::theme_button(ui, tr("Theme"), t);
                self.theme_popup(ui, &r);
                r
            }
            _ => {
                let r = self.ext_button(ui, id)?;
                if r.clicked() { self.ext_open(id); }
                r
            }
        })
    }

    fn theme_popup(&mut self, ui: &mut Ui, r: &Response) {
        let t = self.theme;
        let pid = egui::Id::new("theme-popup");
        if r.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)); }
        egui::popup::popup_below_widget(ui, pid, r, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_width(3.0 * 86.0 + 2.0 * 8.0);
            ui.label(RichText::new(tr("THEME")).size(11.0).color(t.c_dim()));
            ui.add_space(2.0);
            egui::ScrollArea::vertical().max_height(372.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                    for th in crate::theme_list::all() {
                        if crate::dialogs::theme_swatch(ui, th, th.id == self.theme.id).clicked() {
                            self.set_theme(th.id);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                });
            });
        });
    }

    pub fn agents_section(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.add_space(10.0);
        ui.label(RichText::new(tr("AI AGENTS")).size(11.0).color(t.c_dim()));
        if ui.checkbox(&mut self.s.ai_answers, tr("Agents may answer Ced's questions for me")).changed() { self.save_settings(); }
        ui.label(RichText::new(tr("With this on, an agent connected to Ced can confirm deleting, moving and closing without waiting for you.")).size(11.0).color(t.c_dim()));
    }

    /// Nos Ajustes: explica o arrastar e volta à ordem de fábrica.
    pub fn bar_section(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("TOP BAR")).size(11.0).color(t.c_dim()));
            if ui.add_enabled(!self.s.bar.is_empty(), egui::Button::new(tr("Restore order")).small()).clicked() { self.s.bar.clear(); self.save_settings(); }
        });
        ui.label(RichText::new(tr("Drag the icons at the top to put them in the order you like.")).size(12.0).color(t.c_dim()));
    }
}

#[cfg(test)]
#[path = "topbar_tests.rs"]
mod tests;
