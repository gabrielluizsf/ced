//! O campo na tela: rolagem, ponteiro, teclado e desenho das linhas visíveis.
use super::{input, layout::{self, Layout}, moves, paint, At, Sel};
use crate::doc::{self, Doc};
use crate::highlight::{build_job, Highlighter, Underline};
use crate::theme::{with_alpha, Theme};
use std::hash::{Hash, Hasher};
use eframe::egui::{self, emath::GuiRounding, output::IMEOutput, response::Flags, text_selection::visuals::paint_text_cursor, Align, Align2, Event, EventFilter, FontId, Id, Margin, Pos2, Rect, Sense, Stroke, Ui, Vec2};

const TOP: f32 = 4.0;
const BOTTOM: f32 = 40.0;
const RIGHT: f32 = 12.0;
const MIN_WRAP: f32 = 24.0;

pub struct Look<'a> { pub theme: &'static Theme, pub hl: &'a Highlighter, pub font: FontId, /// Leva a tela até o cursor.
    pub center: bool }

/// O que aconteceu neste quadro.
#[derive(Default)]
pub struct Shown {
    pub changed: bool,
    pub clicked: bool,
    /// Posição do cursor, quando o campo está em uso.
    pub cursor: Option<At>,
    /// Logo abaixo do cursor, na tela.
    pub below: Option<Pos2>,
    /// Posição sob o ponteiro.
    pub hover: Option<(At, Pos2)>,
    pub ctrl_click: Option<At>,
}

pub fn diag_color(sev: i64, t: &Theme) -> egui::Color32 { if sev == 1 { t.c_err() } else { t.c_warn() } }

