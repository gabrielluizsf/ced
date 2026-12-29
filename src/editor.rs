//! Widget do editor: gutter, realce, diagnósticos, auto-indent, Tab, autocompletar e hover do LSP.
use crate::app::*;
use crate::doc::{self, fnv};
use crate::highlight::{build_job, Underline, SYNC_MAX_BYTES};
use crate::md;
use crate::theme::{with_alpha, Theme};
use crate::ui::take_key;
use eframe::egui::{self, text::CCursor, text::CCursorRange, Align, Align2, FontId, Id, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::sync::Arc;
use std::time::Duration;

/// Edita a seleção atual do TextEdit `id`: `f(texto, início, fim)` devolve a nova seleção.
fn edit_selection(ctx: &egui::Context, id: Id, text: &mut String, f: impl FnOnce(&mut String, usize, usize) -> (usize, usize)) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let (a, b) = st.cursor.char_range().map(|r| (r.primary.index, r.secondary.index)).unwrap_or((0, 0));
    let n = text.chars().count();
    let (lo, hi) = (a.min(b).min(n), a.max(b).min(n));
    let (na, nb) = f(text, lo, hi);
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(na), CCursor::new(nb))));
    st.store(ctx, id);
}

/// Identidade do campo de texto de um documento.
pub fn text_id(d: &doc::Doc) -> Id { Id::new(("editor", d.salt)) }

pub fn set_cursor(ctx: &egui::Context, id: Id, idx: usize) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(idx))));
    st.store(ctx, id);
}

fn diag_color(sev: i64, t: &Theme) -> egui::Color32 { if sev == 1 { t.c_err() } else { t.c_warn() } }

impl App {
    /// Filtra as sugestões pelo prefixo digitado desde o início da palavra.
    pub fn comp_filtered(&self, text: &str, cursor: usize) -> Vec<usize> {
        let Some(c) = &self.comp else { return vec![] };
        let prefix: String = text.chars().skip(c.start).take(cursor.saturating_sub(c.start)).collect::<String>().to_lowercase();
        c.items.iter().enumerate().filter(|(_, it)| it.label.to_lowercase().starts_with(&prefix) || (prefix.len() > 1 && it.label.to_lowercase().contains(&prefix)))
            .map(|(i, _)| i).take(60).collect()
    }

    fn accept_completion(&mut self, ctx: &egui::Context, idx: usize, id: Id, item: usize) {
        let Some(c) = self.comp.take() else { return };
        let ins = c.items[item].insert.clone();
        let start = c.start;
        let d = &mut self.docs[idx];
        edit_selection(ctx, id, &mut d.text, |t, _lo, hi| {
            doc::replace_chars(t, start.min(hi), hi, &ins);
            let p = start.min(hi) + ins.chars().count();
            (p, p)
        });
        d.touch();
    }

    /// Teclas que o editor trata antes do TextEdit (Enter com auto-indent, Tab, navegação do autocompletar).
    fn editor_keys(&mut self, ctx: &egui::Context, idx: usize, id: Id) {
        if !ctx.memory(|m| m.has_focus(id)) || self.modal.is_some() || self.search.open { return; }
        let cursor = self.cursor_idx();
        if self.comp.is_some() {
            let filt = self.comp_filtered(&self.docs[idx].text, cursor);
            if filt.is_empty() { self.comp = None; }
            else {
                let n = filt.len();
                if take_key(ctx, Key::ArrowDown, false, false, false) { if let Some(c) = self.comp.as_mut() { c.sel = (c.sel + 1) % n; } return; }
                if take_key(ctx, Key::ArrowUp, false, false, false) { if let Some(c) = self.comp.as_mut() { c.sel = (c.sel + n - 1) % n; } return; }
                let sel = self.comp.as_ref().map(|c| c.sel.min(n - 1)).unwrap_or(0);
                if take_key(ctx, Key::Enter, false, false, false) || take_key(ctx, Key::Tab, false, false, false) { self.accept_completion(ctx, idx, id, filt[sel]); return; }
            }
            if take_key(ctx, Key::Escape, false, false, false) { self.comp = None; return; }
        }
        if self.popup.is_some() && take_key(ctx, Key::Escape, false, false, false) { self.popup = None; }
        let unit = self.docs[idx].indent_unit();
        if take_key(ctx, Key::Enter, false, false, false) {
            let d = &mut self.docs[idx];
            edit_selection(ctx, id, &mut d.text, |t, lo, hi| {
                let ins = doc::newline_with_indent(t, lo);
                doc::replace_chars(t, lo, hi, &ins);
                let p = lo + ins.chars().count();
                (p, p)
            });
            d.touch();
        }
        let shift_tab = take_key(ctx, Key::Tab, false, true, false);
        let tab = !shift_tab && take_key(ctx, Key::Tab, false, false, false);
        if tab || shift_tab {
            let d = &mut self.docs[idx];
            edit_selection(ctx, id, &mut d.text, |t, lo, hi| {
                let multi = doc::line_col(t, lo).0 != doc::line_col(t, hi).0;
                if shift_tab || multi { doc::indent_lines(t, lo, hi, unit, shift_tab) }
                else { doc::replace_chars(t, lo, hi, unit); let p = lo + unit.chars().count(); (p, p) }
            });
            d.touch();
        }
    }

