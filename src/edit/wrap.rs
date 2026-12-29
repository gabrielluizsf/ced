//! Quantas fileiras cada linha ocupa ao quebrar na largura da janela, sem desenhar nada.
//!
//! A regra é a mesma do egui, que desenha as linhas visíveis; um teste compara os dois.
use super::buffer::Buffer;
use eframe::egui::{text::Fonts, Color32, FontId};

/// Daqui para cima a letra pode não estar na fonte do editor.
const OTHER_FONTS: char = '\u{250}';

/// Medidas da fonte para uma largura.
pub struct Ruler<'a> { fonts: &'a Fonts, font: &'a FontId, wrap: f32, ppp: f32, ascii: [f32; 128], cell: f32 }

impl<'a> Ruler<'a> {
    pub fn new(fonts: &'a Fonts, font: &'a FontId, wrap: f32) -> Ruler<'a> {
        let ascii = std::array::from_fn(|i| fonts.glyph_width(font, i as u8 as char));
        let ppp = fonts.pixels_per_point();
        let cell = ascii[33..127].iter().fold(ascii[32], |a: f32, b| a.max(*b));
        // o egui aceita meio ponto além da largura pedida
        Ruler { fonts, font, wrap: wrap + 0.5, ppp, ascii, cell: (cell * ppp).ceil() / ppp }
    }

    pub fn rows(&self, line: &str) -> usize {
        // a maioria cabe com folga: nem mede. Uma tabulação vale 4 espaços
        if line.len() as f32 * self.cell * 4.0 <= self.wrap { return 1; }
        if line.len() as f32 * self.cell <= self.wrap && line.is_ascii() && !line.contains('\t') { return 1; }
        self.break_line(line)
    }

    fn break_line(&self, line: &str) -> usize {
        // letras de outras fontes têm ajustes que só o egui conhece
        if line.chars().any(|c| c >= OTHER_FONTS) { return self.fonts.layout(line.into(), self.font.clone(), Color32::WHITE, self.wrap - 0.5).rows.len(); }
        let (mut rows, mut row_x, mut x) = (1, 0.0f32, 0.0f32);
        // posição logo depois do último lugar bom para quebrar: espaço, hífen, pontuação, qualquer um
        let mut best: [Option<f32>; 4] = [None; 4];
        for c in line.chars() {
            let w = if c.is_ascii() { self.ascii[c as usize] } else { self.fonts.glyph_width(self.font, c) };
            if self.wrap < x + w - row_x {
                if let Some(at) = best.iter().flatten().next().copied() {
                    rows += 1;
                    row_x = at;
                    for b in &mut best { if b.is_some_and(|b| b <= at) { *b = None; } }
                }
            }
            x = ((x + w) * self.ppp).round() / self.ppp;
            if c.is_whitespace() && c != '\u{A0}' { best[0] = Some(x); }
            else if c == '-' { best[1] = Some(x); }
            else if c.is_ascii_punctuation() { best[2] = Some(x); }
            best[3] = Some(x);
        }
        rows
    }
}

#[derive(Default)]
pub struct Rows {
    rev: u64,
    look: (u32, u32, u32),
    lines: usize,
    /// Só as linhas quebradas: (linha, fileiras a mais até ela, contando com ela).
    extra: Vec<(usize, usize)>,
}

impl Rows {
    /// Põe em dia com o texto e a largura.
    pub fn update(&mut self, b: &Buffer, fonts: &Fonts, font: &FontId, wrap: f32) {
        let look = (wrap.to_bits(), font.size.to_bits(), fonts.pixels_per_point().to_bits());
        if self.rev == b.rev() && self.look == look { return; }
        let same = b.same_since(self.rev).filter(|_| self.look == look && self.lines > 0);
        let last_line = b.line_count() - 1;
        // linhas tocadas agora, e onde terminavam antes
        let (first, last) = same.map_or((0, last_line), |(pre, suf)| (b.line_of(pre), b.line_of(b.len() - suf)));
        let old_last = if same.is_some() { self.lines - 1 - (last_line - last) } else { usize::MAX };
        let (a, z) = (self.extra.partition_point(|e| e.0 < first), self.extra.partition_point(|e| e.0 <= old_last));
        let (base, before) = (a.checked_sub(1).map_or(0, |i| self.extra[i].1), z.checked_sub(1).map_or(0, |i| self.extra[i].1));
        let ruler = Ruler::new(fonts, font, wrap);
        let mut sum = base;
        let fresh: Vec<_> = (first..=last).filter_map(|l| { let n = ruler.rows(b.line(l)) - 1; sum += n; (n > 0).then_some((l, sum)) }).collect();
        for e in &mut self.extra[z..] { *e = (e.0 - old_last + last, e.1 - before + sum); }
        self.extra.splice(a..z, fresh);
        (self.rev, self.look, self.lines) = (b.rev(), look, b.line_count());
    }

    pub fn total(&self) -> usize { self.lines + self.extra.last().map_or(0, |e| e.1) }

    /// Primeira fileira de uma linha.
    pub fn top(&self, line: usize) -> usize {
        line + self.extra.partition_point(|e| e.0 < line).checked_sub(1).map_or(0, |i| self.extra[i].1)
    }

    /// (linha, fileira dentro dela) de uma fileira do documento.
    pub fn find(&self, row: usize) -> (usize, usize) {
        let i = self.extra.partition_point(|e| e.0 + e.1 < row);
        let sum = i.checked_sub(1).map_or(0, |i| self.extra[i].1);
        match self.extra.get(i) { Some(e) if row >= e.0 + sum => (e.0, row - e.0 - sum), _ => (row - sum, 0) }
    }
}
