//! Varre o código-fonte: o Ced sem extensão não mostra português, e o dicionário da extensão de
//! idiomas tem exatamente as chaves usadas.

use crate::ext::bundled;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Lê o literal (Rust ou TS) que começa em `s`.
fn literal(s: &str) -> Option<String> {
    let mut chars = s.chars().peekable();
    let quote = chars.next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut out = String::new();
    loop {
        match chars.next()? {
            c if c == quote => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                // barra no fim da linha: o literal continua sem os espaços iniciais
                '\n' => while chars.peek().is_some_and(|c| c.is_whitespace()) { chars.next(); },
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
}

/// Primeiro argumento literal de cada chamada a `name`.
fn calls(src: &str, name: &str, out: &mut BTreeSet<String>) {
    let open = format!("{name}(");
    for (i, _) in src.match_indices(&open) {
        if src[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') { continue; }
        if let Some(k) = literal(src[i + open.len()..].trim_start()) { out.insert(k); }
    }
}

/// Todos os literais, pulando comentários (e literais de caractere, para `'"'` não confundir).
fn literals(src: &str, rust: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = src[i..].chars().next() {
        let rest = &src[i..];
        if rest.starts_with("//") { i += rest.find('\n').unwrap_or(rest.len()); continue; }
        if rest.starts_with("/*") { i += rest.find("*/").map_or(rest.len(), |n| n + 2); continue; }
        if rust && c == '\'' {
            let end = if rest[1..].starts_with('\\') { rest[3..].find('\'').map(|n| n + 4) } else { rest.char_indices().nth(2).filter(|x| x.1 == '\'').map(|x| x.0 + 1) };
            i += end.unwrap_or(1);
            continue;
        }
        if rust && c == 'r' && (rest.starts_with("r\"") || rest.starts_with("r#")) {
            let hashes = rest[1..].chars().take_while(|c| *c == '#').count();
            let close = format!("\"{}", "#".repeat(hashes));
            if let Some(n) = rest[2 + hashes..].find(&close) { out.push(rest[2 + hashes..2 + hashes + n].to_string()); i += 2 + hashes + n + close.len(); continue; }
        }
        if c == '"' || (!rust && matches!(c, '\'' | '`')) {
            let mut n = 1;
            let b = rest.as_bytes();
            while n < b.len() && b[n] != c as u8 { n += if b[n] == b'\\' { 2 } else { 1 }; }
            out.extend(literal(&rest[..(n + 1).min(rest.len())]));
            i += n + 1;
            continue;
        }
        i += c.len_utf8();
    }
    out
}

/// Fontes do editor sem os testes. `translate/` fica fora: é a gramática do tradutor, não texto de tela.
fn sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if p.is_dir() { if name != "translate" && name != "tests" { walk(&p, out); } }
            else if name.ends_with(".rs") && !name.ends_with("tests.rs") && !name.ends_with("_test.rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                out.push((p, text.split("#[cfg(test)]\nmod tests {").next().unwrap().to_string()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

fn looks_portuguese(s: &str) -> bool {
    const WORDS: [&str; 37] = ["de", "da", "não", "nao", "para", "com", "sem", "uma", "ou", "em", "arquivo", "pasta", "erro", "falhou", "instalado", "instalar", "abrir", "fechar",
        "salvar", "salvo", "nenhum", "nenhuma", "já", "você", "aqui", "idioma", "palavra", "permissão", "extensão", "baixar", "uso", "gravado", "pronto", "nada", "removido", "atalho", "rodando"];
    s.chars().any(|c| "áàâãéêíóôõúçÁÀÂÃÉÊÍÓÔÕÚÇ".contains(c))
        // endereços ficam de fora (".com" não é a preposição)
        || s.split_whitespace().filter(|w| !w.to_lowercase().contains(".com") && !w.contains("://")).flat_map(|w| w.split(|c: char| !c.is_alphabetic())).any(|w| WORDS.contains(&w.to_lowercase().as_str()))
}

#[test]
fn nothing_in_portuguese_without_an_extension() {
    let mut found = Vec::new();
    let mut check = |name: &str, texts: Vec<String>| found.extend(texts.into_iter().filter(|t| looks_portuguese(t)).map(|t| format!("{name}: {t:?}")));
    for (p, code) in sources() { check(&p.display().to_string(), literals(&code, true)); }
    check("prelude.js", literals(include_str!("ext/prelude.js"), false));
    for b in bundled::EXTENSIONS {
        check(b.id, literals(b.code, false));
        check(b.id, literals(b.manifest, false));
    }
    check("ced.desktop", vec![crate::install::desktop_entry(std::path::Path::new("ced"))]);
    // o menu do Windows não é do Ced: sai no idioma do Windows
    found.retain(|f| !f.ends_with("\"Abrir no Ced\""));
    assert!(found.is_empty(), "{} textos em português:\n{}", found.len(), found.join("\n"));
}

fn used_keys(extension_code: &str) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for (p, code) in sources() {
        if p.ends_with("src/i18n.rs") { continue; }
        for name in ["tr", "tr_args", "tr_mark"] { calls(&code, name, &mut used); }
        // `tr_args(if x { "a" } else { "b" }, …)`
        for (i, _) in code.match_indices("tr_args(if ") {
            let line = code[i..].lines().next().unwrap();
            for part in line.split("{ \"").skip(1).take(2) { used.extend(literal(&format!("\"{part}"))); }
        }
    }
    for name in ["__tr", "translate"] { calls(include_str!("ext/prelude.js"), name, &mut used); }
    for code in bundled::EXTENSIONS.iter().map(|b| b.code).chain([extension_code]) { calls(code, "t", &mut used); }
    for b in bundled::EXTENSIONS {
        let m = crate::ext::manifest::parse(b.manifest).unwrap();
        used.insert(m.description);
        used.extend(m.modifies);
    }
    used
}

#[test]
#[ignore = "precisa de CED_IDIOMAS_DIR (a extensão de idiomas fica fora do Ced)"]
fn portuguese_dictionary_has_every_key_and_nothing_else() {
    let host = crate::ext::idiomas_dir_tests::idiomas_host();
    let table = host.langs.borrow().table("pt").expect("português registrado pela extensão");
    let dir = PathBuf::from(std::env::var_os("CED_IDIOMAS_DIR").unwrap());
    let code = std::fs::read_to_string(dir.join("index.ts")).unwrap();
    let mut used = used_keys(&code);
    // o manifesto da própria extensão também é traduzido
    let m = crate::ext::manifest::parse(&std::fs::read_to_string(dir.join("extension.json")).unwrap()).unwrap();
    used.insert(m.description);
    used.extend(m.modifies);
    assert!(used.len() > 300, "a varredura achou pouco: {}", used.len());
    let missing: Vec<&String> = used.iter().filter(|k| !table.contains_key(k.as_str())).collect();
    let unused: Vec<&&str> = table.keys().filter(|k| !used.contains(**k)).collect();
    assert!(missing.is_empty() && unused.is_empty(), "faltam: {missing:#?}\nsobram: {unused:#?}");
    for (k, v) in table { assert_eq!(crate::i18n::placeholders(k), crate::i18n::placeholders(v), "{k}"); }
    println!("textos conferidos: {}", table.len());
}
