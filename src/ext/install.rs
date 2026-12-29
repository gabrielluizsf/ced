//! Instalar uma extensão a partir do link de um repositório (GitHub, GitLab, Codeberg, Bitbucket).
//! Fluxo seguro: baixa o arquivo .zip do repositório **para a memória**, valida tudo (caminhos, tamanhos,
//! `extension.json`) e só devolve um `Package`. Nada é gravado até o usuário aceitar as permissões.

use super::manifest::{self, Manifest};
use super::registry::{Grant, Registry};
use crate::i18n::{tr, tr_args};
use std::io::{Cursor, Read};
use std::path::Path;

const MAX_ZIP: u64 = 8 * 1024 * 1024;
const MAX_FILE: u64 = 1024 * 1024;
const MAX_TOTAL: u64 = 5 * 1024 * 1024;
const MAX_ENTRIES: usize = 2000;
const ALLOWED_EXT: &[&str] = &["ts", "js", "json", "svg", "md", "txt"];

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// Link do repositório normalizado (é o que fica gravado como origem).
    pub repo: String,
    pub host: String,
    pub archive: String,
    /// Pasta dentro do repositório onde está o `extension.json` (link `/tree/ramo/pasta`).
    pub subdir: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: Manifest,
    pub source: String,
    /// Arquivos que serão gravados (só a raiz da extensão, só tipos de texto conhecidos).
    pub files: Vec<(String, String)>,
    pub ignored: usize,
}

const HOSTS: &[&str] = &["github.com", "gitlab.com", "codeberg.org", "bitbucket.org"];

fn clean(seg: &str) -> bool { !seg.is_empty() && seg != "." && seg != ".." && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b)) }

pub fn parse_link(link: &str) -> Result<Source, String> {
    let link = link.trim();
    let rest = link.strip_prefix("https://").ok_or_else(|| tr("use an https:// repository link (github.com, gitlab.com, codeberg.org or bitbucket.org)"))?;
    let rest = rest.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let mut parts = rest.split('/');
    let host = parts.next().unwrap_or("").to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    if !HOSTS.contains(&host.as_str()) { return Err(tr_args("unsupported host: «{host}». Supported: {list}", &[("host", &host), ("list", &HOSTS.join(", "))])); }
    let segs: Vec<&str> = parts.collect();
    if segs.iter().any(|s| !clean(s)) { return Err(tr("the link has invalid characters").into()); }

    // separa "dono/repo" do resto (/tree/ramo/pasta, /-/tree/..., /src/branch/...)
    let marker = segs.iter().position(|s| *s == "tree" || *s == "-" || *s == "src").unwrap_or(segs.len());
    let mut path: Vec<&str> = segs[..marker].to_vec();
    if path.len() < 2 { return Err(tr("the link must point to a repository (owner/repo)").into()); }
    if host != "gitlab.com" && path.len() != 2 { return Err(tr("the link must be owner/repo").into()); }
    if let Some(last) = path.last_mut() { *last = last.strip_suffix(".git").unwrap_or(last); }

    let tail: Vec<&str> = segs[marker..].iter().copied().filter(|s| *s != "-").collect();
    let (reference, sub): (Option<&str>, Vec<&str>) = match tail.as_slice() {
        ["tree", r, rest @ ..] => (Some(*r), rest.to_vec()),
        ["src", "branch", r, rest @ ..] => (Some(*r), rest.to_vec()),
        [] => (None, vec![]),
        _ => return Err(tr("link not recognized: use the repository address or a folder address (…/tree/branch/folder)").into()),
    };
    let r = reference.unwrap_or("HEAD");
    let repo_path = path.join("/");
    let name = path.last().copied().unwrap_or("repo");
    let archive = match host.as_str() {
        "github.com" => format!("https://github.com/{repo_path}/archive/{r}.zip"),
        "gitlab.com" => format!("https://gitlab.com/{repo_path}/-/archive/{r}/{name}-{r}.zip"),
        "codeberg.org" => format!("https://codeberg.org/{repo_path}/archive/{r}.zip"),
        _ => format!("https://bitbucket.org/{repo_path}/get/{r}.zip"),
    };
    Ok(Source { repo: format!("https://{host}/{repo_path}"), host, archive, subdir: if sub.is_empty() { None } else { Some(sub.join("/")) } })
}

