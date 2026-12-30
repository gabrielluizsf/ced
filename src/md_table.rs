//! Tabelas do Markdown. As larguras são medidas antes de desenhar, e o fundo de cada linha entra depois de
//! saber a altura dela: a `Grid` do egui usa as medidas do quadro anterior e espreme texto que quebra.
use crate::md::{Action, Span, View};
use crate::theme::mixc;
use eframe::egui::{self, epaint::StrokeKind, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, UiBuilder, Vec2};
use std::hash::{DefaultHasher, Hash, Hasher};

const PAD: Vec2 = Vec2::new(10.0, 6.0);
/// Uma palavra maior que isto (um link, por exemplo) pode ser quebrada.
const MAX_WORD: f32 = 220.0;

/// Largura de cada coluna: o tamanho natural, se couber; senão o que sobra é dividido conforme o texto,
/// sem partir palavras.
pub fn widths(word: &[f32], full: &[f32], room: f32) -> Vec<f32> {
    let (min, max): (f32, f32) = (word.iter().sum(), full.iter().sum());
    if max <= room { return full.to_vec(); }
    let part = if max > min { ((room - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
    word.iter().zip(full).map(|(w, f)| w + (f - w) * part).collect()
}

/// A maior palavra e a maior linha de uma célula.
fn measure(fonts: &egui::text::Fonts, cell: &[Span], size: f32) -> (f32, f32) {
    let (mut word, mut line, mut best) = (0.0_f32, 0.0_f32, (0.0_f32, 0.0_f32));
    for s in cell {
        let font = if s.code { FontId::monospace(size) } else { FontId::proportional(size) };
        for c in s.text.chars() {
            if c == '\n' { (word, line) = (0.0, 0.0); continue; }
            let w = fonts.glyph_width(&font, c);
            line += w;
            word = if c.is_whitespace() { 0.0 } else { word + w };
            best = (best.0.max(word), best.1.max(line));
        }
    }
    // a folga é do espaço depois da palavra: sem ela, ele passa para a linha de baixo
    (best.0.min(MAX_WORD).ceil() + 6.0, best.1.ceil() + 6.0)
}

/// (maior palavra, maior linha) de cada coluna. Fica guardado: só é medido de novo se a tabela mudar.
fn columns(ui: &Ui, head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], size: f32) -> (Vec<f32>, Vec<f32>) {
    let mut h = DefaultHasher::new();
    (size.to_bits(), ui.ctx().pixels_per_point().to_bits()).hash(&mut h);
    for row in std::iter::once(head).chain(rows.iter().map(Vec::as_slice)) {
        row.len().hash(&mut h);
        for cell in row { cell.len().hash(&mut h); for s in cell { (&s.text, s.code).hash(&mut h); } }
    }
    let id = egui::Id::new(("md-table", h.finish()));
    if let Some(c) = ui.data(|d| d.get_temp(id)) { return c; }
    let mut out = (Vec::new(), Vec::new());
    ui.fonts(|f| for row in std::iter::once(head).chain(rows.iter().map(Vec::as_slice)) {
        for (i, cell) in row.iter().enumerate() {
            let (word, full) = measure(f, cell, size);
            if i == out.0.len() { out.0.push(word); out.1.push(full); }
            out.0[i] = f32::max(out.0[i], word);
            out.1[i] = f32::max(out.1[i], full);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, out.clone()));
    out
}

pub fn show(ui: &mut Ui, head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], v: &View, act: &mut Option<Action>) {
    let (word, full) = columns(ui, head, rows, v.size);
    if word.is_empty() { return; }
    let cols = widths(&word, &full, ui.available_width() - 2.0 * PAD.x * word.len() as f32);
    let total = cols.iter().sum::<f32>() + 2.0 * PAD.x * cols.len() as f32;
    // nem com uma palavra por linha cabe: rola para o lado
    if total > ui.available_width() + 1.0 {
        let salt = ui.next_auto_id();
        egui::ScrollArea::horizontal().id_salt(salt).show(ui, |ui| body(ui, head, rows, &cols, total, v, act));
    } else {
        body(ui, head, rows, &cols, total, v, act);
    }
}

fn body(ui: &mut Ui, head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], cols: &[f32], total: f32, v: &View, act: &mut Option<Action>) {
    let t = v.theme;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let top = ui.cursor().min;
        let bold: Vec<Vec<Span>> = head.iter().map(|c| c.iter().cloned().map(|mut s| { s.bold = true; s }).collect()).collect();
        for (n, cells) in std::iter::once(bold.as_slice()).chain(rows.iter().map(Vec::as_slice)).enumerate() {
            // o fundo fica embaixo do texto, mas só se sabe o tamanho dele no fim
            let back = ui.painter().add(Shape::Noop);
            let min = ui.cursor().min;
            let (mut x, mut bottom) = (min.x, min.y + v.size);
            for (i, w) in cols.iter().enumerate() {
                let Some(cell) = cells.get(i) else { break };
                let area = Rect::from_min_size(Pos2::new(x, min.y) + PAD, Vec2::new(*w, f32::INFINITY));
                let mut c = ui.new_child(UiBuilder::new().id_salt((n, i)).max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
                crate::md::spans_ui(&mut c, cell, v, v.size, if n == 0 { t.c_accent() } else { t.c_fg() }, act);
                bottom = bottom.max(c.min_rect().bottom());
                x += w + 2.0 * PAD.x;
            }
            let row = Rect::from_min_max(min, Pos2::new(min.x + total, bottom + PAD.y));
            ui.allocate_rect(row, Sense::hover());
            let fill = if n == 0 { Some(mixc(t.bg, t.accent, 0.12)) } else if n % 2 == 0 { Some(mixc(t.bg, t.fg, 0.05)) } else { None };
            if let Some(f) = fill { ui.painter().set(back, Shape::rect_filled(row, 0.0, f)); }
            if n > 0 { ui.painter().hline(row.x_range(), row.top(), Stroke::new(1.0_f32, t.c_line())); }
        }
        let all = Rect::from_min_max(top, Pos2::new(top.x + total, ui.cursor().min.y));
        ui.painter().rect_stroke(all, 4.0, Stroke::new(1.0_f32, t.c_line()), StrokeKind::Inside);
    });
}
