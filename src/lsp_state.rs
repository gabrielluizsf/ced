//! O que o App faz em volta dos servidores: ligar e religar, explicar por que um morreu e insistir no
//! "ir para definição" enquanto o servidor ainda está carregando.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::lang::{self, Lang};
use crate::lsp::{self, Target};
use crate::lsp_launch::{self, Launch, Miss};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Depois disto um pedido de definição desiste, mesmo com o servidor ainda carregando.
const PATIENCE: Duration = Duration::from_secs(90);
/// Um servidor recém-aberto pode responder vazio sem avisar que ainda está carregando.
const YOUNG: Duration = Duration::from_secs(20);
const QUIET_TRIES: u32 = 5;

/// Um Ctrl+clique esperando resposta.
struct Pending { path: String, version: i64, idx: usize, started: Instant, next: Option<Instant>, tries: u32 }

struct Running { lang: &'static Lang, program: PathBuf, since: Instant }

enum Extra { Links { path: String, line: usize, utf16: usize }, ClassFile { from: String, target: Target } }

#[derive(Default)]
pub struct LspExtra {
    pending: Option<Pending>,
    running: HashMap<u64, Running>,
    /// Executáveis que morreram sem iniciar.
    bad: HashSet<PathBuf>,
    /// Documentos esperando o PATH do shell de login.
    waiting_path: bool,
    extra: HashMap<(u64, u64), Extra>,
    /// Os testes trocam as pastas onde os servidores são procurados.
    #[cfg(test)]
    pub dirs: Option<Vec<PathBuf>>,
}

impl LspExtra {
    pub fn busy(&self) -> bool { self.pending.is_some() || self.waiting_path }
}

fn short(text: &str, n: usize) -> String {
    let mut s: String = text.chars().take(n).collect();
    if s.len() < text.len() { s.push('…'); }
    s
}

/// Classes de dentro de um .jar (URI `jdt://`) viram arquivos somente leitura aqui.
pub fn virtual_dir() -> PathBuf {
    if cfg!(test) { return std::env::temp_dir().join(format!("ced-virtual-test-{}", std::process::id())); }
    let base = std::env::var_os("XDG_CACHE_HOME").or_else(|| std::env::var_os("LOCALAPPDATA")).filter(|v| !v.is_empty())
        .map(PathBuf::from).unwrap_or_else(|| crate::platform::home_dir().join(".cache"));
    base.join("ced").join("virtual")
}

/// Nome de arquivo seguro para a classe de um `jdt://…/String.class?…`.
pub fn class_file_name(uri: &str) -> String {
    let last = uri.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("");
    // com os fontes anexados (JDK) o URI termina em ".java"; sem eles, em ".class"
    let stem: String = last.trim_end_matches(".class").trim_end_matches(".java").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').take(80).collect();
    format!("{}.java", if stem.is_empty() { "Class" } else { &stem })
}

/// Só arquivos que existem (ou classes Java virtuais), sem repetidos e em quantidade limitada.
pub fn usable_targets(all: Vec<Target>) -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    for t in all.into_iter().take(500) {
        let ok = t.path.starts_with("jdt://") || std::fs::metadata(&t.path).is_ok_and(|m| m.is_file() && m.len() <= 64 << 20);
        if ok && !out.iter().any(|o| o.path == t.path && o.line == t.line) { out.push(t); }
        if out.len() == 50 { break; }
    }
    out
}

impl App {
    /// Onde procurar os servidores (também dispara a consulta ao shell de login).
    fn tool_dirs(&self, root: &str) -> Vec<PathBuf> {
        #[cfg(test)]
        if let Some(d) = &self.lsp_x.dirs { return d.clone(); }
        crate::toolpath::start_login_path();
        crate::toolpath::search_dirs(Some(root))
    }

    /// Liga o documento `i` ao servidor da linguagem dele, abrindo o servidor se preciso.
    pub fn lsp_server_for(&mut self, l: &'static Lang, root: &str, key: &str) -> Option<u64> {
        if let Some(s) = self.server_keys.get(key) { return Some(*s); }
        let launch = match lsp_launch::resolve(l, self.tool_dirs(root), &self.lsp_x.bad) {
            Ok(x) => x,
            // o PATH do shell ainda pode trazer a ferramenta: tenta de novo quando ele chegar
            Err(Miss::NotFound) if crate::toolpath::pending() => { self.lsp_x.waiting_path = true; return None; }
            Err(miss) => {
                self.lsp_failed.insert(key.to_string());
                self.lsp_unavailable(l, miss);
                return None;
            }
        };
        self.lsp_start(l, root, key, &launch)
    }

