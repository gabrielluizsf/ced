//! O editor: liga o campo de edição ao autocompletar, aos balões e aos pedidos do LSP.
use crate::app::*;
use crate::doc;
use crate::edit::{view::{self, diag_color}, At, Sel};
use crate::md;
use crate::theme::with_alpha;
use crate::ui::take_key;
use eframe::egui::{self, FontId, Id, Key, Pos2, RichText, Sense};
use std::time::Duration;

/// Identidade do campo de texto de um documento.
pub fn text_id(d: &doc::Doc) -> Id { Id::new(("editor", d.salt)) }

impl App {
    /// Filtra as sugestões pelo prefixo digitado desde o início da palavra.
    pub fn comp_filtered(&self) -> Vec<usize> {
        let (Some(c), Some(d)) = (&self.comp, self.docs.get(self.active)) else { return vec![] };
        let prefix = if c.start.0 == d.cursor.0 && c.start.1 <= d.cursor.1 { d.text.slice(c.start, d.cursor).to_lowercase() } else { String::new() };
        c.items.iter().enumerate().filter(|(_, it)| it.label.to_lowercase().starts_with(&prefix) || (prefix.len() > 1 && it.label.to_lowercase().contains(&prefix)))
            .map(|(i, _)| i).take(60).collect()
    }

    pub(crate) fn accept_completion(&mut self, ctx: &egui::Context, idx: usize, item: usize) {
        let Some(c) = self.comp.take() else { return };
        let d = &mut self.docs[idx];
        let hi = d.field.sel.sorted().1;
        d.field.replace(&mut d.text, c.start.min(hi), hi, &c.items[item].insert, ctx.input(|i| i.time), false);
        d.touch();
    }

    /// Teclas que o autocompletar e os balões usam antes do campo.
    fn editor_keys(&mut self, ctx: &egui::Context, idx: usize, id: Id) {
        if !ctx.memory(|m| m.has_focus(id)) || self.modal.is_some() || self.search.open { return; }
        if self.comp.is_some() {
            let filt = self.comp_filtered();
            if filt.is_empty() { self.comp = None; }
            else {
                let n = filt.len();
                if take_key(ctx, Key::ArrowDown, false, false, false) { if let Some(c) = self.comp.as_mut() { c.sel = (c.sel + 1) % n; } return; }
                if take_key(ctx, Key::ArrowUp, false, false, false) { if let Some(c) = self.comp.as_mut() { c.sel = (c.sel + n - 1) % n; } return; }
                let sel = self.comp.as_ref().map(|c| c.sel.min(n - 1)).unwrap_or(0);
                if take_key(ctx, Key::Enter, false, false, false) || take_key(ctx, Key::Tab, false, false, false) { self.accept_completion(ctx, idx, filt[sel]); return; }
            }
            if take_key(ctx, Key::Escape, false, false, false) { self.comp = None; return; }
        }
        if self.popup.is_some() && take_key(ctx, Key::Escape, false, false, false) { self.popup = None; }
    }

    pub fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let idx = self.active;
        let id = text_id(&self.docs[idx]);
        if self.docs[idx].focus_editor { ui.memory_mut(|m| m.request_focus(id)); self.docs[idx].focus_editor = false; }
        self.docs[idx].recall(&ctx, id);
        let goto = self.docs[idx].goto.take();
        if let Some(at) = goto {
            let d = &mut self.docs[idx];
            d.field.put_cursor(&d.text, at);
            if let Some(s) = d.pick.take() { d.field.sel = Sel { tail: d.text.clamp(s.tail), head: d.text.clamp(s.head) }; }
            // um agente mostrou algo aqui: o teclado continua onde o usuário está
            if self.focus == Focus::Editor { ui.memory_mut(|m| m.request_focus(id)); }
        }
        self.editor_keys(&ctx, idx, id);

