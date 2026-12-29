//! Aba de arquivo enorme: monta só as fileiras que cabem na tela.
use super::index::Index;
use super::page::{self, Job, Order, Part, Row};
use super::select::{self, Spot, MAX_COPY};
use super::{scrollbar, STEP};
use crate::encoding::Kind;
use crate::highlight::{build_job, Highlighter};
use crate::i18n::{tr, tr_args};
use crate::theme::{with_alpha, Theme};
use eframe::egui::{self, Align2, Event, FontId, Id, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::sync::mpsc::TryRecvError;

const FOOT: f32 = 26.0;
/// Páginas guardadas na memória.
const KEEP: usize = 6;
/// Até aqui vale oferecer a edição, que carrega o arquivo inteiro.
const EDIT_MAX: u64 = 64 << 20;
const HEAD: u64 = 64 << 10;

struct Page { rows: Vec<Row>, theme: u64, used: u64 }

pub struct BigView {
    path: String,
    kind: Kind,
    size: u64,
    index: Index,
    pages: HashMap<usize, Page>,
    jobs: HashMap<usize, Job>,
    /// Primeira fileira na tela, com fração.
    top: f64,
    left: f32,
    /// Largura da maior fileira já vista.
    widest: f32,
    /// Onde a seleção começou e onde está o cursor.
    sel: (Spot, Spot),
    frame: u64,
    error: Option<String>,
    goto: Option<(u64, usize)>,
}

#[derive(Default)]
pub struct Act { pub edit: bool, pub status: Option<String>, pub clicked: bool }

/// O que a tela precisa do resto do Ced.
pub struct Look<'a> { pub theme: &'static Theme, pub hl: &'a Highlighter, pub size: f32, pub keys: bool }

fn grouped(n: u64) -> String {
    let s = n.to_string();
    s.bytes().enumerate().flat_map(|(i, b)| ((i > 0 && (s.len() - i) % 3 == 0).then_some(',')).into_iter().chain([b as char])).collect()
}

fn size_text(b: u64) -> String { if b >= 1 << 30 { format!("{:.2} GB", b as f64 / (1u64 << 30) as f64) } else { format!("{:.1} MB", b as f64 / (1 << 20) as f64) } }

impl BigView {
    /// `Err`: não dá para ver em pedaços (UTF-16) ou o arquivo não abre.
    pub fn open(path: &str, ctx: &egui::Context) -> Result<BigView, String> {
        let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        let head = crate::fsops::read_range(path, 0, HEAD).map_err(|e| e.to_string())?;
        let kind = page::sniff(&head, size <= HEAD).ok_or("UTF-16")?;
        let c = ctx.clone();
        let index = Index::start(path, None, move || c.request_repaint());
        Ok(BigView { path: path.into(), kind, size, index, pages: HashMap::new(), jobs: HashMap::new(), top: 0.0, left: 0.0, widest: 0.0, sel: Default::default(), frame: 0, error: None, goto: None })
    }

    /// Mudou no disco. Um arquivo que só cresceu (um log) continua de onde o índice parou.
    pub fn reload(&mut self, ctx: &egui::Context) {
        let size = std::fs::metadata(&self.path).map_or(0, |m| m.len());
        let grew = size > self.size && self.index.table().done && self.same_tail();
        let c = ctx.clone();
        let next = Index::start(&self.path, grew.then_some(&self.index), move || c.request_repaint());
        self.jobs.clear();
        // a última página cresceu junto. Conta pelo índice antigo: o novo já está andando
        let last = self.index.table().points.len().saturating_sub(1);
        self.pages.retain(|n, _| grew && *n < last);
        self.index = next;
        self.size = size;
        self.error = None;
    }

    /// A última página guardada continua igual no disco?
    fn same_tail(&self) -> bool {
        let n = self.index.table().points.len().saturating_sub(1);
        let (Some((start, _)), Some(p)) = (self.index.page(n), self.pages.get(&n)) else { return false };
        page::read(&self.path, self.kind, start, None).is_ok_and(|now| now.len() >= p.rows.len() && p.rows.iter().zip(&now).take(p.rows.len().saturating_sub(1)).all(|(a, b)| a.text == b.text))
    }

    pub fn goto(&mut self, line: usize, col: usize) { self.goto = Some((line as u64, col)); }

    /// (linha, coluna) do cursor, base 0.
    pub fn cursor(&self) -> (usize, usize) {
        let s = self.sel.1;
        let (n, i) = ((s.row / STEP as u64) as usize, (s.row % STEP as u64) as usize);
        let Some(p) = self.pages.get(&n) else { return (0, 0) };
        // a coluna de um pedaço de linha longa soma os pedaços anteriores da página
        let mut col = s.col;
        for r in p.rows[..(i + 1).min(p.rows.len())].iter().rev() {
            if let Some(l) = r.line { return (l as usize, col); }
            col += r.text.chars().count();
        }
        (self.index.page(n).map_or(0, |p| p.0.line as usize), col)
    }

    fn row(&self, row: u64) -> Option<&Row> { self.pages.get(&((row / STEP as u64) as usize))?.rows.get((row % STEP as u64) as usize) }

    /// Fileira onde começa uma linha. `None` enquanto o índice não chega lá.
    fn row_of(&mut self, line: u64) -> Option<u64> {
        let n = { let t = self.index.table(); if line >= t.lines && !t.done { return None; } t.points.partition_point(|p| p.line < line || (p.line == line && !p.inside)).saturating_sub(1) };
        let (start, end) = self.index.page(n)?;
        let rows = page::read(&self.path, self.kind, start, end).ok()?;
        let i = rows.iter().position(|r| r.line == Some(line)).unwrap_or(rows.len().saturating_sub(1));
        Some(n as u64 * STEP as u64 + i as u64)
    }

    /// Recebe o que ficou pronto e pede as páginas que aparecem.
    fn pump(&mut self, ctx: &egui::Context, need: std::ops::RangeInclusive<usize>, look: &Look) {
        let theme = look.theme.key();
        self.jobs.retain(|n, _| need.contains(n));
        let mut ended = vec![];
        for (n, j) in &self.jobs {
            loop {
                match j.rx.try_recv() {
                    // as cores antigas ficam até chegarem as do tema novo
                    Ok(Part::Rows(rows)) => if !self.pages.get(n).is_some_and(|p| p.rows.len() == rows.len()) { self.pages.insert(*n, Page { rows, theme: 0, used: self.frame }); },
                    Ok(Part::Colors(at, c)) => if let Some(p) = self.pages.get_mut(n) { p.rows.iter_mut().skip(at).zip(c).for_each(|(r, c)| r.runs = c); },
                    Ok(Part::Failed(e)) => self.error = Some(e),
                    Err(TryRecvError::Empty) => break,
                    // acabou, com cores ou sem gramática para elas
                    Err(TryRecvError::Disconnected) => { ended.push((*n, j.theme)); break; }
                }
            }
        }
        for (n, theme) in ended { self.jobs.remove(&n); if let Some(p) = self.pages.get_mut(&n) { p.theme = theme; } }
        for n in need {
            if let Some(p) = self.pages.get_mut(&n) { p.used = self.frame; }
            if self.jobs.contains_key(&n) || self.error.is_some() || self.pages.get(&n).is_some_and(|p| p.theme == theme) { continue; }
            let Some((start, end)) = self.index.page(n) else { continue };
            let before = n.checked_sub(1).and_then(|b| self.index.page(b)).map(|p| p.0);
            let c = ctx.clone();
            self.jobs.insert(n, Job::start(look.hl, Order { path: self.path.clone(), kind: self.kind, start, end, before, theme: look.theme }, move || c.request_repaint()));
        }
        while self.pages.len() > KEEP {
            let Some(old) = self.pages.iter().min_by_key(|(_, p)| p.used).filter(|(_, p)| p.used < self.frame).map(|(n, _)| *n) else { break };
            self.pages.remove(&old);
        }
    }

    fn keys(&mut self, ui: &Ui, page: f64, total: u64, char_w: f32) -> Option<String> {
        let mut status = None;
        for e in ui.input(|i| i.events.clone()) {
            match e {
                Event::Copy if self.sel.0 != self.sel.1 => status = self.copy(ui.ctx()),
                Event::Key { key, pressed: true, modifiers: m, .. } => match key {
                    Key::ArrowUp => self.top -= 1.0,
                    Key::ArrowDown => self.top += 1.0,
                    Key::ArrowLeft => self.left -= char_w * 4.0,
                    Key::ArrowRight => self.left += char_w * 4.0,
                    Key::PageUp => self.top -= (page - 1.0).max(1.0),
                    Key::PageDown => self.top += (page - 1.0).max(1.0),
                    Key::Home => { self.left = 0.0; if m.command { self.top = 0.0; } }
                    Key::End if m.command => self.top = total as f64,
                    Key::A if m.command => self.sel = (Spot::default(), Spot { row: total.saturating_sub(1), col: usize::MAX }),
                    _ => {}
                },
                _ => {}
            }
        }
        status
    }

    fn copy(&self, ctx: &egui::Context) -> Option<String> {
        match select::text(&self.path, self.kind, &self.index, self.sel.0, self.sel.1, MAX_COPY) {
            Ok((s, cut)) => { ctx.copy_text(s); cut.then(|| tr_args("Copied only the first {mb} MB", &[("mb", &(MAX_COPY >> 20))])) }
            Err(e) => Some(tr_args("Error: {e}", &[("e", &e)])),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, look: &Look) -> Act {
        let (t, mut act) = (look.theme, Act::default());
        self.frame += 1;
        let full = ui.available_rect_before_wrap();
        let area = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - FOOT));
        let font = FontId::monospace(look.size);
        let (char_w, row_h) = ui.fonts(|f| (f.glyph_width(&font, '0'), f.row_height(&font)));
        if let Some((line, col)) = self.goto {
            if let Some(row) = self.row_of(line) {
                self.goto = None;
                self.sel = (Spot { row, col }, Spot { row, col });
                self.top = row as f64 - (area.height() / row_h / 2.0).floor() as f64;
            }
        }
        let (total, lines, read, done) = { let x = self.index.table(); if let Some(e) = &x.error { self.error = Some(e.clone()); } (x.rows, x.lines, x.read, x.done) };
        let page = (area.height() / row_h) as f64;
        let gutter = Rect::from_min_size(area.min, Vec2::new(lines.to_string().len().max(3) as f32 * char_w + 22.0, area.height()));
        let body = Rect::from_min_max(gutter.right_top(), Pos2::new(area.right() - scrollbar::WIDTH, area.bottom()));

        let resp = ui.interact(Rect::from_min_max(area.min, body.max), Id::new(("big", &self.path)), Sense::click_and_drag());
        act.clicked = resp.clicked() || resp.drag_started();
        if resp.contains_pointer() {
            let d = ui.input(|i| i.smooth_scroll_delta);
            self.top -= (d.y / row_h) as f64;
            self.left -= d.x;
        }
        if look.keys { act.status = self.keys(ui, page, total, char_w); }
        // uma linha de folga embaixo, para a última não encostar no rodapé
        let max = (total as f64 + 1.0 - page).max(0.0);
        self.top = scrollbar::show(ui, Id::new(("big-bar", &self.path)), Rect::from_min_max(body.right_top(), area.max), self.top.clamp(0.0, max), page, total as f64 + 1.0, t).clamp(0.0, max);
        let first = self.top.floor() as u64;
        let last = (first + page.ceil() as u64).min(total.saturating_sub(1));
        self.pump(ui.ctx(), (first / STEP as u64) as usize..=(last / STEP as u64) as usize, look);

        let painter = ui.painter_at(body);
        let (from, to) = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1));
        let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
        let mut under = None;
        for row in first..=last {
            let Some(r) = self.row(row) else { continue };
            let y = area.top() + (row as f64 - self.top) as f32 * row_h;
            let plain = [(0, r.text.len(), t.c_fg())];
            let g = ui.fonts(|f| f.layout_job(build_job(&r.text, if r.runs.is_empty() { &plain } else { &r.runs }, &[], &font, f32::INFINITY)));
            let at = Pos2::new(body.left() + 8.0 - self.left, y);
            let x_of = |col: usize| at.x + g.pos_from_ccursor(egui::text::CCursor::new(col)).min.x;
            if from != to && (from.row..=to.row).contains(&row) {
                let a = if row == from.row { x_of(from.col) } else { at.x };
                let b = if row == to.row { x_of(to.col) } else { at.x + g.size().x + char_w };
                painter.rect_filled(Rect::from_min_max(Pos2::new(a, y), Pos2::new(b, y + row_h)), 0.0, t.c_select());
            }
            if let Some(p) = pointer.filter(|p| p.y >= y && p.y < y + row_h) { under = Some(Spot { row, col: g.cursor_from_pos(Vec2::new(p.x - at.x, row_h / 2.0)).ccursor.index }); }
            if let Some(l) = r.line {
                ui.painter_at(gutter).text(Pos2::new(gutter.right() - 10.0, y + row_h / 2.0), Align2::RIGHT_CENTER, (l + 1).to_string(), font.clone(), if self.sel.1.row == row { t.c_fg() } else { with_alpha(t.c_dim(), 0.8) });
            }
            let wide = g.size().x;
            painter.galley(at, g, t.c_fg());
            self.widest = self.widest.max(wide);
        }
        ui.painter().vline(gutter.right() - 0.5, gutter.y_range(), Stroke::new(1.0_f32, t.c_line()));
        self.left = self.left.clamp(0.0, (self.widest + 40.0 - body.width()).max(0.0));
        self.mouse(ui, &resp, body, under, row_h);
        if let Some(e) = &self.error { painter.text(body.center(), Align2::CENTER_CENTER, tr_args("Error: {e}", &[("e", e)]), FontId::proportional(13.0), t.c_err()); }

        let progress = if done { String::new() } else { format!("   {}", tr_args("reading {pct}%", &[("pct", &(read * 100 / self.size.max(1)))])) };
        let foot = Rect::from_min_max(Pos2::new(full.left(), area.bottom()), full.max);
        ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(1.0_f32, t.c_line()));
        let info = format!("{}   {}   {}{progress}", tr("Read only"), size_text(self.size), tr_args("{n} lines", &[("n", &grouped(lines))]));
        ui.painter().text(Pos2::new(foot.left() + 12.0, foot.center().y), Align2::LEFT_CENTER, info, FontId::proportional(12.0), t.c_dim());
        if self.size <= EDIT_MAX {
            let b = Rect::from_center_size(Pos2::new(foot.right() - 40.0, foot.center().y), Vec2::new(56.0, 20.0));
            act.edit = ui.put(b, egui::Button::new(egui::RichText::new(tr("Edit")).size(12.0))).clicked();
        }
        ui.allocate_rect(full, Sense::hover());
        act
    }

    /// Clique, arrasto (que rola a tela ao passar da beirada) e clique duplo numa palavra.
    fn mouse(&mut self, ui: &Ui, resp: &egui::Response, body: Rect, under: Option<Spot>, row_h: f32) {
        if resp.contains_pointer() { ui.ctx().set_cursor_icon(egui::CursorIcon::Text); }
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let past = if p.y < body.top() { p.y - body.top() } else { (p.y - body.bottom()).max(0.0) };
                if past != 0.0 { self.top += (past / row_h) as f64 * 0.3; ui.ctx().request_repaint(); }
            }
        }
        let Some(s) = under else { return };
        if resp.double_clicked() {
            if let Some((a, b)) = self.row(s.row).and_then(|r| crate::doc::ident_range(&r.text, s.col)) { self.sel = (Spot { col: a, ..s }, Spot { col: b, ..s }); }
        } else if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            self.sel = (if ui.input(|i| i.modifiers.shift) { self.sel.0 } else { s }, s);
        } else if resp.dragged_by(egui::PointerButton::Primary) { self.sel.1 = s; }
    }

    #[cfg(test)]
    pub fn ready(&self) -> bool { self.index.table().done && self.jobs.is_empty() && !self.pages.is_empty() }
}
