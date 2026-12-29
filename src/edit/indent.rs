//! Enter, Tab e Shift+Tab: que texto entra e onde fica a seleção.
use super::{buffer::Buffer, At, Sel};
use crate::doc::leading_ws;
use std::ops::Range;

/// Quebra de linha com a indentação da linha do cursor, limitada ao que está antes dele.
pub fn newline(b: &Buffer, at: At) -> String {
    // o arquivo com \r\n continua com \r\n
    let near = if at.0 + 1 < b.line_count() { at.0 } else { at.0.saturating_sub(1) };
    let eol = if b.raw_line(near).ends_with("\r\n") { "\r\n" } else { "\n" };
    std::iter::once(eol).chain(leading_ws(b.line(at.0)).split_inclusive(|_| true).take(at.1)).collect()
}

/// Indenta ou desindenta as linhas da seleção: (bytes a trocar, texto novo, seleção nova).
pub fn lines(b: &Buffer, sel: Sel, unit: &str, dedent: bool) -> (Range<usize>, String, Sel) {
    let (mut lo, mut hi) = sel.sorted();
    let single = lo == hi;
    // a seleção que termina no começo de uma linha não a inclui
    let last = if hi.1 == 0 && hi.0 > lo.0 { hi.0 - 1 } else { hi.0 };
    let width = unit.chars().count();
    let mut out = String::new();
    for l in lo.0..=last {
        let raw = b.raw_line(l);
        if dedent {
            let ws = leading_ws(raw);
            let cut = if ws.starts_with('\t') { 1 } else { ws.bytes().take(width).take_while(|c| *c == b' ').count() };
            out.push_str(&raw[cut..]);
            for p in [&mut lo, &mut hi] { if p.0 == l { p.1 -= cut.min(p.1); } }
        } else {
            out.push_str(unit);
            out.push_str(raw);
            if lo.0 == l { lo.1 += width; }
            if hi.0 == l && (hi.1 > 0 || single) { hi.1 += width; }
        }
    }
    (b.span(lo.0).start..b.span(last).end, out, Sel { tail: lo, head: hi })
}