    pub fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let idx = self.active;
        let t = self.theme;
        let font = FontId::monospace(self.font_size);
        let (char_w, row_h) = ui.fonts(|f| (f.glyph_width(&font, '0'), f.row_height(&font)));
        let id = text_id(&self.docs[idx]);

        if self.docs[idx].focus_editor { ui.memory_mut(|m| m.request_focus(id)); self.docs[idx].focus_editor = false; }
        let mut scroll_to_cursor = false;
        if let Some((l, c)) = self.docs[idx].goto.take() {
            let ci = doc::char_idx(&self.docs[idx].text, l, c);
            set_cursor(&ctx, id, ci);
            ui.memory_mut(|m| m.request_focus(id));
            scroll_to_cursor = true;
        }
        self.editor_keys(&ctx, idx, id);

        let n_lines = doc::line_count(&self.docs[idx].text);
        let digits = n_lines.to_string().len().max(3);
        let gutter_w = digits as f32 * char_w + 22.0;
        let theme_key = t.key();
        let font_key = font.size.to_bits() as u64;
        let ppp = ctx.pixels_per_point().to_bits() as u64;

        let mut out_cursor: Option<usize> = None;
        let mut hover: Option<(usize, Pos2)> = None;
        let mut ctrl_click: Option<usize> = None;
        let mut changed = false;
        let mut cursor_screen: Option<Pos2> = None;
        let mut clicked_editor = false;

        {
            let Self { docs, hl, .. } = self;
            let d = &mut docs[idx];
            let dkey = d.diags.iter().fold(0u64, |a, g| a.wrapping_mul(31).wrapping_add((g.l1 * 7919 + g.c1 * 31 + g.l2 * 13 + g.c2 + g.sev as usize) as u64));
            let doc::Doc { text, big, hl_cache, galley_cache, diags, path, .. } = d;
            let path_s = path.clone();
            let avail = ui.available_size();

            egui::ScrollArea::both().id_salt(("ed-scroll", id)).auto_shrink(false).show_viewport(ui, |ui, viewport| {
                let origin = ui.cursor().min;
                let line_bg = ui.painter().add(egui::Shape::Noop);
                let mut layouter = |ui: &egui::Ui, txt: &str, wrap: f32| -> Arc<egui::Galley> {
                    let hk = fnv(txt);
                    let is_big = txt.len() > SYNC_MAX_BYTES;
                    let rev = if is_big { let c = ui.ctx().clone(); big.poll(hl, txt, hk ^ theme_key, &path_s, t, move || c.request_repaint()) } else { 0 };
                    let key = hk ^ rev.rotate_left(43) ^ dkey.rotate_left(11) ^ theme_key.rotate_left(23) ^ (wrap.to_bits() as u64).rotate_left(37) ^ font_key.rotate_left(5) ^ ppp.rotate_left(51);
                    if let Some((k, g)) = galley_cache.as_ref() { if *k == key { return g.clone(); } }
                    if is_big { *hl_cache = None; }
                    else if hl_cache.as_ref().map(|c| c.0) != Some(hk ^ theme_key) { *hl_cache = Some((hk ^ theme_key, hl.colors(txt, &path_s, t))); }
                    let marks: Vec<Underline> = diags.iter().map(|g| {
                        let (a, b) = doc::diag_char_range(txt, g);
                        Underline { start: doc::char_to_byte(txt, a), end: doc::char_to_byte(txt, b), color: diag_color(g.sev, t) }
                    }).collect();
                    let big_colors = is_big.then(|| big.colors(txt, t));
                    let colors = big_colors.as_ref().or(hl_cache.as_ref().map(|c| &c.1)).unwrap();
                    let job = build_job(txt, colors, &marks, &font, wrap);
                    let g = ui.fonts(|f| f.layout_job(job));
                    *galley_cache = Some((key, g.clone()));
                    g
                };
                let te = egui::TextEdit::multiline(text)
                    .id(id).font(font.clone()).frame(false).lock_focus(true)
                    .desired_width(f32::INFINITY).min_size(Vec2::new(avail.x - 4.0, avail.y - 4.0))
                    .margin(egui::Margin { left: (gutter_w + 8.0) as i8, right: 12, top: 4, bottom: 40 })
                    .layouter(&mut layouter);
                let out = te.show(ui);
                changed = out.response.changed();
                if out.response.clicked() || out.response.has_focus() { clicked_editor = out.response.clicked(); }
                let cur = out.cursor_range.map(|r| r.primary);
                if let Some(c) = cur {
                    out_cursor = Some(c.ccursor.index);
                    let r = out.galley.pos_from_cursor(&c);
                    let top_left = out.galley_pos + r.min.to_vec2();
                    cursor_screen = Some(Pos2::new(top_left.x, top_left.y + row_h + 2.0));
                    ui.painter().set(line_bg, egui::Shape::rect_filled(
                        Rect::from_min_size(Pos2::new(origin.x + viewport.min.x + gutter_w, top_left.y), Vec2::new(viewport.width(), row_h)), 0.0, crate::theme::mixc(t.bg, t.accent, 0.07)));
                    if scroll_to_cursor { ui.scroll_to_rect(Rect::from_min_size(top_left, Vec2::new(40.0, row_h)).expand2(Vec2::new(0.0, row_h * 4.0)), Some(Align::Center)); }
                }
                // gutter fixo na horizontal
                let gx = origin.x + viewport.min.x;
                let grect = Rect::from_min_max(Pos2::new(gx, origin.y + viewport.min.y), Pos2::new(gx + gutter_w, origin.y + viewport.max.y));
                ui.painter().rect_filled(grect, 0.0, t.c_bg());
                ui.painter().vline(grect.right() - 0.5, grect.y_range(), Stroke::new(1.0_f32, t.c_line()));
                let cur_line = out_cursor.map(|i| doc::line_col(text, i).0);
                let mut ln = 0usize;
                let mut new_line = true;
                for pr in &out.galley.rows {
                    let y = out.galley_pos.y + pr.rect.min.y;
                    if new_line {
                        if y + row_h >= grect.top() && y <= grect.bottom() {
                            let active = cur_line == Some(ln);
                            ui.painter().text(Pos2::new(grect.right() - 10.0, y + row_h / 2.0), Align2::RIGHT_CENTER, (ln + 1).to_string(), font.clone(),
                                if active { t.c_fg() } else { with_alpha(t.c_dim(), 0.8) });
                            if let Some(g) = diags.iter().filter(|g| g.l1 == ln).map(|g| g.sev).min() {
                                ui.painter().circle_filled(Pos2::new(grect.left() + 7.0, y + row_h / 2.0), 3.0, diag_color(g, t));
                            }
                        }
                        ln += 1;
                    }
                    new_line = pr.ends_with_newline;
                }
                // ponteiro: hover e Ctrl+clique
                if let Some(p) = out.response.hover_pos() {
                    let c = out.galley.cursor_from_pos(p - out.galley_pos);
                    let rr = out.galley.pos_from_cursor(&c);
                    let pos_y = p.y - out.galley_pos.y;
                    if pos_y >= rr.min.y && pos_y <= rr.max.y + 1.0 && (p.x - out.galley_pos.x) <= rr.max.x + char_w {
                        hover = Some((c.ccursor.index, p));
                        if out.response.clicked() && ui.input(|i| i.modifiers.ctrl) {
                            // o cursor vai à borda mais próxima; a definição é a do caractere sob o ponteiro
                            let under = c.ccursor.index.saturating_sub(usize::from(p.x - out.galley_pos.x < rr.min.x));
                            ctrl_click = Some(under);
                        }
                    }
                }
            });
        }

