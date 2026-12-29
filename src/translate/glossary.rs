//! Glossário de conceitos: cada linha é um conceito com as formas em cada idioma
//! (`classe|en|pt|es|zh`, alternativas com `;`, a primeira é a que se escreve).
//! Substantivo: `palavra/m|f/plural`. Verbo: `infinitivo/particípio/gerúndio`. `!` = preferida numa ambiguidade.

use super::inflect;
use std::collections::HashMap;

pub const LANGS: [&str; 4] = ["en", "pt", "es", "zh"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pos { Noun, Verb, Adj, Adv, Det, Conj, Of, Cop, Phrase, Post, Measure, Prog, Perf, After, Particle }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form { pub text: String, pub fem: bool, pub plural: Option<String>, pub part: Option<String>, pub ger: Option<String>, pub preferred: bool }

/// Um conceito registrado por uma extensão.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub pos: Pos,
    /// Substantivo que, sem número na origem, sai no plural (ex.: "logs").
    pub many: bool,
    /// Adjetivo que vem antes do substantivo em pt/es.
    pub front: bool,
    pub forms: HashMap<String, Vec<Form>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VForm { Base, Part, Ger, Third }

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sense {
    pub concept: usize,
    pub form: VForm,
    pub many: bool,
    /// É a forma escrita no glossário (vence flexões geradas).
    pub lemma: bool,
    preferred: bool,
}

pub fn parse_pos(code: &str) -> Option<(Pos, bool, bool)> {
    let (c, many, front) = match code { "n+" => ("n", true, false), "a<" => ("a", false, true), c => (c, false, false) };
    let pos = match c {
        "n" => Pos::Noun, "v" => Pos::Verb, "a" => Pos::Adj, "r" => Pos::Adv, "d" => Pos::Det, "c" => Pos::Conj, "o" => Pos::Of, "b" => Pos::Cop,
        "p" => Pos::Phrase, "j" => Pos::Post, "m" => Pos::Measure, "g" => Pos::Prog, "f" => Pos::Perf, "s" => Pos::After, "w" => Pos::Particle,
        _ => return None,
    };
    Some((pos, many, front))
}

pub fn parse_form(pos: Pos, text: &str) -> Form {
    let mut it = text.split('/');
    let first = it.next().unwrap_or("").trim();
    let mut f = Form { preferred: first.ends_with('!'), text: first.trim_end_matches('!').to_string(), ..Default::default() };
    let rest: Vec<&str> = it.map(str::trim).collect();
    let opt = |i: usize| rest.get(i).filter(|s| !s.is_empty()).map(|s| s.to_string());
    if pos == Pos::Verb { f.part = opt(0); f.ger = opt(1); }
    else {
        for r in &rest { match *r { "m" => {} "f" => f.fem = true, "" => {} p => f.plural = Some(p.to_string()) } }
    }
    f
}

/// Formato compacto, usado pelos testes.
#[cfg(test)]
pub fn parse(text: &str) -> Vec<Entry> {
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|line| {
        let mut cols = line.split('|');
        let (pos, many, front) = parse_pos(cols.next()?)?;
        let forms = LANGS.iter().zip(cols).filter_map(|(lang, col)| {
            let v: Vec<Form> = col.split(';').filter(|s| !s.trim().is_empty()).map(|s| parse_form(pos, s)).collect();
            (!v.is_empty()).then(|| (lang.to_string(), v))
        }).collect();
        Some(Entry { pos, many, front, forms })
    }).collect()
}

/// Tudo o que as extensões registraram para o tradutor. O Ced não traz palavra nenhuma.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Words {
    pub entries: Vec<Entry>,
    /// Frases com lacuna, uma coluna por idioma de `LANGS`.
    pub patterns: Vec<[String; 4]>,
}

/// Entradas indexadas por idioma e forma escrita (minúsculas).
pub struct Glossary {
    pub entries: Vec<Entry>,
    pub patterns: Vec<[String; 4]>,
    index: HashMap<String, HashMap<String, Vec<Sense>>>,
    /// Maior forma de cada idioma, em caracteres (zh) ou palavras (os outros): limita a segmentação.
    longest: HashMap<String, usize>,
}

impl Glossary {
    /// Na ambiguidade vence quem foi registrado primeiro (ou tem `!`).
    pub fn new(words: &Words) -> Glossary {
        let mut g = Glossary { entries: Vec::new(), patterns: words.patterns.clone(), index: HashMap::new(), longest: HashMap::new() };
        for e in &words.entries { g.add(e.clone()); }
        for senses in g.index.values_mut().flat_map(HashMap::values_mut) { senses.sort_by_key(|s| (!s.lemma, !s.preferred)); }
        g
    }

    fn add(&mut self, e: Entry) {
        let concept = self.entries.len();
        for (lang, forms) in &e.forms {
            for f in forms {
                let mut put = |text: &str, form: VForm, many: bool, lemma: bool| {
                    let key = text.to_lowercase();
                    let n = if lang == "zh" { key.chars().count() } else { key.split_whitespace().count() };
                    let max = self.longest.entry(lang.clone()).or_default();
                    *max = (*max).max(n.min(12));
                    let v = self.index.entry(lang.clone()).or_default().entry(key).or_default();
                    if !v.iter().any(|s| s.concept == concept && s.form == form && s.many == many) { v.push(Sense { concept, form, many, lemma, preferred: f.preferred }); }
                };
                put(&f.text, VForm::Base, false, true);
                if lang == "zh" { continue; }
                match e.pos {
                    Pos::Noun => put(&f.plural.clone().unwrap_or_else(|| inflect::plural(lang, &f.text)), VForm::Base, true, false),
                    Pos::Verb => {
                        let part = f.part.clone().unwrap_or_else(|| inflect::participle(lang, &f.text));
                        for (fem, many) in [(false, false), (true, false), (false, true), (true, true)] {
                            put(&inflect::agree(lang, &part, fem, many), VForm::Part, many, false);
                        }
                        put(&f.ger.clone().unwrap_or_else(|| inflect::gerund(lang, &f.text)), VForm::Ger, false, false);
                        put(&inflect::third(lang, &f.text), VForm::Third, false, false);
                    }
                    Pos::Adj | Pos::Post | Pos::Det => {
                        for (fem, many) in [(true, false), (false, true), (true, true)] { put(&inflect::agree(lang, &f.text, fem, many), VForm::Base, many, false); }
                    }
                    _ => {}
                }
            }
        }
        self.entries.push(e);
    }

    pub fn senses(&self, lang: &str, word: &str) -> Option<&[Sense]> { self.index.get(lang)?.get(&word.to_lowercase()).map(Vec::as_slice) }

    pub fn longest(&self, lang: &str) -> usize { self.longest.get(lang).copied().unwrap_or(1) }

    /// Forma principal do conceito no idioma.
    pub fn form(&self, concept: usize, lang: &str) -> Option<&Form> { self.entries[concept].forms.get(lang)?.first() }
}
