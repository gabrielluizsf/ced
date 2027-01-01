//! Extensão Git: antes e depois de um arquivo, com o leitor de diff sozinho e com repositórios de verdade.

use super::host_tests::{git, repo, Driver};
use super::*;
use serde_json::{json, Value};
use std::path::Path;

/// Roda o leitor de diff da extensão sobre um texto.
fn parse(out: &str) -> Value {
    let mut h = ExtHost::new();
    let m = r#"{"id":"d","name":"D","permissions":{},"modifies":["x"]}"#;
    h.add(manifest::parse(m).unwrap(), include_str!("../../extensions/git/diff.ts"), Default::default(), false, None, None);
    let code = format!("JSON.stringify(parseDiff({}))", serde_json::to_string(out).unwrap());
    serde_json::from_str(&call_str(h.ctx_of("d").unwrap(), &code).unwrap()).unwrap()
}

/// «tipo antigo novo texto» de cada linha.
fn lines(v: &Value) -> Vec<String> {
    v["lines"].as_array().unwrap().iter().map(|l| format!("{} {} {} {}", l["k"].as_str().unwrap(), l["a"], l["b"], l["text"].as_str().unwrap())).collect()
}

const HEADER: &str = "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n";

#[test]
fn modified_lines_keep_their_numbers_and_unchanged_stretches_are_counted() {
    let v = parse(&format!("{HEADER}@@ -10,3 +10,3 @@ fn f() {{\n um\n--- velho\n+++ novo\n\n@@ -40 +40,2 @@\n x\n+y\n"));
    assert_eq!(lines(&v), ["gap 0 0 9", "  10 10 um", "- 11 0 -- velho", "+ 0 11 ++ novo", "  12 12 ", "gap 0 0 27", "  40 40 x", "+ 0 41 y"]);
    assert_eq!((&v["added"], &v["removed"], &v["cut"]), (&json!(2), &json!(1), &json!(false)));
}

#[test]
fn added_deleted_renamed_binary_and_missing_newline() {
    let v = parse("diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+a\r\n+b\n\\ No newline at end of file\n");
    assert_eq!(lines(&v), ["+ 0 1 a", "+ 0 2 b"]);
    assert_eq!((&v["noEolNew"], &v["noEolOld"]), (&json!(true), &json!(false)));
    let v = parse("diff --git a/n b/n\ndeleted file mode 100644\n--- a/n\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-a\n-b\n");
    assert_eq!(lines(&v), ["- 1 0 a", "- 2 0 b"]);
    let v = parse("diff --git a/um nome b/outro *\nsimilarity index 100%\nrename from um nome\nrename to outro *\n");
    assert_eq!((&v["renamed"], lines(&v).len()), (&json!(true), 0));
    let v = parse("diff --git a/i.png b/i.png\nindex 1..2 100644\nBinary files a/i.png and b/i.png differ\n");
    assert_eq!((&v["binary"], lines(&v).len()), (&json!(true), 0));
}

#[test]
fn large_and_truncated_output_is_cut_and_said_so() {
    let v = parse(&format!("{HEADER}@@ -0,0 +1,5000 @@\n{}", "+a\n".repeat(5000)));
    assert_eq!((lines(&v).len(), &v["added"], &v["cut"]), (3000, &json!(5000), &json!(true)));
    let v = parse(&format!("{HEADER}@@ -1,2 +1,2 @@\n-a\n+b\n me"));
    assert_eq!((lines(&v).len(), &v["cut"]), (2, &json!(true)));
    let v = parse(&format!("{HEADER}@@ -0,0 +1 @@\n+{}\n", "z".repeat(9000)));
    assert_eq!(v["lines"][0]["text"].as_str().unwrap().chars().count(), 501);
}

fn find<'a>(v: &'a Value, t: &str, out: &mut Vec<&'a Value>) {
    if v["t"] == t { out.push(v); }
    if let Some(c) = v["children"].as_array() { for k in c { find(k, t, out); } }
}

fn nodes(g: &mut Driver, t: &str) -> Vec<Value> {
    let tree = g.tree();
    let mut out = vec![];
    find(&tree, t, &mut out);
    out.into_iter().cloned().collect()
}

