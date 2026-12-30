//! Gera e confere `assets/licenses.json` a partir das dependências que entram no programa de Linux e no de Windows.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/licenses.json");
const TARGETS: [&str; 2] = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"];
/// Licenças que combinam com distribuir o Ced sob MIT. Uma fora daqui precisa ser olhada por alguém.
const FINE: [&str; 13] = ["MIT", "Apache-2.0", "Unicode-3.0", "Unlicense", "Zlib", "BSD-2-Clause", "BSD-3-Clause", "ISC", "BSL-1.0", "CC0-1.0", "0BSD", "MPL-2.0", "OFL-1.1"];

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }

fn cargo(args: &[&str]) -> Vec<u8> {
    let o = std::process::Command::new(env!("CARGO")).current_dir(env!("CARGO_MANIFEST_DIR")).args(args).args(["--locked", "--offline"]).output().unwrap();
    assert!(o.status.success(), "rode `cargo fetch` antes: {}", String::from_utf8_lossy(&o.stderr));
    o.stdout
}

/// (nome, versão) -> pacote. Quem diz o que entra é o `cargo tree`: ele conhece as opções ligadas de cada
/// biblioteca, e o `metadata` lista também o que ficou desligado.
fn packages() -> BTreeMap<(String, String), Value> {
    let m: Value = serde_json::from_slice(&cargo(&["metadata", "--format-version", "1"])).unwrap();
    let mut used = BTreeSet::new();
    for target in TARGETS {
        let tree = String::from_utf8(cargo(&["tree", "--edges", "normal,build", "--prefix", "none", "--format", "{p}", "--target", target])).unwrap();
        used.extend(tree.lines().filter_map(|l| { let mut w = l.split(' '); Some((w.next()?.to_string(), w.next()?.strip_prefix('v')?.to_string())) }));
    }
    used.retain(|(n, _)| n != env!("CARGO_PKG_NAME"));
    let out: BTreeMap<_, _> = m["packages"].as_array().unwrap().iter().map(|p| ((s(p, "name").to_string(), s(p, "version").to_string()), p.clone())).filter(|(k, _)| used.contains(k)).collect();
    assert_eq!(out.len(), used.len());
    out
}

/// Os textos de licença que vêm na pasta do pacote (e na de fontes, no caso das embutidas).
fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = [dir.to_path_buf(), dir.join("fonts")].iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).map(|e| e.path()).filter(|p| {
        let n = p.file_name().unwrap().to_string_lossy().to_lowercase();
        let font = p.parent().is_some_and(|d| d.ends_with("fonts")) && n.ends_with(".txt");
        p.is_file() && (font || ["license", "licence", "copying", "notice", "unlicense", "copyright"].iter().any(|k| n.starts_with(k)))
    }).collect();
    v.sort();
    v.iter().map(|p| String::from_utf8_lossy(&std::fs::read(p).unwrap()).replace('\r', "").trim().to_string())
        // um texto curtinho é só o caminho de um atalho que se perdeu ao empacotar ("../LICENSE.MIT")
        .filter(|t| t.len() > 60).collect()
}

/// Sem arquivo no pacote: o texto padrão da licença, dizendo que é o padrão.
fn standard(p: &Value, apache: &str) -> String {
    let (license, authors) = (s(p, "license"), p["authors"].as_array().unwrap().iter().filter_map(Value::as_str).map(|a| a.split(" <").next().unwrap()).collect::<Vec<_>>().join(", "));
    let who = if authors.is_empty() { format!("the {} authors", s(p, "name")) } else { authors };
    let note = format!("This package declares \"{license}\" and brings no license file. Standard text:\n\n");
    if license.contains("MIT") {
        let mit = include_str!("../../LICENSE");
        let (head, tail) = mit.split_once("Copyright (c) 2026 Gabriel Luiz").unwrap();
        format!("{note}{head}Copyright (c) {who}{tail}")
    } else if license.contains("Apache-2.0") { format!("{note}{apache}") }
    else { format!("This package declares \"{license}\" and brings no license file.\n\nhttps://spdx.org/licenses/{license}.html") }
}

/// `syntaxes/02_Extra/Lean/outra-pasta/LICENSE` é da linguagem Lean.
fn grammar(path: &Path) -> String {
    let dir = path.components().filter_map(|c| c.as_os_str().to_str()).skip_while(|c| *c != "syntaxes").nth(2).unwrap_or("?");
    match dir { "vscode-wgsl" => "WGSL", "sublime-odin" => "Odin", "GDScript-sublime" => "GDScript", "SublimeEthereum" => "Ethereum", "typst-syntax-highlight" => "Typst", d => d }.replace('_', " ")
}

fn spdx(ty: two_face::acknowledgement::LicenseType) -> &'static str {
    use two_face::acknowledgement::LicenseType::*;
    match ty { Mit => "MIT", Apache2 => "Apache-2.0", Bsd2Clause | Bsd2ClauseFreeBsd => "BSD-2-Clause", Bsd3Clause => "BSD-3-Clause", Unlicense => "Unlicense", other => panic!("conferir a licença {other:?}") }
}

