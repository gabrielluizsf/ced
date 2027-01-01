//! Cores para os scripts de PowerShell do próprio Ced: a coleção de gramáticas não tem essa linguagem.
use crate::highlight::{push_run, Runs};
use crate::theme::{col, Theme};

const WORDS: [&str; 9] = ["function", "if", "else", "try", "catch", "finally", "throw", "foreach", "return"];

/// Faixas de bytes que cobrem o texto todo: textos, variáveis, comentários, palavras da linguagem e números.
pub fn colors(text: &str, t: &Theme) -> Runs {
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let run = |from: usize, ok: &dyn Fn(u8) -> bool| b[from..].iter().position(|c| !ok(*c)).map_or(b.len(), |n| from + n);
    let (mut out, mut i) = (Runs::new(), 0);
    while i < b.len() {
        let (end, c) = match b[i] {
            b'#' => (run(i, &|c| c != b'\n'), &t.com),
            q @ (b'\'' | b'"') => {
                let mut j = i + 1;
                // o acento grave protege a aspa seguinte, só entre aspas duplas
                while j < b.len() && b[j] != q { j += if q == b'"' && b[j] == b'`' { 2 } else { 1 }; }
                ((j + 1).min(b.len()), &t.str_)
            }
            b'$' => (run(i + 1, &|c| word(c) || c == b':'), &t.accent2),
            c if word(c) => {
                let j = run(i, &|c| word(c) || c == b'-');
                let w = &text[i..j];
                (j, if WORDS.contains(&w) { &t.kw } else if w.as_bytes()[0].is_ascii_digit() { &t.num } else if w.contains('-') { &t.fn_ } else { &t.fg })
            }
            _ => (i + 1, &t.fg),
        };
        // nunca no meio de uma letra acentuada
        let end = (end..=b.len()).find(|e| text.is_char_boundary(*e)).unwrap_or(b.len());
        push_run(&mut out, i, end, col(c));
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_has_a_color_and_the_parts_are_told_apart() {
        let t = crate::theme::theme_find("phosphor");
        let text = "# ação\nif ($a) { Write-Host \"✔ `\"x`\" $b\" 'é' 12 }\n\"aberto";
        let v = colors(text, t);
        assert_eq!((v[0].0, v.last().unwrap().1), (0, text.len()));
        assert!(v.windows(2).all(|w| w[0].1 == w[1].0));
        let of = |s: &str| { let a = text.find(s).unwrap(); v.iter().find(|r| r.0 <= a && a + s.len() <= r.1).unwrap_or_else(|| panic!("{s}")).2 };
        assert_eq!(of("# ação"), col(t.com));
        assert_eq!(of("if"), col(t.kw));
        assert_eq!(of("$a"), col(t.accent2));
        assert_eq!(of("\"✔ `\"x`\" $b\""), col(t.str_));
        assert_eq!(of("\"aberto"), col(t.str_));
        assert!(colors("", t).is_empty());
    }
}