    fn lsp_start(&mut self, l: &'static Lang, root: &str, key: &str, launch: &Launch) -> Option<u64> {
        let sid = self.next_server;
        self.next_server += 1;
        match lsp::Lsp::launch(launch, root, sid, self.lsp_tx.clone(), self.wake.clone()) {
            Ok(s) => {
                self.servers.insert(sid, s);
                self.server_keys.insert(key.to_string(), sid);
                self.lsp_x.running.insert(sid, Running { lang: l, program: launch.program.clone(), since: Instant::now() });
                Some(sid)
            }
            Err(e) => {
                self.lsp_failed.insert(key.to_string());
                self.status(tr_args("Could not start {program}: {e}", &[("program", &launch.program.display()), ("e", &e)]));
                None
            }
        }
    }

    fn lsp_unavailable(&mut self, l: &'static Lang, miss: Miss) {
        match miss {
            Miss::OldJava { found, need } => self.error_box(tr_args("The installed Java language server needs Java {need}+, but only Java {found} was found.\nInstall a newer JDK (e.g. sudo apt install openjdk-{need}-jdk) and Ctrl+click again.", &[("need", &need), ("found", &found)])),
            Miss::NotFound => self.offer_install(l, tr_args("The {lang} language server ({program}) is not installed.", &[("lang", &l.name), ("program", &lang::lsp_program(l))])),
        }
    }

    fn offer_install(&mut self, l: &'static Lang, why: String) {
        if lang::lsp_install_script(l).is_some() {
            self.modal = Some(Modal::Confirm {
                msg: format!("{why}\n\n{}", tr("Install it now for your user (no sudo)? Progress shows in the terminal; then Ctrl+click again.")),
                ok: tr("Install").into(), danger: false, action: ConfirmAction::InstallLsp(l),
            });
        } else {
            self.error_box(format!("{why}\n{}", lang::lsp_install_hint(l)));
        }
    }

    /// O processo do servidor acabou: diz por quê; se nem chegou a iniciar, tenta outro executável ou oferece instalar.
    pub fn lsp_exited(&mut self, sid: u64) {
        let Some(s) = self.servers.remove(&sid) else { return };
        let (name, started, tail) = (s.name.clone(), s.is_ready(), s.stderr_tail());
        drop(s);
        let key = self.server_keys.iter().find(|(_, v)| **v == sid).map(|(k, _)| k.clone());
        if let Some(k) = &key { self.server_keys.remove(k); }
        for d in &mut self.docs { if d.server == Some(sid) { d.server = None; d.opened = false; d.diags.clear(); d.galley_cache = None; } }
        self.reqs.retain(|k, _| k.0 != sid);
        self.lsp_x.extra.retain(|k, _| k.0 != sid);
        let run = self.lsp_x.running.remove(&sid);
        let last = short(tail.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim(), 160);
        let why = if last.is_empty() { tr_args("{name} stopped", &[("name", &name)]) } else { tr_args("{name} stopped: {reason}", &[("name", &name), ("reason", &last)]) };
        self.status(why.clone());
        let (Some(key), Some(run)) = (key, run) else { return };
        if started {
            // caiu no meio do uso: o próximo Ctrl+clique abre outro
            self.lsp_failed.insert(key);
            return;
        }
        self.lsp_x.bad.insert(run.program);
        let Some(root) = self.root.clone() else { return };
        if lsp_launch::resolve(run.lang, self.tool_dirs(&root), &self.lsp_x.bad).is_ok() {
            for i in 0..self.docs.len() { self.lsp_attach(i); }
            return;
        }
        self.lsp_failed.insert(key);
        self.lsp_x.pending = None;
        let tail = if tail.trim().is_empty() { tr("(no error output)").to_string() } else { short(&tail, 900) };
        self.offer_install(run.lang, tr_args("The {lang} language server failed to start:\n{output}", &[("lang", &run.lang.name), ("output", &tail)]));
    }

    // ---------------- ir para definição ----------------
    pub fn def_start(&mut self, idx: usize) {
        let i = self.active;
        let Some(d) = self.docs.get(i) else { return };
        let Some(l) = lang::detect(&d.path) else { self.status(tr("No language server for this file")); return };
        // um pedido explícito é a hora de tentar de novo um servidor que falhou
        if d.server.is_none() {
            if let Some(root) = self.root.clone() {
                if self.lsp_failed.remove(&App::lsp_key(l, &root)) {
                    if crate::toolpath::candidates(lang::lsp_program(l), &self.tool_dirs(&root)).iter().all(|p| self.lsp_x.bad.contains(p)) { self.lsp_x.bad.clear(); }
                }
                self.lsp_attach(i);
            }
        }
        let d = &self.docs[i];
        self.lsp_x.pending = Some(Pending { path: d.path.clone(), version: d.version, idx, started: Instant::now(), next: Some(Instant::now()), tries: 0 });
        self.def_tick();
    }