fn collect() -> Value {
    let all = packages();
    let dir = |p: &Value| Path::new(s(p, "manifest_path")).parent().unwrap().to_path_buf();
    let apache = all.values().filter(|p| s(p, "license") == "Apache-2.0").flat_map(|p| files(&dir(p))).find(|t| t.starts_with("Apache License")).expect("um texto da Apache");
    let mut texts: Vec<String> = Vec::new();
    let mut at = |t: String| -> usize { texts.iter().position(|x| *x == t).unwrap_or_else(|| { texts.push(t); texts.len() - 1 }) };
    let mut libs = Vec::new();
    for ((name, version), p) in &all {
        let mut found = files(&dir(p));
        if found.is_empty() { found.push(standard(p, &apache)); }
        let url = [s(p, "repository"), s(p, "homepage")].into_iter().find(|u| u.starts_with("https://")).map_or(format!("https://crates.io/crates/{name}"), str::to_string);
        libs.push(json!({ "name": name, "version": version, "license": s(p, "license"), "url": url, "texts": found.into_iter().map(&mut at).collect::<Vec<_>>() }));
    }
    let mut grammars: BTreeMap<String, (BTreeSet<&str>, Vec<usize>)> = BTreeMap::new();
    for l in two_face::acknowledgement::listing().for_syntaxes() {
        let g = grammars.entry(grammar(&l.rel_path)).or_default();
        g.0.insert(spdx(l.ty));
        g.1.push(at(l.text.trim().to_string()));
    }
    for (name, (ids, texts)) in grammars {
        libs.push(json!({ "name": format!("{name} (syntax colors)"), "version": "", "license": ids.into_iter().collect::<Vec<_>>().join(" AND "), "url": two_face::acknowledgement::url(), "texts": texts }));
    }
    libs.push(json!({ "name": "Devicon (language logos)", "version": "", "license": "MIT", "url": "https://github.com/devicons/devicon", "texts": [at(include_str!("../../extensions/icons/devicon-license.txt").trim().to_string())] }));
    libs.push(json!({ "name": "SQLite", "version": "", "license": "Public domain", "url": "https://sqlite.org/copyright.html", "texts": [at("SQLite is in the public domain.".into())] }));
    libs.sort_by_key(|l| (s(l, "name").to_lowercase(), s(l, "version").to_string()));
    json!({ "libs": libs, "texts": texts })
}

#[test]
#[ignore = "grava assets/licenses.json"]
fn write() {
    let v = collect();
    std::fs::write(FILE, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    println!("{} partes, {} textos", v["libs"].as_array().unwrap().len(), v["texts"].as_array().unwrap().len());
}

/// A lista tem que acompanhar as dependências: sem isto, uma nova entraria sem a licença dela.
#[test]
#[ignore = "precisa das dependências de todas as plataformas baixadas (cargo fetch)"]
fn the_list_is_up_to_date() {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    assert_eq!(v, collect(), "rode: cargo test licenses::collect_test::write -- --ignored");
}

#[test]
fn every_license_allows_what_ced_does() {
    let l = super::list();
    assert!(!l.libs.is_empty());
    let lock = include_str!("../../Cargo.lock");
    for x in &l.libs {
        assert!(!x.texts.is_empty() && x.texts.iter().all(|n| l.texts.get(*n).is_some_and(|t| t.len() > 20)), "{} {} sem texto", x.name, x.version);
        assert!(x.version.is_empty() || lock.contains(&format!("name = \"{}\"\nversion = \"{}\"", x.name, x.version)), "{} {} não é mais usada: gere a lista de novo", x.name, x.version);
        // "A OR B": basta uma servir; "A AND B": todas
        let ok = x.license.replace(['(', ')'], "").split(" AND ").all(|part| part.split(" OR ").flat_map(|p| p.split('/')).any(|id| {
            let id = id.trim().trim_end_matches(" WITH LLVM-exception");
            FINE.contains(&id) || ["Ubuntu-font-1.0", "Public domain"].contains(&id)
        }));
        assert!(ok, "{}: conferir a licença {}", x.name, x.license);
    }
    // toda dependência direta está lá
    let direct = include_str!("../../Cargo.toml").split("[dependencies]").nth(1).unwrap().split("\n[").next().unwrap();
    for name in direct.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(" = ")).map(|x| x.0) { assert!(l.libs.iter().any(|x| x.name == name), "falta {name}"); }
}

#[test]
fn a_grammar_is_named_after_its_language() {
    let of = |p: &str| grammar(Path::new(p));
    assert_eq!((of("syntaxes/02_Extra/Lean/outra/LICENSE"), of("syntaxes/02_Extra/PureScript/NOTICE"), of("a/syntaxes/02_Extra/Org_mode/LICENSE")), ("Lean".into(), "PureScript".into(), "Org mode".into()));
}