fn ensure_tls() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    #[allow(deprecated)]
    ONCE.call_once(|| { let _ = rustls::crypto::ring::default_provider().install_default(); });
}

/// Só https, também depois de redirecionamentos.
pub(super) fn agent() -> ureq::Agent {
    ensure_tls();
    ureq::Agent::config_builder().https_only(true).timeout_global(Some(std::time::Duration::from_secs(60))).max_redirects(5).build().into()
}

/// Baixa o .zip, até o limite de tamanho.
pub fn download(src: &Source) -> Result<Vec<u8>, String> {
    let mut resp = agent().get(&src.archive).header("User-Agent", "ced-extension-installer").call()
        .map_err(|e| tr_args("could not download {url}: {e}", &[("url", &src.archive), ("e", &e)]))?;
    resp.body_mut().with_config().limit(MAX_ZIP).read_to_vec().map_err(|e| tr_args("download failed or exceeded 8 MiB: {e}", &[("e", &e)]))
}

fn safe_components(name: &str) -> Option<Vec<String>> {
    if name.contains('\\') || name.starts_with('/') || name.contains('\0') { return None; }
    let mut v = Vec::new();
    for c in name.split('/') {
        if c == ".." || c == "." { return None; }
        if !c.is_empty() { v.push(c.to_string()); }
    }
    Some(v)
}

/// Valida o .zip e monta o pacote. Rejeita caminhos perigosos (zip-slip), links simbólicos e arquivos grandes demais.
pub fn package_from_zip(bytes: &[u8], subdir: Option<&str>, source: &str) -> Result<Package, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| tr_args("the downloaded file is not a valid .zip: {e}", &[("e", &e)]))?;
    if zip.len() > MAX_ENTRIES { return Err(tr_args("the repository has too many files (>{max})", &[("max", &MAX_ENTRIES)])); }

    // 1) lista (caminho, índice), validando cada nome
    let mut entries: Vec<(Vec<String>, usize)> = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|e| e.to_string())?;
        let raw = String::from_utf8_lossy(f.name_raw()).into_owned();
        let comps = safe_components(&raw).ok_or_else(|| tr_args("dangerous path in the archive: «{path}»", &[("path", &raw)]))?;
        if f.is_dir() || comps.is_empty() { continue; }
        if f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) { return Err(tr_args("the archive contains a symbolic link («{path}»)", &[("path", &raw)])); }
        entries.push((comps, i));
    }
    // 2) o zip de repositório vem dentro de uma pasta única ("repo-ramo/"): tira esse prefixo
    let strip = !entries.is_empty() && entries.iter().all(|(c, _)| c.len() > 1 && c[0] == entries[0].0[0]);
    let base: Vec<String> = subdir.map(|s| s.split('/').map(str::to_string).collect()).unwrap_or_default();
    let mut files: Vec<(String, usize)> = Vec::new();
    let mut ignored = 0usize;
    for (c, i) in &entries {
        let rel: &[String] = if strip { &c[1..] } else { &c[..] };
        if rel.len() <= base.len() || rel[..base.len()] != base[..] { continue; }
        let rel = &rel[base.len()..];
        let name = &rel[0];
        let ext_ok = Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| ALLOWED_EXT.contains(&e.to_ascii_lowercase().as_str()));
        // no Windows, "C:x.md" sairia da pasta da extensão
        if rel.len() == 1 && ext_ok && !name.contains(':') { files.push((name.clone(), *i)); } else { ignored += 1; }
    }
    // 3) lê os arquivos aceitos com limites
    let mut total = 0u64;
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, i) in files {
        let f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.size() > MAX_FILE { return Err(tr_args("«{name}» is larger than 1 MiB", &[("name", &name)])); }
        let mut buf = Vec::new();
        f.take(MAX_FILE + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if buf.len() as u64 > MAX_FILE { return Err(tr_args("«{name}» is larger than 1 MiB", &[("name", &name)])); }
        total += buf.len() as u64;
        if total > MAX_TOTAL { return Err(tr("the extension is larger than 5 MiB").into()); }
        out.push((name.clone(), String::from_utf8(buf).map_err(|_| tr_args("«{name}» is not UTF-8 text", &[("name", &name)]))?));
    }
    finish(out, ignored, source)
}

