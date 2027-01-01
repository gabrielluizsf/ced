//! Descoberta das suítes de teste de um projeto, sem precisar abrir arquivos:
//! olha a raiz e as subpastas diretas procurando marcadores (Cargo.toml, go.mod, package.json…).
//! Cada linguagem com testes vira uma suíte; o app roda todas, cada uma no seu terminal.

use crate::lang::{quote, Flavor};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Suite {
    pub lang: &'static str,
    /// Pasta onde o comando roda.
    pub dir: String,
    pub cmd: String,
}

impl Suite {
    /// Rótulo curto para o terminal: "Rust" na raiz, "Python (api)" numa subpasta.
    pub fn label(&self, root: &str) -> String {
        let rel = crate::platform::rel_to(&self.dir, root);
        if rel.is_empty() || rel == "." { self.lang.to_string() } else { format!("{} ({})", self.lang, rel) }
    }
}

fn cd(f: Flavor, dir: &str) -> String {
    match f { Flavor::Sh => format!("cd {}", crate::lang::sh_quote(dir)), Flavor::Cmd => format!("cd /d {}", quote(f, dir)) }
}

fn has(dir: &Path, name: &str) -> bool { dir.join(name).exists() }

fn read(dir: &Path, name: &str) -> String { std::fs::read_to_string(dir.join(name)).unwrap_or_default() }

fn has_py_tests(dir: &Path) -> bool {
    let tests = dir.join("tests");
    let in_tests = std::fs::read_dir(&tests).map(|r| r.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        n.starts_with("test") && n.ends_with(".py") || n.ends_with("_test.py")
    })).unwrap_or(false);
    in_tests || std::fs::read_dir(dir).map(|r| r.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        (n.starts_with("test_") && n.ends_with(".py")) || n.ends_with("_test.py")
    })).unwrap_or(false)
}

fn node_has_test_script(dir: &Path) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&read(dir, "package.json")) else { return false };
    match v.pointer("/scripts/test").and_then(|s| s.as_str()) {
        Some(s) => !s.contains("no test specified"),
        None => false,
    }
}

/// Suítes de uma única pasta (uma por linguagem encontrada).
fn in_dir(f: Flavor, dir: &Path) -> Vec<Suite> {
    let d = dir.to_string_lossy().to_string();
    let go = cd(f, &d);
    let mut v = Vec::new();
    let add = |v: &mut Vec<Suite>, lang: &'static str, tail: String| v.push(Suite { lang, dir: d.clone(), cmd: format!("{go} && {tail}") });
    if has(dir, "Cargo.toml") { add(&mut v, "Rust", "cargo test".into()); }
    if has(dir, "go.mod") { add(&mut v, "Go", "go test -v ./...".into()); }
    if has(dir, "package.json") && node_has_test_script(dir) { add(&mut v, "Node", "npm test".into()); }
    if has(dir, "pom.xml") { add(&mut v, "Java", "mvn test".into()); }
    else if has(dir, "build.gradle") || has(dir, "build.gradle.kts") { add(&mut v, "Java", "gradle test".into()); }
    if has(dir, "build.zig") { add(&mut v, "Zig", "zig build test".into()); }
    // ao lado de outra linguagem, o Makefile costuma só chamar os testes dela: rodariam duas vezes
    if v.is_empty() && has(dir, "Makefile") && read(dir, "Makefile").lines().any(|l| l.starts_with("test:")) { add(&mut v, "C/C++", "make test".into()); }
    if has_py_tests(dir) {
        let py = match f { Flavor::Sh => "python3", Flavor::Cmd => "python" };
        let has_init = dir.join("tests").join("__init__.py").exists();
        let tail = if dir.join("tests").is_dir() && !has_init {
            match f {
                Flavor::Sh => format!("PYTHONPATH=. {py} -m unittest discover -v -s tests"),
                Flavor::Cmd => format!("set PYTHONPATH=. && {py} -m unittest discover -v -s tests"),
            }
        } else { format!("{py} -m unittest discover -v") };
        add(&mut v, "Python", tail);
    }
    v
}

const SKIP: &[&str] = &["node_modules", "target", "vendor", "dist", "build", "venv", ".venv", "__pycache__", "tests", "test"];

/// Raiz + subpastas diretas (monorepos). A raiz vem primeiro.
pub fn discover(f: Flavor, root: &str) -> Vec<Suite> {
    let rootp = Path::new(root);
    let mut out = in_dir(f, rootp);
    let mut subs: Vec<_> = std::fs::read_dir(rootp).map(|r| r.flatten().collect()).unwrap_or_default();
    subs.sort_by_key(|e| e.file_name());
    for e in subs {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || SKIP.contains(&name.as_str()) || !e.path().is_dir() { continue; }
        out.extend(in_dir(f, &e.path()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const SH: Flavor = Flavor::Sh;

    fn tmp(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ced-suites-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn w(d: &Path, rel: &str, s: &str) {
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn empty_project_has_no_suites() {
        let d = tmp("empty");
        assert!(discover(SH, d.to_str().unwrap()).is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn rust_and_python_give_two_suites() {
        let d = tmp("poly");
        w(&d, "Cargo.toml", "[package]\nname=\"x\"\n");
        w(&d, "tests/test_a.py", "import unittest\n");
        let s = discover(SH, d.to_str().unwrap());
        assert_eq!(s.iter().map(|s| s.lang).collect::<Vec<_>>(), ["Rust", "Python"]);
        assert!(s[0].cmd.ends_with("&& cargo test"));
        assert!(s[1].cmd.contains("PYTHONPATH=. python3 -m unittest discover -v -s tests"), "{}", s[1].cmd);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn monorepo_subfolders_and_skips() {
        let d = tmp("mono");
        w(&d, "api/go.mod", "module x\n");
        w(&d, "web/package.json", r#"{"scripts":{"test":"vitest"}}"#);
        w(&d, "node_modules/p/Cargo.toml", "");
        w(&d, ".hidden/Cargo.toml", "");
        let root = d.to_str().unwrap();
        let s = discover(SH, root);
        assert_eq!(s.iter().map(|s| s.lang).collect::<Vec<_>>(), ["Go", "Node"]);
        assert_eq!(s[0].label(root), "Go (api)");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn node_without_real_test_script_is_ignored() {
        let d = tmp("node");
        w(&d, "package.json", r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#);
        assert!(discover(SH, d.to_str().unwrap()).is_empty());
        w(&d, "Makefile", "all:\n\ttrue\ntest:\n\ttrue\n");
        let s = discover(SH, d.to_str().unwrap());
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].lang, "C/C++");
        w(&d, "Cargo.toml", "");
        let s = discover(SH, d.to_str().unwrap());
        assert_eq!(s.iter().map(|s| s.lang).collect::<Vec<_>>(), ["Rust"], "o Makefile rodaria os mesmos testes de novo");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn windows_flavor_uses_cd_d_and_set() {
        let d = tmp("win");
        w(&d, "Cargo.toml", "");
        w(&d, "tests/test_a.py", "");
        let s = discover(Flavor::Cmd, d.to_str().unwrap());
        assert!(s[0].cmd.starts_with("cd /d \""), "{}", s[0].cmd);
        assert!(s[1].cmd.contains("set PYTHONPATH=. && python -m unittest"), "{}", s[1].cmd);
        std::fs::remove_dir_all(d).unwrap();
    }
}
