//! Quebra um texto em palavras do glossário, trechos que ficam como estão e pontuação.
//! Programação dinâmica escolhe a melhor divisão (essencial no chinês, que não usa espaços).

use super::glossary::{Glossary, Sense};

#[derive(Debug, Clone)]
pub enum Tok {
    Word { senses: Vec<Sense>, src: String },
    /// Marcador, número, código, caminho ou nome próprio: passa intacto.
    Keep(String),
    Unknown(String),
    Punct(char),
}

pub fn cjk(c: char) -> bool { matches!(c, '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{2FA1F}') }

const PUNCT: &str = ".,:;!?()[]\"“”«»「」『』《》，。：；！？（）、…¿¡·|—–";

fn punct(c: char) -> bool { PUNCT.contains(c) }

/// Parece código, caminho, versão ou sigla.
fn technical(w: &str) -> bool {
    w.chars().any(|c| c.is_ascii_digit() || "/\\_=<>@#$%&*+~".contains(c)) || (w.len() > 1 && w.trim_matches('.').contains('.'))
        || (w.chars().count() > 1 && w.chars().all(|c| !c.is_lowercase())) || w.chars().skip(1).any(char::is_uppercase) || w.starts_with('-')
}

enum Chunk { Cjk(Vec<char>), Words(Vec<String>), Done(Tok) }

fn chunks(text: &str) -> Vec<Chunk> {
    let c: Vec<char> = text.chars().collect();
    let mut out: Vec<Chunk> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() { i += 1; continue; }
        if ch == '{' || ch == '`' {
            let close = if ch == '{' { '}' } else { '`' };
            if let Some(n) = c[i + 1..].iter().take(60).position(|x| *x == close) {
                out.push(Chunk::Done(Tok::Keep(c[i..=i + n + 1].iter().collect())));
                i += n + 2;
                continue;
            }
        }
        if cjk(ch) {
            let n = c[i..].iter().take_while(|x| cjk(**x)).count();
            out.push(Chunk::Cjk(c[i..i + n].to_vec()));
            i += n;
            continue;
        }
        if punct(ch) && !(ch == '.' && c.get(i + 1).is_some_and(|x| x.is_alphanumeric())) {
            out.push(Chunk::Done(Tok::Punct(ch)));
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < c.len() {
            let x = c[j];
            let inner = c.get(j + 1).is_some_and(|y| y.is_alphanumeric());
            if x.is_whitespace() || cjk(x) || x == '{' || x == '`' || (punct(x) && !(inner && (x == '.' || x == ':'))) { break; }
            j += 1;
        }
        let w: String = c[i..j].iter().collect();
        if !w.chars().any(char::is_alphabetic) { out.push(Chunk::Done(Tok::Keep(w))); }
        else if let Some(Chunk::Words(v)) = out.last_mut() { v.push(w); }
        else { out.push(Chunk::Words(vec![w])); }
        i = j;
    }
    out
}

/// Melhor divisão de `n` unidades: entradas longas valem mais; o que sobra custa caro.
fn best_split(n: usize, longest: usize, known: impl Fn(usize, usize) -> Option<i64>) -> Vec<(usize, usize, bool)> {
    let mut best = vec![(i64::MIN, 0usize, false); n + 1];
    best[0] = (0, 0, false);
    for end in 1..=n {
        for start in end.saturating_sub(longest.max(1))..end {
            let (score, is_known) = match known(start, end) {
                Some(len) => (len * len * 10 - 1, true),
                None if end - start == 1 => (-100, false),
                None => continue,
            };
            let total = best[start].0 + score;
            if total > best[end].0 { best[end] = (total, start, is_known); }
        }
    }
    let mut out = Vec::new();
    let mut end = n;
    while end > 0 { let (_, start, k) = best[end]; out.push((start, end, k)); end = start; }
    out.reverse();
    out
}

pub fn lex(g: &Glossary, lang: &str, text: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    for chunk in chunks(text) {
        match chunk {
            Chunk::Done(t) => out.push(t),
            Chunk::Cjk(c) => {
                let word = |a: usize, b: usize| c[a..b].iter().collect::<String>();
                for (a, b, known) in best_split(c.len(), g.longest("zh"), |a, b| g.senses("zh", &word(a, b)).map(|_| (b - a) as i64)) {
                    let src = word(a, b);
                    match g.senses("zh", &src).filter(|_| known) {
                        Some(s) if lang == "zh" => out.push(Tok::Word { senses: s.to_vec(), src }),
                        _ => out.push(Tok::Unknown(src)),
                    }
                }
            }
            Chunk::Words(w) => {
                if lang == "zh" { out.extend(w.into_iter().map(Tok::Keep)); continue; }
                let phrase = |a: usize, b: usize| w[a..b].join(" ");
                for (a, b, known) in best_split(w.len(), g.longest(lang), |a, b| g.senses(lang, &phrase(a, b)).map(|_| (b - a) as i64)) {
                    let src = phrase(a, b);
                    match g.senses(lang, &src).filter(|_| known) {
                        Some(s) => out.push(Tok::Word { senses: s.to_vec(), src }),
                        None if technical(&src) => out.push(Tok::Keep(src)),
                        None => out.push(Tok::Unknown(src)),
                    }
                }
            }
        }
    }
    out
}