/// O mesmo, a partir de uma pasta deste computador (quem está escrevendo a extensão).
pub fn package_from_dir(dir: &Path) -> Result<Package, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", dir.display());
    let (mut out, mut ignored, mut total) = (Vec::new(), 0, 0);
    for (n, e) in std::fs::read_dir(dir).map_err(fail)?.enumerate() {
        if n >= MAX_ENTRIES { return Err(tr_args("the repository has too many files (>{max})", &[("max", &MAX_ENTRIES)])); }
        let e = e.map_err(fail)?;
        let name = e.file_name().to_string_lossy().into_owned();
        let known = Path::new(&name).extension().and_then(|x| x.to_str()).is_some_and(|x| ALLOWED_EXT.contains(&x.to_ascii_lowercase().as_str()));
        // `file_type` não segue atalhos: um que aponte para fora da pasta não entra
        if !known || !e.file_type().map_err(fail)?.is_file() { ignored += 1; continue; }
        let mut buf = Vec::new();
        std::fs::File::open(e.path()).map_err(fail)?.take(MAX_FILE + 1).read_to_end(&mut buf).map_err(fail)?;
        if buf.len() as u64 > MAX_FILE { return Err(tr_args("«{name}» is larger than 1 MiB", &[("name", &name)])); }
        total += buf.len() as u64;
        if total > MAX_TOTAL { return Err(tr("the extension is larger than 5 MiB").into()); }
        out.push((name.clone(), String::from_utf8(buf).map_err(|_| tr_args("«{name}» is not UTF-8 text", &[("name", &name)]))?));
    }
    finish(out, ignored, &dir.to_string_lossy())
}

fn finish(mut out: Vec<(String, String)>, ignored: usize, source: &str) -> Result<Package, String> {
    let mj = out.iter().find(|(n, _)| n == "extension.json").ok_or_else(|| tr("extension.json not found at the repository root (or in the linked folder)"))?;
    let m = manifest::parse(&mj.1)?;
    if !m.main.is_empty() && !out.iter().any(|(n, _)| *n == m.main) { return Err(tr_args("the main file «{name}» is not in the repository", &[("name", &m.main)])); }
    // só guarda o essencial: manifesto, código, ícone e textos de documentação
    out.retain(|(n, _)| n == "extension.json" || *n == m.main || Some(n) == m.icon.as_ref() || n.ends_with(".md") || n.ends_with(".txt"));
    Ok(Package { manifest: m, source: source.to_string(), files: out, ignored })
}

pub fn fetch(link: &str) -> Result<Package, String> {
    let src = parse_link(link)?;
    let bytes = download(&src)?;
    package_from_zip(&bytes, src.subdir.as_deref(), &src.repo)
}

/// Grava a extensão (só depois do "aceitar") e registra o consentimento. Troca a pasta antiga por rename.
pub fn commit(pkg: &Package, reg: &mut Registry, ext_dir: &Path) -> std::io::Result<()> {
    let id = &pkg.manifest.id;
    crate::fsops::ensure_dir(ext_dir)?;
    let staging = ext_dir.join(format!(".new-{id}"));
    if staging.exists() { crate::fsops::remove_all(&staging)?; }
    crate::fsops::ensure_dir(&staging)?;
    for (n, text) in &pkg.files { crate::fsops::write_text(&staging.join(n), text)?; }
    let dest = ext_dir.join(id);
    if dest.exists() { crate::fsops::remove_all(&dest)?; }
    crate::fsops::rename(&staging, &dest)?;
    reg.set(id, Grant { perms: pkg.manifest.permissions.key(), source: pkg.source.clone(), version: pkg.manifest.version.clone() })
}