pub fn show(ui: &mut Ui, d: &mut Doc, id: Id, look: &Look) -> Shown {
    let (t, font) = (look.theme, &look.font);
    let ppp = ui.ctx().pixels_per_point();
    let (char_w, row_h) = ui.fonts(|f| (f.glyph_width(font, '0'), (f.row_height(font) * ppp).round() / ppp));
    let line_h = ui.fonts(|f| f.row_height(font));
    let gutter = d.text.line_count().to_string().len().max(3) as f32 * char_w + 22.0;
    let left = (gutter + 8.0).floor();
    let avail = ui.available_size();
    let mut out = Shown::default();

    egui::ScrollArea::both().id_salt(("ed-scroll", id)).auto_shrink(false).show_viewport(ui, |ui, viewport| {
        let ctx = ui.ctx().clone();
        // a rolagem suave para em frações como -24,999998
        let origin = (ui.cursor().min).round_ui();
        let wrap = (ui.available_width() - left - RIGHT).max(MIN_WRAP);
        let size = |rows: usize| Vec2::new(left + wrap + RIGHT, TOP + rows as f32 * row_h + BOTTOM).max(avail - Vec2::splat(4.0));
        // em f64: com milhões de linhas, f32 já não separa um ponto do outro
        let row_y = |row: usize| (origin.y as f64 + TOP as f64 + row as f64 * row_h as f64) as f32;
        let text_x = origin.x + left;
        let page = (viewport.height() / row_h).floor().max(2.0) as usize - 1;
        let unit = d.indent_unit();
        let Doc { text, field, colors, diags, path, .. } = d;
        // os eventos usam uma cópia: a tela muda enquanto eles são tratados
        let measure = ui.new_child(egui::UiBuilder::new());
        let env = input::Env { os: ctx.os(), now: ui.input(|i| i.time), unit, page, layout: Layout { ui: &measure, font, wrap } };
        env.layout.sync(&mut field.rows, text);

        // ponteiro
        let mut resp = ui.interact(Rect::from_min_size(origin, size(field.rows.total())), id, Sense::click_and_drag());
        // a barra de espaço não é um clique
        resp.flags -= Flags::FAKE_PRIMARY_CLICKED;
        let before = field.sel;
        if resp.hovered() { ctx.set_cursor_icon(egui::CursorIcon::Text); ctx.output_mut(|o| o.mutable_text_under_cursor = true); }
        if let Some(p) = ctx.pointer_interact_pos() {
            // bem na divisa vale a fileira de cima
            let row = (((p.y as f64 - row_y(0) as f64) / row_h as f64).ceil() - 1.0).max(0.0) as usize;
            let past = row >= field.rows.total();
            let (line, sub) = field.rows.find(row.min(field.rows.total() - 1));
            let g = env.layout.galley(text.line(line));
            let (col, hug) = layout::column(&g, sub, if past { f32::INFINITY } else { p.x - text_x });
            let at = (line, col);
            if resp.hover_pos().is_some() && !past && p.y >= row_y(0) {
                let x = g.pos_from_cursor(&layout::cursor(&g, col, hug)).min.x;
                if p.x - text_x <= x + char_w {
                    out.hover = Some((at, p));
                    // o cursor vai à borda mais próxima; a definição é a do caractere sob o ponteiro
                    if resp.clicked() && ui.input(|i| i.modifiers.ctrl) { out.ctrl_click = Some((line, col.saturating_sub(usize::from(p.x - text_x < x)))); }
                }
            }
            let mut acted = true;
            if resp.double_clicked() { field.place(moves::word_at(text, at)); }
            else if resp.triple_clicked() { field.place(Sel { tail: (line, 0), head: (line, text.len_of(line)) }); }
            else if resp.hovered() && ui.input(|i| i.pointer.any_pressed()) {
                field.place(if ui.input(|i| i.modifiers.shift) { Sel { tail: field.sel.tail, head: at } } else { Sel::one(at) });
                field.hug = hug;
            } else if ctx.is_being_dragged(id) { field.move_head(at); field.hug = hug; }
            else { acted = false; }
            if acted || resp.clicked() { ui.memory_mut(|m| m.request_focus(id)); field.acted = env.now; }
        }
        out.clicked = resp.clicked();

        // teclado
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
            let mut events = ui.input(|i| i.filtered_events(&filter));
            if field.ime_on {
                events.retain(|e| !input::clashes_with_ime(e));
                events.sort_by_key(|e| !matches!(e, Event::Ime(_)));
            }
            for e in &events {
                let did = input::event(field, text, &env, e);
                out.changed |= did.changed;
                if let Some(c) = did.copy { ctx.copy_text(c); }
            }
            env.layout.sync(&mut field.rows, text);
        }
        if field.ime_on && (resp.gained_focus() || resp.lost_focus()) {
            field.ime_on = false;
            field.composing = None;
            field.sel = Sel::one(field.sel.head);
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Ime(_))));
        }
        let moved = out.changed || field.sel != before;
        let total = field.rows.total();
        ui.allocate_space(size(total));

        // linhas à vista
        let row_at = |y: f32| ((y as f64 - TOP as f64) / row_h as f64).max(0.0) as usize;
        let last = field.rows.find(row_at(viewport.max.y + 1.0).min(total - 1)).0;
        let first = field.rows.find(row_at(viewport.min.y - 1.0).min(total - 1)).0;
        let visible = first..=last;
        let key = {
            let c = ctx.clone();
            // um resumo de verdade: somas simples deixavam dois contadores que sobem juntos se cancelarem
            let mut k = std::collections::hash_map::DefaultHasher::new();
            (colors.poll(look.hl, text, text.span(first).start..text.span(last).end, path, t, move || c.request_repaint()), text.rev(), t.key(), wrap.to_bits(), font.size.to_bits(), ppp.to_bits()).hash(&mut k);
            for g in diags.iter() { (g.l1, g.c1, g.l2, g.c2, g.sev as usize).hash(&mut k); }
            k.finish()
        };
        field.cache.keep(ui, key, &visible);
        let spans: Vec<_> = diags.iter().filter(|g| g.l1 <= last && g.l2 >= first).map(|g| (doc::diag_range(text, g), diag_color(g.sev, t))).collect();

        let edge = Rect::from_min_max(origin + viewport.min.to_vec2(), origin + viewport.max.to_vec2());
        let inner = Rect::from_min_max(Pos2::new(text_x, origin.y + TOP), Pos2::new(text_x + wrap, row_y(total).max(edge.bottom() - BOTTOM)));
        let painter = ui.painter_at(inner.expand(1.0));
        let head = field.sel.head;
        let caret = focused.then(|| {
            let g = env.layout.galley(text.line(head.0));
            g.pos_from_cursor(&layout::cursor(&g, head.1, field.hug)).translate(Vec2::new(text_x, row_y(field.rows.top(head.0))))
        });
        if let Some(c) = caret {
            out.cursor = Some(head);
            out.below = Some(Pos2::new(c.min.x, c.min.y + line_h + 2.0));
            ui.painter().rect_filled(Rect::from_min_size(Pos2::new(edge.left() + gutter, c.min.y), Vec2::new(viewport.width(), line_h)), 0.0, crate::theme::mixc(t.bg, t.accent, 0.07));
        }
        // encosta no ponto inteiro da tela uma vez só: cada linha por si podia ficar um ponto fora das vizinhas
        let (zero, scale) = (origin.y as f64 + TOP as f64, ppp as f64);
        let zero = (zero * scale).round() / scale;
        let left_px = text_x.round_to_pixels(ppp);
        let ready: Vec<_> = visible.clone().map(|l| {
            let g = field.cache.line(l, || {
                let (s, from) = (text.line(l), text.span(l).start);
                let marks: Vec<Underline> = spans.iter().filter(|((a, b), _)| a.0 <= l && b.0 >= l).map(|((a, b), color)| {
                    let byte = |at: &At, open: usize| if at.0 == l { super::buffer::col_to_byte(s, at.1) } else { open };
                    Underline { start: byte(a, 0), end: byte(b, s.len()), color: *color }
                }).filter(|m| m.start < m.end).collect();
                ui.fonts(|f| f.layout_job(build_job(s, &colors.runs(text, from, from + s.len(), t), &marks, font, wrap)))
            });
            (l, Pos2::new(left_px, (zero + field.rows.top(l) as f64 * row_h as f64) as f32), g)
        }).collect();
        // a seleção toda antes das letras: a de uma linha não cobre o sublinhado da linha de cima
        if focused { for (l, at, g) in &ready { paint::selection(&painter, g, *at, *l, &field.sel, ui.visuals().selection.bg_fill); } }
        for (_, at, g) in ready { painter.galley(at, g, t.c_fg()); }

        // números das linhas, fixos na horizontal
        let side = Rect::from_min_max(edge.min, Pos2::new(edge.left() + gutter, edge.bottom()));
        ui.painter().rect_filled(side, 0.0, t.c_bg());
        ui.painter().vline(side.right() - 0.5, side.y_range(), Stroke::new(1.0_f32, t.c_line()));
        for l in visible {
            let y = row_y(field.rows.top(l));
            if y + line_h < side.top() || y > side.bottom() { continue; }
            let y = y + line_h / 2.0;
            ui.painter().text(Pos2::new(side.right() - 10.0, y), Align2::RIGHT_CENTER, (l + 1).to_string(), font.clone(), if out.cursor.is_some_and(|c| c.0 == l) { t.c_fg() } else { with_alpha(t.c_dim(), 0.8) });
            if let Some(g) = diags.iter().filter(|g| g.l1 == l).map(|g| g.sev).min() { ui.painter().circle_filled(Pos2::new(side.left() + 7.0, y), 3.0, diag_color(g, t)); }
        }

        let Some(c) = caret else { return };
        if look.center { ui.scroll_to_rect(Rect::from_min_size(c.min, Vec2::new(40.0, line_h)).expand2(Vec2::new(0.0, row_h * 4.0)), Some(Align::Center)); }
        let c = c.expand(1.5);
        if moved && !look.center { ui.scroll_to_rect(c + Margin { left: left.min(127.0) as i8, right: RIGHT as i8, top: TOP as i8, bottom: BOTTOM as i8 }, None); }
        if moved { field.acted = env.now; }
        if ui.input(|i| i.focused) { paint_text_cursor(ui, &painter, c, env.now - field.acted); }
        let global = ctx.layer_transform_to_global(ui.layer_id()).unwrap_or_default();
        ctx.output_mut(|o| o.ime = Some(IMEOutput { rect: global * c, cursor_rect: global * c }));
    });
    out
}