    /// Envia (ou reenvia) o pedido pendente quando o servidor puder recebê-lo.
    fn def_send(&mut self) {
        let Some(p) = &self.lsp_x.pending else { return };
        let (path, idx, version) = (p.path.clone(), p.idx, p.version);
        let i = self.active;
        // o usuário mudou de arquivo ou editou: não pular de surpresa
        if !self.docs.get(i).is_some_and(|d| d.path == path && d.version == version) { self.lsp_x.pending = None; return; }
        if self.docs[i].server.is_none() {
            if !self.lsp_x.waiting_path { self.lsp_x.pending = None; if self.modal.is_none() { self.status(tr("No language server for this file")); } return; }
        } else {
            self.lsp_open_if_ready(i);
            self.lsp_flush_change(i);
            if self.lsp_request(i, "textDocument/definition", idx, Req::Def { path }) {
                if let Some(p) = self.lsp_x.pending.as_mut() { p.next = None; }
                return;
            }
        }
        self.status(tr("Language server is starting…"));
        self.def_again(Duration::from_millis(200));
    }

    fn def_again(&mut self, after: Duration) {
        let Some(p) = self.lsp_x.pending.as_mut() else { return };
        if p.started.elapsed() > PATIENCE { self.lsp_x.pending = None; self.status(tr("The language server did not answer in time; try again")); return; }
        p.next = Some(Instant::now() + after);
    }

    pub fn def_tick(&mut self) {
        if self.lsp_x.waiting_path && !crate::toolpath::pending() {
            self.lsp_x.waiting_path = false;
            for i in 0..self.docs.len() { if self.docs[i].server.is_none() { self.lsp_attach(i); } }
        }
        if self.lsp_x.pending.as_ref().is_some_and(|p| p.next.is_some_and(|t| Instant::now() >= t)) { self.def_send(); }
        // servidor que aceitou o pedido e não responde
        else if self.lsp_x.pending.as_ref().is_some_and(|p| p.next.is_none() && p.started.elapsed() > PATIENCE) {
            self.lsp_x.pending = None;
            self.status(tr("The language server did not answer in time; try again"));
        }
    }

    /// Manda já o texto digitado, senão o servidor responde sobre a versão antiga.
    fn lsp_flush_change(&mut self, i: usize) {
        if self.docs[i].change_at.take().is_none() { return; }
        let d = &self.docs[i];
        if let (true, Some(s)) = (d.opened, d.server.and_then(|sid| self.servers.get(&sid))) { s.did_change(&d.uri, d.version, &d.text); }
    }

    pub fn def_reply(&mut self, from: String, result: Result<Value, String>) {
        let Some(p) = &self.lsp_x.pending else { return };
        let i = self.active;
        if p.path != from || !self.docs.get(i).is_some_and(|d| d.path == from && d.version == p.version) { self.lsp_x.pending = None; return; }
        let (tries, idx, age) = (p.tries, p.idx, p.started.elapsed());
        let sid = self.docs[i].server.unwrap_or(0);
        let loading = self.servers.get(&sid).is_some_and(|s| s.is_busy());
        let young = self.lsp_x.running.get(&sid).is_some_and(|r| r.since.elapsed() < YOUNG);
        let found = result.as_ref().map(lsp::parse_targets).unwrap_or_default();
        let answered_elsewhere = found.first().map(|t| t.path.clone());
        let targets = usable_targets(found);
        let transient = match &result {
            Err(e) => { let e = e.to_ascii_lowercase(); ["content modified", "loading", "not ready", "indexing", "waiting", "no views", "no package"].iter().any(|m| e.contains(m)) }
            Ok(_) => answered_elsewhere.is_none(),
        };
        // HTML e CSS não têm o que carregar: vazio ali costuma ser um link (tratado abaixo), não vale esperar
        let may_wait = loading || (young && tries < QUIET_TRIES && !has_links(&from));
        if targets.is_empty() && transient && age < PATIENCE && may_wait {
            if let Some(p) = self.lsp_x.pending.as_mut() { p.tries += 1; }
            self.status(tr("Language server is still loading, retrying…"));
            self.def_again(Duration::from_millis(if loading { 1000 } else { 500 * (tries as u64 + 1) }));
            return;
        }
        self.lsp_x.pending = None;
        if [tr("Language server is starting…"), tr("Language server is still loading, retrying…")].contains(&self.status.as_str()) { self.status.clear(); }
        match (targets.len(), result) {
            (0, Err(e)) => self.status(tr_args("Definition failed: {e}", &[("e", &short(&e, 160))])),
            (0, Ok(_)) => {
                if let Some(u) = answered_elsewhere { self.status(tr_args("Definition is not a file Ced can open: {uri}", &[("uri", &short(&u, 120))])); }
                else if !self.def_links(&from, idx) { self.status(tr("Definition not found")); }
            }
            (1, _) => self.jump_to(&from, &targets[0]),
            _ => self.modal = Some(Modal::Targets(targets)),
        }
    }