pub fn uninstall(id: &str, reg: &mut Registry, ext_dir: &Path) -> std::io::Result<()> {
    if id.is_empty() || id.contains(['/', '\\', '.']) { return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, tr("invalid id"))); }
    let dest = ext_dir.join(id);
    if dest.exists() { crate::fsops::remove_all(&dest)?; }
    reg.remove(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        for (n, c) in files { w.start_file(*n, o).unwrap(); w.write_all(c.as_bytes()).unwrap(); }
        w.finish().unwrap().into_inner()
    }
    const MJ: &str = r#"{"id":"demo","name":"Demo","version":"1.2.0","permissions":{"exec":["git"],"workspace":"read","ui":["panel"]},"modifies":["Botão Demo"]}"#;

    #[test]
    fn parses_links_of_each_host() {
        let g = parse_link("https://github.com/ana/ced-git").unwrap();
        assert_eq!(g.archive, "https://github.com/ana/ced-git/archive/HEAD.zip");
        assert_eq!(parse_link("https://github.com/ana/ced-git.git/").unwrap().repo, "https://github.com/ana/ced-git");
        let t = parse_link("https://github.com/ana/mono/tree/dev/exts/git").unwrap();
        assert_eq!((t.archive.as_str(), t.subdir.as_deref()), ("https://github.com/ana/mono/archive/dev.zip", Some("exts/git")));
        let l = parse_link("https://gitlab.com/grupo/sub/repo").unwrap();
        assert_eq!(l.archive, "https://gitlab.com/grupo/sub/repo/-/archive/HEAD/repo-HEAD.zip");
        assert_eq!(parse_link("https://gitlab.com/a/b/-/tree/main/x").unwrap().subdir.as_deref(), Some("x"));
        assert_eq!(parse_link("https://codeberg.org/a/b").unwrap().archive, "https://codeberg.org/a/b/archive/HEAD.zip");
        assert_eq!(parse_link("https://bitbucket.org/a/b").unwrap().archive, "https://bitbucket.org/a/b/get/HEAD.zip");
    }

    #[test]
    fn rejects_bad_links() {
        for l in ["http://github.com/a/b", "https://evil.com/a/b", "https://github.com/a", "https://github.com/a/b/../c",
                  "https://github.com/a/b%20c", "ftp://x", "", "https://github.com/a/b/issues/3"] {
            assert!(parse_link(l).is_err(), "{l} deveria falhar");
        }
    }

    #[test]
    fn builds_a_package_stripping_the_top_dir_and_ignoring_extras() {
        let z = make_zip(&[("repo-main/extension.json", MJ), ("repo-main/index.ts", "ced.log('x')"), ("repo-main/README.md", "oi"),
            ("repo-main/bin/evil.sh", "rm -rf"), ("repo-main/logo.png", "x"), ("repo-main/src/outro.ts", ""), ("repo-main/C:x.md", "x")]);
        let p = package_from_zip(&z, None, "https://github.com/a/b").unwrap();
        assert_eq!(p.manifest.id, "demo");
        let mut names: Vec<_> = p.files.iter().map(|f| f.0.as_str()).collect();
        names.sort();
        assert_eq!(names, ["README.md", "extension.json", "index.ts"]);
        assert_eq!(p.ignored, 4);
    }

    #[test]
    fn subdir_links_pick_that_folder() {
        let z = make_zip(&[("m-main/exts/git/extension.json", MJ), ("m-main/exts/git/index.ts", "1"), ("m-main/other/extension.json", "{}")]);
        assert_eq!(package_from_zip(&z, Some("exts/git"), "s").unwrap().manifest.id, "demo");
        assert!(package_from_zip(&z, None, "s").is_err());
    }

    #[test]
    fn rejects_zip_slip_and_missing_pieces() {
        let slip = make_zip(&[("r/../../etc/x.ts", "1"), ("r/extension.json", MJ)]);
        assert!(package_from_zip(&slip, None, "s").unwrap_err().contains("dangerous"));
        let abs = make_zip(&[("/etc/passwd", "1")]);
        assert!(package_from_zip(&abs, None, "s").is_err());
        let nomain = make_zip(&[("r/extension.json", MJ)]);
        assert!(package_from_zip(&nomain, None, "s").unwrap_err().contains("main file"));
        let nomanifest = make_zip(&[("r/index.ts", "1")]);
        assert!(package_from_zip(&nomanifest, None, "s").unwrap_err().contains("extension.json"));
        let nonperm = make_zip(&[("r/extension.json", r#"{"id":"a","name":"a","modifies":["x"]}"#), ("r/index.ts", "")]);
        assert!(package_from_zip(&nonperm, None, "s").unwrap_err().contains("permissions"));
        assert!(package_from_zip(b"nao e zip", None, "s").is_err());
    }

    #[test]
    fn a_theme_repository_has_only_the_manifest() {
        let mj = r##"{"id":"t","name":"T","permissions":{"ui":["theme"]},"modifies":["x"],"themes":[{"id":"t","name":"T","colors":{
            "background":"#000000","panel":"#101010","text":"#ffffff","dim":"#999999","accent":"#44ff88","accent2":"#44ddff","error":"#ff6666","warning":"#ffcc44"}}]}"##;
        let p = package_from_zip(&make_zip(&[("r/extension.json", mj), ("r/README.md", "oi")]), None, "s").unwrap();
        assert_eq!((p.manifest.themes.len(), p.files.len()), (1, 2));
    }

    #[test]
    fn a_local_folder_follows_the_same_rules() {
        let d = std::env::temp_dir().join(format!("ced-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("e/.git")).unwrap();
        let put = |n: &str, t: &str| std::fs::write(d.join("e").join(n), t).unwrap();
        put("extension.json", MJ);
        assert!(package_from_dir(&d.join("e")).unwrap_err().contains("main file"));
        put("index.ts", "1");
        put("ced.d.ts", "tipos");
        put("logo.png", "x");
        let p = package_from_dir(&d.join("e")).unwrap();
        assert_eq!((p.files.len(), p.ignored, p.source.as_str()), (2, 2, d.join("e").to_str().unwrap()));
        #[cfg(unix)]
        {
            std::fs::write(d.join("segredo.ts"), "x").unwrap();
            std::fs::remove_file(d.join("e/index.ts")).unwrap();
            std::os::unix::fs::symlink(d.join("segredo.ts"), d.join("e/index.ts")).unwrap();
            assert!(package_from_dir(&d.join("e")).unwrap_err().contains("main file"), "não copia o que está fora da pasta");
        }
        assert!(package_from_dir(&d.join("nada")).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn rejects_huge_files() {
        let big = "a".repeat(1024 * 1024 + 5);
        let z = make_zip(&[("r/extension.json", MJ), ("r/index.ts", &big)]);
        assert!(package_from_zip(&z, None, "s").unwrap_err().contains("1 MiB"));
    }

    #[test]
    fn commit_writes_files_and_records_consent_then_uninstall() {
        let d = std::env::temp_dir().join(format!("ced-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let z = make_zip(&[("r/extension.json", MJ), ("r/index.ts", "ced.log('oi')")]);
        let pkg = package_from_zip(&z, None, "https://github.com/a/b").unwrap();
        let mut reg = Registry::load(&d.join("reg.json"));
        commit(&pkg, &mut reg, &d.join("extensions")).unwrap();
        assert!(d.join("extensions/demo/index.ts").exists());
        assert_eq!(reg.get("demo").unwrap().perms, pkg.manifest.permissions.key());
        // reinstalar por cima
        commit(&pkg, &mut reg, &d.join("extensions")).unwrap();
        assert!(!d.join("extensions/.new-demo").exists());
        uninstall("demo", &mut reg, &d.join("extensions")).unwrap();
        assert!(!d.join("extensions/demo").exists() && reg.get("demo").is_none());
        assert!(uninstall("../x", &mut reg, &d).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
