//! Busca rápida no projeto: por nome de arquivo e por conteúdo.
//! Ignora: pastas ocultas, node_modules, target, build, dist, zig-out, __pycache__; binários e arquivos > 1 MB.
use crate::encoding::{self, Kind};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_FILES: usize = 20_000;
const MAX_FILE_SIZE: u64 = 1024 * 1024;
const PER_FILE_MAX: usize = 5;
pub const BATCH: usize = 25;

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Caminho absoluto.
    pub path: String,
    /// Relativo à raiz.
    pub rel: String,
    /// 1-based; 0 = acerto por nome de arquivo.
    pub line: usize,
    /// Posição e tamanho do trecho (em caracteres).
    pub col: usize,
    pub mlen: usize,
    /// Linha recortada ao redor do acerto; `snip_match` é o intervalo (em caracteres) a destacar.
    pub snippet: String,
    pub snip_match: (usize, usize),
    pub by_name: bool,
}

fn ignored_dir(n: &str) -> bool {
    n.starts_with('.') || matches!(n, "node_modules" | "target" | "build" | "dist" | "zig-out" | "__pycache__")
}

fn walk(dir: &Path, files: &mut Vec<String>, alive: &dyn Fn() -> bool) {
    if !alive() || files.len() >= MAX_FILES { return; }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    for name in names {
        if !alive() || files.len() >= MAX_FILES { return; }
        let p = dir.join(&name);
        let Ok(md) = fs::symlink_metadata(&p) else { continue };
        if md.file_type().is_symlink() { if p.is_dir() { continue; } }
        if p.is_dir() { if !ignored_dir(&name) { walk(&p, files, alive); } }
        else if p.is_file() { files.push(p.to_string_lossy().into_owned()); }
    }
}

fn snippet(line: &str, col: usize, qlen: usize) -> (String, (usize, usize)) {
    let chars: Vec<char> = line.chars().collect();
    let mut start = 0;
    while start < col && matches!(chars[start], ' ' | '\t') { start += 1; }
    let mut pre = "";
    if col - start > 30 { start = col - 30; pre = "…"; }
    let mut end = chars.len();
    let mut suf = "";
    if end > col + qlen + 70 { end = col + qlen + 70; suf = "…"; }
    let body: String = chars[start..end].iter().collect();
    let off = pre.chars().count() + (col - start);
    (format!("{pre}{body}{suf}"), (off, off + qlen))
}

fn scan_content(path: &str, root: &str, q: &str, out: &mut Vec<Hit>, max_hits: usize) {
    let Ok(md) = fs::metadata(path) else { return };
    if md.len() > MAX_FILE_SIZE || md.len() == 0 { return; }
    let Ok(bytes) = fs::read(path) else { return };
    let nul = bytes[..bytes.len().min(8000)].contains(&0);
    let (text, enc) = encoding::decode(bytes);
    if enc.kind == Kind::Bytes || (nul && enc.kind == Kind::Utf8) { return; }
    let ql = q.chars().count();
    let mut found = 0;
    for (i, line) in text.lines().enumerate() {
        if found >= PER_FILE_MAX || out.len() >= max_hits { break; }
        let low = line.to_lowercase();
        if let Some(b) = low.find(q) {
            let col = low[..b].chars().count();
            if col + ql > line.chars().count() { continue; } // minúsculas que mudam de tamanho: ignora
            let (snip, m) = snippet(line, col, ql);
            out.push(Hit { path: path.to_string(), rel: rel(path, root), line: i + 1, col, mlen: ql, snippet: snip, snip_match: m, by_name: false });
            found += 1;
        }
    }
}

fn rel(path: &str, root: &str) -> String { crate::platform::rel_to(path, root) }