    // ---------------- links (HTML/CSS) e classes Java ----------------
    /// HTML e CSS não dão "definição" para `href`/`src`/`@import`: isso vem como link do documento.
    fn def_links(&mut self, from: &str, idx: usize) -> bool {
        let i = self.active;
        let Some(d) = self.docs.get(i) else { return false };
        if !has_links(from) { return false; }
        let Some((sid, s)) = d.server.and_then(|sid| Some((sid, self.servers.get(&sid)?))) else { return false };
        let (line, col) = crate::doc::line_col(&d.text, idx);
        let utf16 = lsp::utf16_col(crate::doc::line_text(&d.text, line), col);
        let id = s.request("textDocument/documentLink", json!({"textDocument": {"uri": d.uri}}));
        self.lsp_x.extra.insert((sid, id), Extra::Links { path: from.to_string(), line, utf16 });
        true
    }

    /// Alvo dentro de um .jar: pede o fonte ao servidor. `false` = é um arquivo comum.
    pub fn jump_virtual(&mut self, from: &str, t: &Target) -> bool {
        if !t.path.starts_with("jdt://") { return false; }
        let Some((sid, s)) = self.docs.get(self.active).and_then(|d| d.server).and_then(|sid| Some((sid, self.servers.get(&sid)?))) else { return true };
        let id = s.request("java/classFileContents", json!({"uri": t.path}));
        self.lsp_x.extra.insert((sid, id), Extra::ClassFile { from: from.to_string(), target: t.clone() });
        true
    }

    /// `true` = a resposta era de um dos pedidos deste módulo.
    pub fn lsp_extra_reply(&mut self, sid: u64, id: u64, result: &Result<Value, String>) -> bool {
        let Some(x) = self.lsp_x.extra.remove(&(sid, id)) else { return false };
        match x {
            Extra::Links { path, line, utf16 } => {
                if !self.docs.get(self.active).is_some_and(|d| d.path == path) { return true; }
                match result.as_ref().ok().and_then(|v| link_at(v, line, utf16)) {
                    Some(t) => self.jump_to(&path, &t),
                    None => self.status(tr("Definition not found")),
                }
            }
            Extra::ClassFile { from, mut target } => {
                let text = result.as_ref().ok().and_then(Value::as_str).filter(|t| !t.is_empty() && t.len() <= 4 << 20);
                let Some(text) = text else { self.status(tr("No source available for this class")); return true };
                let dir = virtual_dir().join(format!("{:016x}", crate::doc::fnv(&target.path)));
                let file = dir.join(class_file_name(&target.path));
                let written = std::fs::create_dir_all(&dir).is_ok() && (file.is_file() || (std::fs::write(&file, text).is_ok() && set_readonly(&file)));
                if written { target.path = file.to_string_lossy().into_owned(); self.jump_to(&from, &target); }
                else { self.status(tr("Could not save the class source")); }
            }
        }
        true
    }
}

fn has_links(path: &str) -> bool { lang::detect(path).is_some_and(|l| matches!(l.id, lang::LangId::Html | lang::LangId::Css)) }

fn set_readonly(p: &std::path::Path) -> bool {
    std::fs::metadata(p).map(|m| { let mut perm = m.permissions(); perm.set_readonly(true); std::fs::set_permissions(p, perm).is_ok() }).unwrap_or(false)
}

/// O link (de `textDocument/documentLink`) sob a posição, se aponta para um arquivo que existe.
pub fn link_at(links: &Value, line: usize, utf16: usize) -> Option<Target> {
    let pos = |v: &Value| Some((v.get("line")?.as_u64()? as usize, v.get("character")?.as_u64()? as usize));
    links.as_array()?.iter().take(5000).find_map(|l| {
        let r = l.get("range")?;
        let (a, b) = (pos(r.get("start")?)?, pos(r.get("end")?)?);
        if (line, utf16) < a || (line, utf16) > b { return None; }
        let uri = l.get("target")?.as_str()?;
        let path = lsp::uri_to_path(uri.split(['#', '?']).next()?)?;
        std::path::Path::new(&path).is_file().then_some(Target { path, line: 0, col: 0 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_classes_from_jars() {
        assert_eq!(class_file_name("jdt://contents/java.base/java.lang/String.class?=a/b"), "String.java");
        assert_eq!(class_file_name("jdt://contents/java.base/java.lang/String.java?=a/b"), "String.java");
        assert_eq!(class_file_name("jdt://x/../../..?q"), "Class.java");
        assert_eq!(class_file_name("jdt://x/Map$Entry.class"), "Map$Entry.java");
    }
}
