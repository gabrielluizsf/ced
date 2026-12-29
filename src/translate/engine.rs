//! O provedor por dicionário: moldes, depois gramática, com medida de cobertura.

use super::glossary::{Glossary, Words};
use super::lex::{self, cjk, Tok};
use super::phrase::{Clause, Out};
use super::{detect, pattern, Answer, Batch, Provider};
use std::sync::{Arc, Mutex};

/// Fração mínima das palavras que precisa estar no dicionário para o resultado aparecer na tela.
/// 1.0: nos casos de teste, uma única palavra desconhecida já produz mistura de idiomas.
pub const COVERAGE: f32 = 1.0;
/// Abaixo disto nem vale a dica.
const HINT: f32 = 0.4;
/// Textos maiores ficam como estão (limita o trabalho).
pub const MAX_LEN: usize = 300;
const MAX_DEPTH: u8 = 3;

struct Done { text: String, known: usize, total: usize }

impl Done {
    fn coverage(&self) -> f32 { if self.total == 0 { 0.0 } else { self.known as f32 / self.total as f32 } }
}

/// Guarda o índice das últimas palavras: montá-lo a cada lote seria desperdício.
#[derive(Default)]
pub struct Dictionary { last: Mutex<Option<(Arc<Words>, Arc<Glossary>)>> }

impl Dictionary {
    fn glossary(&self, words: &Arc<Words>) -> Arc<Glossary> {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((w, g)) = last.as_ref() { if Arc::ptr_eq(w, words) { return g.clone(); } }
        let g = Arc::new(Glossary::new(words));
        *last = Some((words.clone(), g.clone()));
        g
    }
}

/// Palavras conhecidas e totais. Marcadores, código e nomes próprios não contam.
fn count(toks: &[Tok], source: &str) -> (usize, usize) {
    let (mut known, mut total) = (0, 0);
    let mut start = true;
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Word { src, .. } => { let n = if source == "zh" { src.chars().count() } else { src.split_whitespace().count() }; known += n; total += n; start = false; }
            Tok::Unknown(w) => {
                // "Docker images": maiúscula fora do começo, ou antes de uma palavra conhecida, é um nome
                let capital = w.chars().next().is_some_and(char::is_uppercase);
                let before_noun = matches!(toks.get(i + 1), Some(Tok::Word { src, .. }) if !["the", "a", "an"].contains(&src.to_lowercase().as_str()));
                if !(source != "zh" && capital && (!start || before_noun)) { total += if w.chars().next().is_some_and(cjk) { w.chars().count() } else { 1 }; }
                start = false;
            }
            Tok::Punct(c) => start = matches!(c, '.' | '!' | '?' | '。' | '！' | '？'),
            Tok::Keep(_) => start = false,
        }
    }
    (known, total)
}

fn punct_for(target: &str, c: char) -> char {
    match (target, c) {
        ("zh", ',') => '，', ("zh", '.') => '。', ("zh", '?') => '？', ("zh", '!') => '！', ("zh", ':') => '：',
        ("zh", c) => c,
        (_, '，' | '、') => ',', (_, '。') => '.', (_, '？') => '?', (_, '！') => '!', (_, '：') => ':', (_, '；') => ';',
        (_, '（') => '(', (_, '）') => ')', (_, '「' | '『' | '《') => '“', (_, '」' | '』' | '》') => '”',
        (_, c) => c,
    }
}

fn assemble(target: &str, parts: &[Out]) -> String {
    let mut s = String::new();
    let mut open = false;
    for p in parts {
        match p {
            Out::Text(t) => {
                let glued = open || (target == "zh" && (s.ends_with(cjk) || t.starts_with(cjk)));
                if !s.is_empty() && !glued && !s.ends_with(['，', '。', '：']) { s.push(' '); }
                s.push_str(t);
                open = false;
            }
            Out::Punct(c) => {
                let c = punct_for(target, *c);
                if matches!(c, '¿' | '¡') { continue; }
                open = matches!(c, '(' | '[' | '“' | '«') || (c == '"' && s.matches('"').count() % 2 == 0);
                if open && !s.is_empty() { s.push(' '); }
                if matches!(c, '—' | '–' | '|' | '·') { s.push(' '); }
                s.push(c);
            }
        }
    }
    s
}

impl Dictionary {
    fn phrase(&self, g: &Glossary, source: &str, target: &str, text: &str, part: bool, depth: u8) -> Option<Done> {
        if depth > MAX_DEPTH { return None; }
        let text = text.trim().trim_start_matches(['¿', '¡']);
        if let Some(h) = pattern::find(&g.patterns, source, target, text) {
            let part_slot = h.output.contains("{X:pp}");
            if let Some(d) = self.phrase(g, source, target, h.slot, part_slot, depth + 1) {
                let mut inner = d.text;
                // a lacuna no meio da frase continua minúscula
                if !h.output.starts_with('{') { inner = lower_first(&inner); }
                let out = h.output.replace("{X:pp}", "{X}").replacen("{X}", &inner, 1);
                return Some(Done { text: out, known: d.known + 1, total: d.total + 1 });
            }
        }
        let toks = lex::lex(g, source, text);
        let (known, total) = count(&toks, source);
        let out = Clause { g, source, target, force_part: part }.render(&toks)?;
        Some(Done { text: assemble(target, &out), known, total })
    }

    fn one(&self, g: &Glossary, source: &str, target: &str, text: &str) -> Option<Answer> {
        if text.chars().count() > MAX_LEN || text.chars().any(|c| c.is_control() && c != '\n') { return None; }
        // linha a linha, para preservar as quebras
        let mut lines = Vec::new();
        let (mut known, mut total) = (0, 0);
        for line in text.split('\n') {
            if line.trim().is_empty() { lines.push(String::new()); continue; }
            let d = self.phrase(g, source, target, line, false, 0)?;
            known += d.known;
            total += d.total;
            lines.push(capitalize(line, source, &d.text));
        }
        let mut out = lines.join("\n");
        if target == "es" && out.ends_with('?') && !out.contains('¿') { out.insert(0, '¿'); }
        let coverage = Done { text: String::new(), known, total }.coverage();
        if out == text || coverage < HINT { return None; }
        Some(if coverage >= COVERAGE { Answer::Full(out) } else { Answer::Partial(out) })
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match (c.next(), c.clone().next()) {
        // siglas ficam como estão
        (Some(a), b) if !b.is_some_and(char::is_uppercase) => a.to_lowercase().chain(c).collect(),
        _ => s.to_string(),
    }
}

fn capitalize(source_text: &str, source: &str, out: &str) -> String {
    let first = source_text.chars().find(|c| c.is_alphabetic() || *c == '{');
    let wants = source == "zh" && first != Some('{') || first.is_some_and(char::is_uppercase);
    let mut c = out.chars();
    match c.next() {
        Some(a) if wants && !out.starts_with('{') => a.to_uppercase().chain(c).collect(),
        Some(a) if !wants && first.is_some_and(char::is_lowercase) => a.to_lowercase().chain(c).collect(),
        _ => out.to_string(),
    }
}

impl Provider for Dictionary {
    fn translate(&self, batch: &Batch) -> Vec<Option<Answer>> {
        let g = self.glossary(&batch.words);
        let g = &*g;
        let source = batch.declared.clone().or_else(|| detect::detect(g, &batch.corpus).map(str::to_string));
        batch.texts.iter().map(|t| {
            let source = source.as_deref().filter(|s| *s != batch.target)?;
            self.one(g, source, &batch.target, t)
        }).collect()
    }

    fn stamp(&self) -> u64 { crate::doc::fnv(env!("CARGO_PKG_VERSION")) }
}