/// Síncrono (rode numa thread). Acertos por nome (só o nome do arquivo) vêm antes dos de conteúdo.
/// Consulta vazia lista todos os arquivos. `emit` recebe lotes; devolver `false` cancela.
/// `cancel` aborta a busca (consultado a cada arquivo).
pub fn run(root: &str, query: &str, max_hits: usize, cancel: &AtomicBool, emit: &mut dyn FnMut(Vec<Hit>) -> bool) {
    let q = query.to_lowercase();
    let alive = || !cancel.load(Ordering::Relaxed);
    let mut files = Vec::new();
    walk(Path::new(root), &mut files, &alive);

    let mut pending: Vec<Hit> = Vec::new();
    let mut total = 0usize;
    let mut stop = false;
    macro_rules! flush { () => { if !pending.is_empty() { total += pending.len(); if !emit(std::mem::take(&mut pending)) { stop = true; } } }; }

    for f in &files {
        if stop || !alive() || total + pending.len() >= max_hits { break; }
        let r = rel(f, root);
        let base = r.rsplit('/').next().unwrap_or(&r).to_string();
        let base = base.as_str();
        if q.is_empty() || base.to_lowercase().contains(&q) {
            pending.push(Hit { path: f.clone(), rel: r.clone(), line: 0, col: 0, mlen: 0, snippet: String::new(), snip_match: (0, 0), by_name: true });
            if pending.len() >= BATCH { flush!(); }
        }
    }
    if !q.is_empty() {
        for f in &files {
            if stop || !alive() || total + pending.len() >= max_hits { break; }
            let mut hits = Vec::new();
            scan_content(f, root, &q, &mut hits, max_hits.saturating_sub(total + pending.len()));
            pending.extend(hits);
            if pending.len() >= BATCH { flush!(); }
        }
    }
    if !stop { flush!(); }
    let _ = (stop, total);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma pasta por teste: eles rodam ao mesmo tempo.
    fn proj() -> std::path::PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("ced-search-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&d);
        for (p, c) in [
            ("main.c", "int main() {\n  return Hello();\n}\n"),
            ("src/hello.c", "void x(){}\n"),
            ("src/util.h", "// nada\n"),
            ("node_modules/pkg/hello.js", "hello\n"),
            ("target/out.txt", "hello\n"),
            (".git/config", "hello\n"),
            ("notas.txt", "um hello aqui\nHELLO de novo\n"),
        ] {
            let f = d.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, c).unwrap();
        }
        fs::write(d.join("bin.dat"), b"hello\0\0\0").unwrap();
        d
    }

    fn collect(root: &str, q: &str, max: usize) -> Vec<Hit> {
        let mut all = Vec::new();
        run(root, q, max, &AtomicBool::new(false), &mut |b| { all.extend(b); true });
        all
    }

    #[test]
    fn name_hits_come_first_and_skip_ignored() {
        let d = proj();
        let r = d.to_str().unwrap();
        let h = collect(r, "hello", 100);
        assert!(h[0].by_name && h[0].rel == "src/hello.c");
        let idx_content = h.iter().position(|x| !x.by_name).unwrap();
        assert!(h[..idx_content].iter().all(|x| x.by_name));
        assert!(!h.iter().any(|x| x.rel.contains("node_modules") || x.rel.starts_with("target") || x.rel.starts_with(".git")));
        assert!(!h.iter().any(|x| x.rel == "bin.dat"), "binário não entra");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn content_hits_have_line_and_col() {
        let d = proj();
        let h = collect(d.to_str().unwrap(), "hello", 100);
        let c: Vec<_> = h.iter().filter(|x| !x.by_name && x.rel == "main.c").collect();
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].line, c[0].col, c[0].mlen), (2, 9, 5));
        let n: Vec<_> = h.iter().filter(|x| x.rel == "notas.txt").collect();
        assert_eq!(n.len(), 2, "case-insensitive, uma por linha");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn empty_query_lists_files_and_cap_works() {
        let d = proj();
        let r = d.to_str().unwrap();
        let all = collect(r, "", 100);
        assert!(all.iter().all(|h| h.by_name));
        assert!(all.iter().any(|h| h.rel == "main.c") && all.iter().any(|h| h.rel == "bin.dat"));
        assert_eq!(collect(r, "", 3).len(), 3);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cancel_and_emit_false_stop() {
        let d = proj();
        let r = d.to_str().unwrap();
        let mut n = 0;
        run(r, "", 100, &AtomicBool::new(true), &mut |b| { n += b.len(); true });
        assert_eq!(n, 0);
        let mut calls = 0;
        run(r, "", 100, &AtomicBool::new(false), &mut |_| { calls += 1; false });
        assert_eq!(calls, 1);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn snippet_trims_context() {
        let line = format!("{}ALVO{}", "a".repeat(50), "b".repeat(100));
        let (s, (a, b)) = snippet(&line, 50, 4);
        assert!(s.starts_with('…') && s.ends_with('…'));
        assert_eq!(s.chars().skip(a).take(b - a).collect::<String>(), "ALVO");
        let (s, (a, b)) = snippet("    x = foo();", 8, 3);
        assert_eq!(s, "x = foo();");
        assert_eq!(s.chars().skip(a).take(b - a).collect::<String>(), "foo");
    }
}
