//! Idioma de origem de uma extensão, olhando todos os textos dela juntos: escrita e palavras do glossário.

use super::glossary::Glossary;
use super::lex::cjk;

/// Textos examinados no máximo.
const SAMPLE: usize = 500;

pub fn detect(g: &Glossary, texts: &[String]) -> Option<&'static str> {
    let sample = || texts.iter().take(SAMPLE).flat_map(|t| t.chars().take(200));
    let letters = sample().filter(|c| c.is_alphabetic()).count();
    if letters == 0 { return None; }
    // um ideograma vale por uma palavra: poucos já definem o idioma no meio de nomes em inglês
    if sample().filter(|c| cjk(*c)).count() * 5 > letters { return Some("zh"); }
    let mut score = [("en", 0usize), ("pt", 0), ("es", 0)];
    for t in texts.iter().take(SAMPLE) {
        let short: String = t.chars().take(200).collect();
        for w in short.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
            for (lang, n) in &mut score { if g.senses(lang, w).is_some() { *n += 2; } }
        }
        for c in short.chars() {
            match c { 'ñ' | '¿' | '¡' => score[2].1 += 3, 'ã' | 'õ' | 'ç' | 'ê' => score[1].1 += 3, _ => {} }
        }
    }
    let best = score.iter().max_by_key(|s| s.1)?;
    (best.1 > 0).then_some(best.0)
}