        let look = view::Look { theme: self.theme, hl: &self.hl, font: FontId::monospace(self.font_size), center: goto.is_some() };
        let out = view::show(ui, &mut self.docs[idx], id, &look);
        if out.changed {
            self.docs[idx].touch();
            self.popup = None;
            self.hover_track = None;
        }
        if let Some(at) = out.cursor { self.docs[idx].cursor = at; }
        self.last_cursor_pos = out.below;
        if let (Some(c), Some(p)) = (self.comp.as_mut(), out.below) { c.pos = p; }
        if out.clicked { self.focus = Focus::Editor; self.comp = None; }
        if let Some(at) = out.ctrl_click { self.definition_at(at); }
        self.hover_docs(&ctx, idx, out.hover);
    }

    /// Pede a documentação depois de ~450 ms parado sobre o mesmo caractere.
    fn hover_docs(&mut self, ctx: &egui::Context, idx: usize, hover: Option<(At, Pos2)>) {
        let path = self.docs[idx].path.clone();
        let outside_popup = |app: &App, p: Pos2| app.popup_rect.map(|r| !r.expand(8.0).contains(p)).unwrap_or(true);
        match hover {
            Some((ci, p)) if self.docs[idx].server.is_some() || !self.docs[idx].diags.is_empty() => {
                let same = self.hover_track.as_ref().is_some_and(|h| h.0 == path && h.1 == ci);
                if !same {
                    if self.popup.as_ref().is_some_and(|pp| pp.from_mouse) && outside_popup(self, p) { self.popup = None; }
                    self.hover_track = Some((path.clone(), ci, std::time::Instant::now(), false));
                } else if let Some(h) = self.hover_track.as_mut() {
                    if !h.3 && h.2.elapsed() >= Duration::from_millis(450) && self.popup.is_none() && !ctx.input(|i| i.pointer.any_down()) {
                        h.3 = true;
                        let on_word = doc::ident_range(self.docs[idx].text.line(ci.0), ci.1).is_some() || !self.diags_at(idx, ci).is_empty();
                        if on_word { self.docs_at(ci, Pos2::new(p.x, p.y + 18.0), true); }
                    }
                }
            }
            Some((_, p)) => { if self.popup.as_ref().is_some_and(|pp| pp.from_mouse) && outside_popup(self, p) { self.popup = None; } }
            None => {
                let ptr = ctx.input(|i| i.pointer.hover_pos());
                if self.popup.as_ref().is_some_and(|pp| pp.from_mouse) && ptr.is_some_and(|p| outside_popup(self, p)) { self.popup = None; }
                self.hover_track = None;
            }
        }
    }

    /// Popups flutuantes: autocompletar e documentação/diagnósticos.
    pub fn ui_popups(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        // autocompletar
        if let Some(c) = &self.comp {
            if self.active < self.docs.len() {
                let filt = self.comp_filtered();
                if filt.is_empty() { self.comp = None; }
                else {
                    let c = self.comp.as_ref().unwrap_or(c);
                    let sel = c.sel.min(filt.len() - 1);
                    let rows: Vec<(String, String)> = filt.iter().map(|i| (c.items[*i].label.clone(), c.items[*i].detail.clone())).collect();
                    let mut accept: Option<usize> = None;
                    egui::Area::new(Id::new("completion")).order(egui::Order::Foreground).fixed_pos(c.pos).show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_max_width(460.0);
                            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                for (n, (label, detail)) in rows.iter().enumerate() {
                                    let r = ui.horizontal(|ui| {
                                        ui.label(RichText::new(label).monospace().color(if n == sel { t.c_accent() } else { t.c_fg() }).strong());
                                        if !detail.is_empty() { ui.label(RichText::new(detail).size(11.5).color(t.c_dim())); }
                                    }).response.interact(Sense::click());
                                    if n == sel { ui.painter().rect_filled(r.rect.expand(2.0), 3.0, with_alpha(t.c_accent(), 0.16)); if ctx.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp)) { r.scroll_to_me(None); } }
                                    if r.clicked() { accept = Some(n); }
                                }
                            });
                        });
                    });
                    if let Some(n) = accept {
                        let idx = self.active;
                        self.accept_completion(ctx, idx, filt[n]);
                        self.docs[idx].focus_editor = true;
                    }
                }
            }
        }
        // documentação / diagnósticos
        let mut close = false;
        self.popup_rect = None;
        if let Some(p) = &self.popup {
            let pos = p.pos;
            let r = egui::Area::new(Id::new("hover-doc")).order(egui::Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(560.0);
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for (sev, msg) in &p.diags {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(if *sev == 1 { crate::i18n::tr("error") } else { crate::i18n::tr("warning") }).strong().color(diag_color(*sev, t)));
                                ui.label(msg);
                            });
                        }
                        if !p.diags.is_empty() && (!p.md.is_empty() || p.text.is_some()) { ui.separator(); }
                        if !p.md.is_empty() { md::show(ui, &p.md, &md::View { theme: t, scroll_to: None, size: 13.0 }); }
                        if let Some((title, body)) = &p.text {
                            ui.label(RichText::new(title).size(11.0).color(t.c_dim()));
                            ui.add(egui::Label::new(RichText::new(body).monospace().size(12.0)).wrap_mode(egui::TextWrapMode::Extend));
                        }
                    });
                });
            });
            self.popup_rect = Some(r.response.rect);
            if !p.from_mouse && ctx.input(|i| i.pointer.any_click()) && !r.response.contains_pointer() { close = true; }
        }
        if close { self.popup = None; }
    }
}
