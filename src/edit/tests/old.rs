//! As contas do campo antigo, que varrem o texto inteiro: a referência dos testes (índices em caracteres).
use crate::doc::leading_ws;

pub fn char_to_byte(text: &str, idx: usize) -> usize {
    text.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(text.len())
}

/// (linha, coluna) de um índice de caractere.
pub fn line_col(text: &str, idx: usize) -> (usize, usize) {
    let (mut line, mut col) = (0, 0);
    for (i, c) in text.chars().enumerate() {
        if i == idx { return (line, col); }
        if c == '\n' { line += 1; col = 0; } else { col += 1; }
    }
    (line, col)
}

/// Texto da linha (sem o \n; sem \r final).
pub fn line_text(text: &str, line: usize) -> &str {
    text.split('\n').nth(line).map(|l| l.strip_suffix('\r').unwrap_or(l)).unwrap_or("")
}

pub fn line_count(text: &str) -> usize { text.split('\n').count() }

/// Índice de caractere de (linha, coluna), com a coluna limitada ao fim da linha.
pub fn char_idx(text: &str, line: usize, col: usize) -> usize {
    let mut idx = 0;
    for (i, l) in text.split('\n').enumerate() {
        let n = l.chars().count();
        if i == line { return idx + col.min(n); }
        idx += n + 1;
    }
    text.chars().count()
}

/// Auto-indent: "\n" + a indentação da linha do cursor (limitada ao que está antes dele).
pub fn newline_with_indent(text: &str, idx: usize) -> String {
    let (line, col) = line_col(text, idx);
    let l = line_text(text, line);
    let ws = leading_ws(l);
    let keep = ws.chars().count().min(col);
    format!("\n{}", ws.chars().take(keep).collect::<String>())
}

pub fn replace_chars(text: &mut String, c0: usize, c1: usize, with: &str) {
    let (b0, b1) = (char_to_byte(text, c0), char_to_byte(text, c1.max(c0)));
    text.replace_range(b0..b1, with);
}

/// Indenta/desindenta as linhas tocadas por [c0, c1]. Devolve a nova seleção.
pub fn indent_lines(text: &mut String, c0: usize, c1: usize, unit: &str, dedent: bool) -> (usize, usize) {
    let (lo, hi) = (c0.min(c1), c0.max(c1));
    let (l0, _) = line_col(text, lo);
    let (mut l1, col1) = line_col(text, hi);
    if hi > lo && col1 == 0 && l1 > l0 { l1 -= 1; } // seleção que termina no início de uma linha não a inclui
    let mut out = String::with_capacity(text.len() + 16);
    let (mut new_lo, mut new_hi) = (lo as isize, hi as isize);
    let mut pos = 0isize; // índice (em chars) do início da linha na versão original
    for (i, l) in text.split('\n').enumerate() {
        let len = l.chars().count() as isize;
        if i >= l0 && i <= l1 {
            if dedent {
                let ws = leading_ws(l);
                let remove = if ws.starts_with('\t') { 1 } else { ws.chars().take(unit.chars().count()).take_while(|c| *c == ' ').count() };
                out.extend(l.chars().skip(remove));
                let r = remove as isize;
                for (p, orig) in [(&mut new_lo, lo as isize), (&mut new_hi, hi as isize)] {
                    if orig > pos { *p -= r.min(orig - pos); }
                }
            } else {
                out.push_str(unit);
                out.push_str(l);
                let u = unit.chars().count() as isize;
                if lo as isize >= pos { new_lo += u; }
                if hi as isize >= pos && (hi as isize > pos || hi == lo) { new_hi += u; }
            }
        } else { out.push_str(l); }
        out.push('\n');
        pos += len + 1;
    }
    out.pop();
    *text = out;
    (new_lo.max(0) as usize, new_hi.max(0) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_roundtrip_with_multibyte() {
        let t = "ação\nb😀c\n\nfim";
        assert_eq!(line_col(t, 0), (0, 0));
        assert_eq!(line_col(t, 4), (0, 4));
        assert_eq!(line_col(t, 5), (1, 0));
        assert_eq!(line_col(t, 7), (1, 2));
        for idx in 0..=t.chars().count() { let (l, c) = line_col(t, idx); assert_eq!(char_idx(t, l, c), idx, "idx {idx}"); }
        assert_eq!(char_idx(t, 0, 99), 4, "coluna limitada ao fim da linha");
        assert_eq!(char_idx(t, 99, 0), t.chars().count());
        assert_eq!(line_count(t), 4);
        assert_eq!(line_text(t, 1), "b😀c");
        assert_eq!(line_text("a\r\nb", 0), "a");
        assert_eq!(char_to_byte("ação", 3), 5);
    }

    #[test]
    fn auto_indent() {
        assert_eq!(newline_with_indent("    foo", 7), "\n    ");
        assert_eq!(newline_with_indent("    foo", 2), "\n  ", "cursor dentro da indentação");
        assert_eq!(newline_with_indent("\tx", 2), "\n\t");
        assert_eq!(newline_with_indent("foo", 3), "\n");
        assert_eq!(newline_with_indent("a\n  b", 5), "\n  ");
    }

    #[test]
    fn indent_and_dedent_lines() {
        let mut t = "a\nb\nc".to_string();
        let sel = indent_lines(&mut t, 0, 3, "    ", false);
        assert_eq!(t, "    a\n    b\nc");
        assert_eq!(sel, (4, 11));
        let sel = indent_lines(&mut t, sel.0, sel.1, "    ", true);
        assert_eq!(t, "a\nb\nc");
        assert_eq!(sel, (0, 3));
        let mut t = "a\nb".to_string();
        assert_eq!(indent_lines(&mut t, 0, 0, "    ", false), (4, 4));
        assert_eq!(t, "    a\nb");
        let mut t = "\tx\n  y\n z".to_string();
        indent_lines(&mut t, 0, 100, "    ", true);
        assert_eq!(t, "x\ny\nz");
        let mut t = "a\nb\nc".to_string();
        indent_lines(&mut t, 0, 2, "  ", false); // termina no início de "b": só a 1ª linha
        assert_eq!(t, "  a\nb\nc");
    }
}
