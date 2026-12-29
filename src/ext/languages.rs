//! Idiomas registrados pelas extensões (`ced.i18n`). O que vem de uma extensão não é confiável:
//! tudo é validado antes de virar tradução. O inglês é embutido e não pode ser substituído.

use crate::i18n::{self, tr, tr_args, Table};
use crate::translate::{Entry, Words, LANGS};
use std::sync::Arc;
use serde_json::Value;

/// Idioma do código-fonte (as chaves), sempre disponível.
pub const BASE_ID: &str = "en";
const BASE_NAME: &str = "English";

const MAX_LANGS: usize = 16;
const MAX_ENTRIES: usize = 2000;
const MAX_KEY: usize = 1000;
const MAX_VALUE: usize = 2000;
const MAX_NAME: usize = 40;
const MAX_WORDS: usize = 4000;
const MAX_WORD: usize = 100;
const MAX_PATTERNS: usize = 200;
/// Tamanho máximo do pedido de registro inteiro.
pub const MAX_BODY: usize = 1 << 20;

pub struct Language { pub id: String, pub name: String, pub owner: String, pub table: &'static Table }

#[derive(Default)]
pub struct Catalog {
    list: Vec<Language>,
    /// Escolha do usuário (settings.ini); pode apontar para um idioma que não existe.
    wanted: String,
    /// Palavras para o tradutor, com a extensão que as registrou.
    glossaries: Vec<(String, Words)>,
    /// Soma de `glossaries`; só é remontada quando algo muda (o tradutor compara o ponteiro).
    words: Arc<Words>,
}

fn valid_id(id: &str) -> bool {
    (2..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !id.starts_with('-')
}

/// Caractere de controle ou de reordenação de texto (engana quem lê). `newline`: aceita quebra de linha.
fn bad_char(c: char, newline: bool) -> bool {
    (c.is_control() && !(newline && c == '\n')) || matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Validação de uma tradução (dicionário registrado, resultado do tradutor ou cache).
pub fn check_pair(k: &str, v: &str) -> Result<(), String> {
    if k.is_empty() || k.len() > MAX_KEY || v.is_empty() || v.len() > MAX_VALUE { return Err(tr("language: empty or too long translation").into()); }
    if k.chars().any(|c| bad_char(c, true)) || v.chars().any(|c| bad_char(c, k.contains('\n'))) {
        return Err(tr("language: control character in a translation").into());
    }
    if i18n::placeholders(k) != i18n::placeholders(v) { return Err(tr_args("language: the placeholders differ in «{key}»", &[("key", &k)])); }
    Ok(())
}

fn entry(pair: &Value) -> Result<(String, String), String> {
    let (Some(k), Some(v)) = (pair.get(0).and_then(Value::as_str), pair.get(1).and_then(Value::as_str)) else {
        return Err(tr("language: translations must be text").into());
    };
    check_pair(k, v)?;
    Ok((k.to_string(), v.to_string()))
}

fn invalid_word() -> String { tr("language: invalid word in the glossary").to_string() }

/// `{"pos": "n", "<idioma>": "forma;alternativa", …}`. Classes e formas como em `translate::glossary`.
fn word(v: &Value) -> Result<Entry, String> {
    let o = v.as_object().ok_or_else(invalid_word)?;
    let code = o.get("pos").and_then(Value::as_str).ok_or_else(invalid_word)?;
    let (pos, many, front) = crate::translate::parse_pos(code).ok_or_else(invalid_word)?;
    let mut forms = std::collections::HashMap::new();
    for (lang, f) in o.iter().filter(|(k, _)| *k != "pos") {
        let text = f.as_str().ok_or_else(invalid_word)?;
        if !valid_id(lang) || text.len() > MAX_WORD || text.chars().any(|c| bad_char(c, false) || "{}|".contains(c)) { return Err(invalid_word()); }
        let list: Vec<_> = text.split(';').filter(|s| !s.trim().is_empty()).map(|s| crate::translate::parse_form(pos, s)).collect();
        if list.is_empty() || list.iter().any(|f| f.text.is_empty()) { return Err(invalid_word()); }
        forms.insert(lang.clone(), list);
    }
    if forms.is_empty() { return Err(invalid_word()); }
    Ok(Entry { pos, many, front, forms })
}

/// `{"en": "Failed to {X}", "pt": "Falha ao {X}", …}`: as únicas chaves permitidas são `{X}` e `{X:pp}`.
fn pattern(v: &Value) -> Result<[String; 4], String> {
    let o = v.as_object().ok_or_else(invalid_word)?;
    let mut out: [String; 4] = Default::default();
    for (lang, text) in o {
        let at = LANGS.iter().position(|l| l == lang).ok_or_else(invalid_word)?;
        let text = text.as_str().ok_or_else(invalid_word)?;
        let rest = text.replace("{X:pp}", "").replace("{X}", "");
        if text.len() > MAX_WORD * 2 || text.chars().any(|c| bad_char(c, false)) || rest.contains(['{', '}', '|']) { return Err(invalid_word()); }
        out[at] = text.to_string();
    }
    Ok(out)
}

fn list<'a>(body: &'a Value, key: &str) -> &'a [Value] { body.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice) }

impl Catalog {
    /// `body`: `{"id":…,"name":…,"strings":[[chave, tradução], …]}`. Rejeita o registro inteiro se algo estiver errado.
    pub fn register(&mut self, owner: &str, body: &Value) -> Result<(), String> {
        let id = body.get("id").and_then(Value::as_str).unwrap_or("");
        let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim();
        if !valid_id(id) { return Err(tr("language: invalid id").into()); }
        if id.eq_ignore_ascii_case(BASE_ID) { return Err(tr("language: English is built in and cannot be replaced").into()); }
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(|c| bad_char(c, false)) || name.eq_ignore_ascii_case(BASE_NAME) {
            return Err(tr("language: invalid name").into());
        }
        let existing = self.list.iter().position(|l| l.id == id);
        if existing.is_some_and(|i| self.list[i].owner != owner) { return Err(tr_args("language: «{id}» was already registered by another extension", &[("id", &id)])); }
        if existing.is_none() && self.list.len() >= MAX_LANGS { return Err(tr("language: too many languages").into()); }
        let pairs = body.get("strings").and_then(Value::as_array).ok_or_else(|| tr("language: \"strings\" is missing"))?;
        if pairs.len() > MAX_ENTRIES { return Err(tr("language: too many translations").into()); }
        let entries = pairs.iter().map(entry).collect::<Result<Vec<_>, _>>()?;
        let lang = Language { id: id.to_string(), name: name.to_string(), owner: owner.to_string(), table: i18n::intern(&entries)? };
        match existing { Some(i) => self.list[i] = lang, None => self.list.push(lang) }
        self.apply();
        Ok(())
    }

    /// Palavras (`entries`) e moldes (`patterns`) para o tradutor; rejeita tudo se algo for inválido.
    pub fn register_glossary(&mut self, owner: &str, body: &Value) -> Result<(), String> {
        let (entries, patterns) = (list(body, "entries"), list(body, "patterns"));
        if entries.is_empty() && patterns.is_empty() { return Err(invalid_word()); }
        let others: usize = self.glossaries.iter().filter(|g| g.0 != owner).map(|g| g.1.entries.len()).sum();
        let other_patterns: usize = self.glossaries.iter().filter(|g| g.0 != owner).map(|g| g.1.patterns.len()).sum();
        if entries.len() > MAX_ENTRIES || others + entries.len() > MAX_WORDS || other_patterns + patterns.len() > MAX_PATTERNS {
            return Err(tr("language: too many translations").into());
        }
        let words = Words { entries: entries.iter().map(word).collect::<Result<_, _>>()?, patterns: patterns.iter().map(pattern).collect::<Result<_, _>>()? };
        self.glossaries.retain(|g| g.0 != owner);
        self.glossaries.push((owner.to_string(), words));
        self.merge_words();
        Ok(())
    }

    fn merge_words(&mut self) {
        let mut all = Words::default();
        for (_, w) in &self.glossaries { all.entries.extend(w.entries.iter().cloned()); all.patterns.extend(w.patterns.iter().cloned()); }
        self.words = Arc::new(all);
    }

    pub fn words(&self) -> Arc<Words> { self.words.clone() }

    fn find(&self, id: &str) -> Option<&Language> { self.list.iter().find(|l| l.id == id) }

    #[cfg(test)]
    pub fn table(&self, id: &str) -> Option<&'static Table> { self.find(id).map(|l| l.table) }

    /// (id, nome), com o inglês primeiro.
    pub fn list(&self) -> Vec<(&str, &str)> {
        std::iter::once((BASE_ID, BASE_NAME)).chain(self.list.iter().map(|l| (l.id.as_str(), l.name.as_str()))).collect()
    }

    /// Idioma em uso: o escolhido, ou o inglês se ele não existir.
    pub fn current(&self) -> &str { self.find(&self.wanted).map_or(BASE_ID, |l| l.id.as_str()) }

    pub fn set_wanted(&mut self, id: &str) { self.wanted = id.to_string(); self.apply(); }

    /// Troca pedida por uma extensão: só para um idioma que existe.
    pub fn choose(&mut self, id: &str) -> Result<(), String> {
        if id != BASE_ID && self.find(id).is_none() { return Err(tr("language: unknown language").into()); }
        self.set_wanted(id);
        Ok(())
    }

    fn apply(&self) { i18n::activate(self.find(&self.wanted).map(|l| l.table)); }

    pub fn remove_owner(&mut self, owner: &str) {
        self.list.retain(|l| l.owner != owner);
        if self.glossaries.iter().any(|g| g.0 == owner) { self.glossaries.retain(|g| g.0 != owner); self.merge_words(); }
        self.apply();
    }

    /// Esquece os idiomas (recarga das extensões); a escolha do usuário fica.
    pub fn clear(&mut self) { self.list.clear(); self.glossaries.clear(); self.words = Arc::default(); self.apply(); }
}