/// «tipo esquerda|direita» das linhas da comparação aberta.
fn rows(g: &mut Driver) -> Vec<String> {
    let d = nodes(g, "diff");
    assert_eq!(d.len(), 1, "{}", g.text());
    d[0]["rows"].as_array().unwrap().iter().map(|r| format!("{} {}|{}", r["k"].as_str().unwrap(), r["l"].as_str().unwrap_or(""), r["r"].as_str().unwrap_or(""))).collect()
}

fn open(g: &mut Driver, path: &str, side: &str) { g.act("compare", json!({"path": path, "side": side})); }

fn write(d: &Path, f: &str, text: &[u8]) { std::fs::write(d.join(f), text).unwrap(); }

#[test]
fn compares_index_with_disk_and_head_with_index() {
    let d = repo("diff-sides");
    write(&d, "a.txt", b"dois\n");
    git(&d, &["add", "a.txt"]);
    write(&d, "a.txt", "três\nquatro\n".as_bytes());
    write(&d, "novo [1] é.txt", b"n\n");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    // o clique na linha do arquivo é o que abre a comparação
    let item = nodes_deep(&g.tree()).into_iter().find(|i| i["title"] == "a.txt").unwrap();
    assert_eq!(item["action"], "compare");

    open(&mut g, "a.txt", "changes");
    assert_eq!(rows(&mut g), ["chg dois|três", "add |quatro"]);
    open(&mut g, "a.txt", "staged");
    assert_eq!(rows(&mut g), ["chg um|dois"]);
    let view = nodes(&mut g, "diff").remove(0);
    assert_eq!((&view["split"], &view["headers"]), (&json!(true), &json!(["Before", "After"])), "lado a lado é o padrão");
    g.act("compareMode", Value::Null);
    assert_eq!(rows(&mut g), ["del um|", "add dois|"]);
    g.act("compareMode", Value::Null);
    open(&mut g, "novo [1] é.txt", "changes");
    assert_eq!(rows(&mut g), ["add |n"]);
    assert!(g.text().contains("+1"), "{}", g.text());

    // a atualização acompanha o disco e fecha quando não sobra alteração
    open(&mut g, "a.txt", "changes");
    write(&d, "a.txt", b"cinco\n");
    g.tick();
    assert_eq!(rows(&mut g), ["chg dois|cinco"]);
    write(&d, "a.txt", b"dois\n");
    g.tick();
    assert!(nodes(&mut g, "diff").is_empty() && !nodes(&mut g, "tabs").is_empty(), "voltou para a lista");
    std::fs::remove_dir_all(d).unwrap();
}

/// Todos os `item`, inclusive os de dentro das seções.
fn nodes_deep(v: &Value) -> Vec<Value> {
    let mut out = vec![];
    find(v, "item", &mut out);
    out.into_iter().cloned().collect()
}

#[test]
fn deleted_renamed_and_binary_files() {
    let d = repo("diff-kinds");
    write(&d, "b.bin", b"\0\x01");
    write(&d, "velho nome.txt", b"1\n2\n3\n4\n5\n");
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "mais"]);
    std::fs::remove_file(d.join("a.txt")).unwrap();
    write(&d, "b.bin", b"\0\x02");
    git(&d, &["mv", "velho nome.txt", "novo nome.txt"]);
    write(&d, "novo nome.txt", b"1\n2\n3\n4\nfim\n");
    git(&d, &["add", "novo nome.txt"]);
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();

    open(&mut g, "a.txt", "changes");
    assert_eq!(rows(&mut g), ["del um|"]);
    open(&mut g, "b.bin", "changes");
    assert!(nodes(&mut g, "diff").is_empty() && g.text().contains("Binary file"), "{}", g.text());
    open(&mut g, "novo nome.txt", "staged");
    assert!(g.text().contains("velho nome.txt"), "{}", g.text());
    assert_eq!(rows(&mut g).last().unwrap(), "chg 5|fim");
    g.act("closeCompare", Value::Null);
    assert!(!nodes(&mut g, "tabs").is_empty());
    std::fs::remove_dir_all(d).unwrap();
}