        if changed {
            self.docs[idx].touch();
            self.popup = None;
            self.hover_track = None;
        }
        if let Some(ci) = out_cursor {
            let (l, c) = doc::line_col(&self.docs[idx].text, ci);
            self.docs[idx].cursor = (l, c);
        }
        self.last_cursor_pos = cursor_screen;
        if let (Some(c), Some(p)) = (self.comp.as_mut(), cursor_screen) { c.pos = p; }
        if clicked_editor { self.focus = Focus::Editor; self.comp = None; }
        if let Some(ci) = ctrl_click { self.definition_at(ci); }

        // hover: pede a documentação depois de ~450 ms parado sobre o mesmo caractere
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
                        let on_word = doc::ident_range(&self.docs[idx].text, ci).is_some() || !self.diags_at(idx, ci).is_empty();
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
            if let Some(d) = self.docs.get(self.active) {
                let cursor = self.cursor_idx();
                let filt = self.comp_filtered(&d.text, cursor);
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
                        let (idx, id) = (self.active, Id::new(("editor", self.docs[self.active].salt)));
                        self.accept_completion(ctx, idx, id, filt[n]);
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// Medição de `app::MEM_PER_BYTE` (não roda por padrão): cargo test -- --ignored --nocapture editor_memory
    #[test]
    #[ignore]
    fn editor_memory() {
        let rss = || std::fs::read_to_string("/proc/self/statm").unwrap().split(' ').nth(1).unwrap().parse::<usize>().unwrap() * 4096;
        let text = "    let valor = funcao(a, b); // nota\n".repeat(50_000);
        let ctx = egui::Context::default();
        let mut grown = 0;
        let _ = ctx.run(Default::default(), |ctx| {
            let before = rss();
            let colors: Vec<_> = (0..text.len()).step_by(5).map(|i| (i, (i + 5).min(text.len()), egui::Color32::from_gray((i % 7) as u8))).collect();
            let g = ctx.fonts(|f| f.layout_job(build_job(&text, &colors, &[], &FontId::monospace(13.0), f32::INFINITY)));
            grown = rss() - before;
            drop(g);
        });
        println!("{} text bytes: {} bytes of memory per byte", text.len(), grown / text.len());
    }
}
