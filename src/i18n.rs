//! Tradução dos textos do editor. O texto em inglês é a chave: sem tradução, sai o próprio inglês.
//! A tabela ativa é um ponteiro atômico para dados que nunca são liberados: consultar a cada quadro
//! não aloca nem trava.

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::Mutex;

pub type Table = HashMap<&'static str, &'static str>;

#[cfg(not(test))]
mod active {
    use super::Table;
    use std::sync::atomic::{AtomicPtr, Ordering};
    static ACTIVE: AtomicPtr<Table> = AtomicPtr::new(std::ptr::null_mut());
    pub fn set(t: Option<&'static Table>) { ACTIVE.store(t.map_or(std::ptr::null_mut(), |t| t as *const Table as *mut Table), Ordering::Release); }
    // SAFETY: só `set` grava, e sempre nulo ou uma referência `'static`
    pub fn get() -> Option<&'static Table> { unsafe { ACTIVE.load(Ordering::Acquire).as_ref() } }
}

/// Nos testes o idioma é por thread: um teste que troca o idioma não atrapalha os que rodam em paralelo.
#[cfg(test)]
mod active {
    use super::Table;
    use std::cell::Cell;
    thread_local!(static ACTIVE: Cell<Option<&'static Table>> = const { Cell::new(None) });
    pub fn set(t: Option<&'static Table>) { ACTIVE.with(|a| a.set(t)); }
    pub fn get() -> Option<&'static Table> { ACTIVE.with(Cell::get) }
}

/// `None` = inglês.
pub fn activate(t: Option<&'static Table>) { active::set(t); }

/// Tradução de `text` no idioma ativo, ou o próprio `text`.
pub fn tr(text: &str) -> &str {
    match active::get() { Some(t) => t.get(text).copied().unwrap_or(text), None => text }
}

/// Marca um texto para tradução posterior (constantes): quem exibe chama `tr`.
pub const fn tr_mark(text: &'static str) -> &'static str { text }

/// `tr` com valores no lugar de `{nome}`.
pub fn tr_args(text: &str, args: &[(&str, &dyn Display)]) -> String { fill(tr(text), args) }

/// Uma passada só: um valor que contenha `{outro}` não é expandido de novo.
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match placeholder_at(rest).and_then(|n| args.iter().find(|(k, _)| *k == n)) {
            Some((n, v)) => { out.push_str(&v.to_string()); rest = &rest[n.len() + 2..]; }
            None => { out.push('{'); rest = &rest[1..]; }
        }
    }
    out.push_str(rest);
    out
}

/// Nome do marcador se `s` começa com `{nome}`.
fn placeholder_at(s: &str) -> Option<&str> {
    let body = s.strip_prefix('{')?;
    let end = body.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))?;
    (end > 0 && body[end..].starts_with('}')).then(|| &body[..end])
}

/// Marcadores de um texto, em ordem alfabética (com repetições).
pub fn placeholders(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s.match_indices('{').filter_map(|(i, _)| placeholder_at(&s[i..])).collect();
    v.sort_unstable();
    v
}

/// Teto da memória que dicionários podem ocupar (nada é liberado).
const MAX_INTERNED: usize = 4 << 20;

/// Guarda um dicionário para sempre. Textos e tabelas iguais são reaproveitados, então recarregar as
/// extensões não gasta memória de novo.
pub fn intern(entries: &[(String, String)]) -> Result<&'static Table, String> {
    static STORE: Mutex<Option<(HashSet<&'static str>, Vec<&'static Table>, usize)>> = Mutex::new(None);
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let (strings, tables, used) = guard.get_or_insert_with(Default::default);
    let same = |t: &&&Table| t.len() == entries.len() && entries.iter().all(|(k, v)| t.get(k.as_str()) == Some(&v.as_str()));
    if let Some(t) = tables.iter().find(same) { return Ok(t); }
    let new: usize = entries.iter().flat_map(|(k, v)| [k, v]).filter(|s| !strings.contains(s.as_str())).map(|s| s.len()).sum();
    if *used + new > MAX_INTERNED { return Err("language memory exhausted".into()); }
    *used += new;
    let mut keep = |s: &str| -> &'static str {
        if let Some(x) = strings.get(s) { return x; }
        let x: &'static str = Box::leak(s.to_owned().into_boxed_str());
        strings.insert(x);
        x
    };
    let table: Table = entries.iter().map(|(k, v)| (keep(k), keep(v))).collect();
    let table: &'static Table = Box::leak(Box::new(table));
    tables.push(table);
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitution_is_a_single_pass() {
        assert_eq!(fill("Erro ao salvar {path}: {e}", &[("path", &"/a/{e}"), ("e", &"negado")]), "Erro ao salvar /a/{e}: negado");
        assert_eq!(fill("{x} {y} { {z", &[("x", &1)]), "1 {y} { {z");
    }

    #[test]
    fn placeholders_are_listed_sorted() {
        assert_eq!(placeholders("{b} {a} {a} {{json .}} {}"), ["a", "a", "b"]);
    }

    #[test]
    fn switching_and_fallback() {
        let pt = intern(&[("Open".into(), "Abrir".into())]).unwrap();
        assert!(std::ptr::eq(pt, intern(&[("Open".into(), "Abrir".into())]).unwrap()), "reaproveita a tabela");
        assert_eq!(tr("Open"), "Open");
        activate(Some(pt));
        assert_eq!((tr("Open"), tr("No translation")), ("Abrir", "No translation"));
        activate(None);
        assert_eq!(tr("Open"), "Open");
    }
}
