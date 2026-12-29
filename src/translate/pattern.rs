//! Frases com uma lacuna ("Falha ao {X}"): o que a gramática palavra a palavra não resolve.

use super::glossary::LANGS;

pub struct Hit<'a, 'p> {
    /// O que caiu na lacuna.
    pub slot: &'a str,
    /// Molde no idioma de destino.
    pub output: &'p str,
}

/// Pontuação e caixa uniformes, caractere por caractere (os índices continuam valendo).
fn fold(c: char) -> char {
    match c { '？' => '?', '！' => '!', '。' => '.', '，' => ',', '：' => ':', '’' => '\'', c => c.to_lowercase().next().unwrap_or(c) }
}

fn matches_at(text: &[char], at: usize, lit: &str) -> bool {
    lit.chars().enumerate().all(|(i, c)| text.get(at + i).is_some_and(|t| fold(*t) == fold(c)))
}

/// Primeiro molde de `source` que casa com o texto, preferindo o de parte fixa mais longa.
pub fn find<'a, 'p>(patterns: &'p [[String; 4]], source: &str, target: &str, text: &'a str) -> Option<Hit<'a, 'p>> {
    let col = |l: &str| LANGS.iter().position(|x| *x == l);
    let (from, to) = (col(source)?, col(target)?);
    let chars: Vec<char> = text.chars().collect();
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |x| x.0);
    let mut best: Option<(usize, Hit<'a, 'p>)> = None;
    for cols in patterns {
        let (sources, out) = (&cols[from], &cols[to]);
        let output = out.split(';').next().unwrap_or("");
        for p in sources.split(';') {
            let Some(open) = p.find("{X") else { continue };
            let Some(close) = p[open..].find('}') else { continue };
            let (head, tail) = (&p[..open], &p[open + close + 1..]);
            let (h, t) = (head.chars().count(), tail.chars().count());
            if output.is_empty() || h + t == 0 || chars.len() <= h + t || best.as_ref().is_some_and(|b| b.0 >= h + t) { continue; }
            if !matches_at(&chars, 0, head) || !matches_at(&chars, chars.len() - t, tail) { continue; }
            let slot = text[byte(h)..byte(chars.len() - t)].trim();
            if !slot.is_empty() { best = Some((h + t, Hit { slot, output })); }
        }
    }
    best.map(|b| b.1)
}
