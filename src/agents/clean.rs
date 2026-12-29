//! Texto dos registros é conteúdo de terceiros (páginas, saídas de comandos): sai sem códigos de terminal,
//! caracteres de controle ou que invertem a ordem da escrita, e com tamanho limitado.

/// Controle de direção e invisíveis usados para disfarçar texto.
fn hidden(c: char) -> bool {
    (c.is_control() && c != '\n') || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{061c}' | '\u{feff}')
}

/// Até `max` caracteres limpos; o que passar vira "…".
pub fn text(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' { skip_escape(&mut it); continue; }
        let c = if c == '\t' { ' ' } else { c };
        if hidden(c) { continue; }
        if n == max { out.push('…'); break; }
        out.push(c);
        n += 1;
    }
    out
}

fn skip_escape(it: &mut std::iter::Peekable<std::str::Chars>) {
    match it.next() {
        Some('[') => { for c in it.by_ref() { if ('@'..='~').contains(&c) { break; } } }
        Some(']') => { while let Some(c) = it.next() { if c == '\x07' { break; } if c == '\x1b' { it.next(); break; } } }
        _ => {}
    }
}

/// Primeira linha com conteúdo.
pub fn one_line(s: &str, max: usize) -> String {
    text(s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""), max)
}
