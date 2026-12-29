//! Tradução dos textos de extensões de terceiros. Consultar nunca bloqueia nem lê disco: o que falta
//! entra numa fila, traduzida pelo provedor fora da thread da interface.

use super::languages::check_pair;
use super::literals::Literals;
use super::trans_cache as cache;
use crate::i18n;
use crate::translate::{Answer, Batch, Provider, Words};
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

const BATCH: usize = 100;

#[derive(Default)]
struct Memory { done: HashMap<String, Answer>, asked: HashSet<String>, queue: Vec<String> }

struct Ext { literals: Literals, corpus: Arc<Vec<String>>, declared: Option<String>, mem: Memory }

type Done = Vec<(String, Answer)>;

#[derive(Default)]
pub struct Translator {
    provider: Option<Arc<dyn Provider>>,
    dir: PathBuf,
    lang: String,
    words: Arc<Words>,
    /// Muda com as palavras ou o provedor: cache de outra versão é descartado.
    stamp: u64,
    exts: HashMap<String, Ext>,
    job: Option<(Receiver<Done>, String)>,
}

fn stamp(p: &dyn Provider, words: &Words) -> u64 {
    // ordem estável: as entradas têm um mapa dentro
    let mut parts: Vec<String> = words.patterns.iter().map(|p| p.join("|")).collect();
    for e in &words.entries {
        let mut f: Vec<String> = e.forms.iter().map(|(l, f)| format!("{l}={f:?}")).collect();
        f.sort();
        parts.push(format!("{:?}{f:?}", e.pos));
    }
    p.stamp() ^ if parts.is_empty() { 0 } else { crate::doc::fnv(&parts.join(";")) }
}

/// Original ao lado da tradução (telas em que um texto mal traduzido esconderia um risco).
pub fn both(translated: &str, original: &str) -> String {
    if translated == original { original.to_string() } else { format!("{translated}\n({original})") }
}

impl Translator {
    pub fn new(dir: PathBuf) -> Translator { Translator { dir, lang: super::languages::BASE_ID.into(), ..Default::default() } }

    pub fn set_provider(&mut self, p: Arc<dyn Provider>) { self.provider = Some(p); self.reload(); }

    /// Idioma de destino e palavras registradas (chamado a cada quadro: compara só o ponteiro).
    pub fn configure(&mut self, lang: &str, words: Arc<Words>) {
        if lang == self.lang && Arc::ptr_eq(&words, &self.words) { return; }
        self.lang = lang.to_string();
        self.words = words;
        self.reload();
    }

    fn reload(&mut self) {
        self.job = None;
        self.stamp = self.provider.as_deref().map_or(0, |p| stamp(p, &self.words));
        let ids: Vec<String> = self.exts.keys().cloned().collect();
        for id in ids { self.load(&id); }
    }

    fn load(&mut self, id: &str) {
        let done = cache::load(&cache::file(&self.dir, id, &self.lang), self.stamp);
        if let Some(e) = self.exts.get_mut(id) { e.mem = Memory { done, ..Default::default() }; }
    }

    /// Registra os textos fixos de uma extensão (soma aos já registrados) e lê o cache dela.
    pub fn add(&mut self, id: &str, literals: Literals, declared: Option<String>) {
        let e = self.exts.entry(id.to_string()).or_insert_with(|| Ext { literals: Literals::default(), corpus: Arc::default(), declared: None, mem: Default::default() });
        e.literals.merge(literals);
        e.corpus = Arc::new(e.literals.corpus());
        e.declared = declared.or_else(|| e.declared.take());
        self.load(id);
    }

    pub fn clear(&mut self) { self.exts.clear(); self.job = None; }

    /// Tradução do texto de tela de uma extensão. `None` = mostrar como está (dado, sem tradução ou na fila).
    pub fn lookup(&mut self, id: &str, text: &str, consent: bool) -> Option<Answer> {
        let can_ask = self.provider.is_some();
        let e = self.exts.get_mut(id)?;
        let (key, values) = e.literals.find(text)?;
        let names: Vec<String> = (0..values.len()).map(|i| i.to_string()).collect();
        let args: Vec<(&str, &dyn Display)> = names.iter().zip(&values).map(|(n, v)| (n.as_str(), v as &dyn Display)).collect();
        let filled = |t: &str| i18n::fill(t, &args);
        if !consent {
            let dictionary = i18n::tr(key);
            if dictionary != key { return Some(Answer::Full(filled(dictionary))); }
        }
        let m = &mut e.mem;
        match m.done.get(key) {
            Some(Answer::Full(t)) => Some(Answer::Full(filled(t))),
            Some(Answer::Partial(t)) => Some(Answer::Partial(filled(t))),
            None => {
                if can_ask && !m.asked.contains(key) { m.asked.insert(key.to_string()); m.queue.push(key.to_string()); }
                None
            }
        }
    }

    /// Para as telas de consentimento e a lista: sempre com o original.
    pub fn shown(&mut self, id: &str, original: &str) -> String {
        match self.lookup(id, original, true) {
            Some(Answer::Full(t)) => both(&t, original),
            Some(Answer::Partial(t)) => format!("{original}\n(≈ {t})"),
            None => original.to_string(),
        }
    }

    pub fn busy(&self) -> bool { self.job.is_some() || self.exts.values().any(|e| !e.mem.queue.is_empty()) }

    /// Recolhe o que ficou pronto e despacha o próximo lote. `true` = chegaram traduções.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        if let Some((rx, id)) = &self.job {
            match rx.try_recv() {
                Ok(done) => {
                    if let Some(e) = self.exts.get_mut(id) { changed = !done.is_empty(); e.mem.done.extend(done); }
                    self.job = None;
                }
                Err(TryRecvError::Disconnected) => self.job = None,
                Err(TryRecvError::Empty) => return false,
            }
        }
        self.dispatch();
        changed
    }

    fn dispatch(&mut self) {
        let Some(provider) = self.provider.clone() else { return };
        let Some(id) = self.exts.iter().find(|(_, e)| !e.mem.queue.is_empty()).map(|(id, _)| id.clone()) else { return };
        let (stamp, words) = (self.stamp, self.words.clone());
        let Some(e) = self.exts.get_mut(&id) else { return };
        let m = &mut e.mem;
        let texts: Vec<String> = m.queue.drain(..m.queue.len().min(BATCH)).collect();
        let batch = Batch { texts, corpus: e.corpus.clone(), declared: e.declared.clone(), target: self.lang.clone(), words };
        let (path, mut all) = (cache::file(&self.dir, &id, &self.lang), m.done.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let results = provider.translate(&batch);
            // o resultado não é confiável: mesma validação dos dicionários
            let done: Done = batch.texts.into_iter().zip(results).filter_map(|(src, a)| {
                let a = a?;
                let (Answer::Full(t) | Answer::Partial(t)) = &a;
                check_pair(&src, t).is_ok().then_some((src, a))
            }).collect();
            if !done.is_empty() { all.extend(done.iter().cloned()); cache::save(&path, stamp, &all); }
            let _ = tx.send(done);
        });
        self.job = Some((rx, id));
    }
}
