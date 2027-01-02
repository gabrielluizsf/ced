//! Sistema de extensões: cada extensão é TypeScript (Oxc -> JS) rodando num contexto Boa isolado.
//! A extensão só enxerga o objeto `ced`; tudo que ela faz no mundo passa por `__out`, que confere
//! as permissões declaradas no `extension.json` (veja `manifest`).

#[cfg(test)]
pub mod agents_panel_tests;
#[cfg(test)]
mod glyph_tests;
pub mod bundled;
pub mod check;
pub mod cli;
pub mod graph;
mod graph_backdrop;
mod lanes;
pub mod badge;
#[cfg(test)]
mod git_badge_tests;
pub mod live;
#[cfg(test)]
mod live_tests;
mod tree_rows;
pub mod graph_layout;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod git_tree_tests;
pub mod file_icons;
pub mod icons;
pub mod install;
#[cfg(test)]
mod i18n_tests;
#[cfg(test)]
pub mod idiomas_dir_tests;
pub mod languages;
pub mod literals;
mod localize;
mod trans_cache;
#[cfg(test)]
mod translator_tests;
pub mod translator;
mod machine_view;
mod opens;
#[cfg(test)]
mod opens_tests;
mod table;
mod diff_view;
#[cfg(test)]
mod git_diff_tests;
#[cfg(test)]
mod table_tests;
mod task_image;
pub mod themes;
#[cfg(test)]
mod themes_tests;
pub mod manifest;
pub mod registry;
pub mod render;
pub mod ts;

use crate::i18n::{tr, tr_args, tr_mark};
use boa_engine::{js_string, Context, JsArgs, JsResult, JsString, JsValue, NativeFunction, Source};
use crate::agents::feed::Feed;
use languages::Catalog;
use translator::Translator;
use crate::translate::{Answer, Provider};
use std::sync::Arc;
use manifest::{Manifest, Permissions};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const PRELUDE: &str = include_str!("prelude.js");

/// Coisas que uma extensão pediu ao app. O App as executa (ou recusa) fora do motor JS.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Status(String),
    Error(String, String),
    Exec { ext: String, call: u64, program: String, args: Vec<String>, cwd: String },
    SetInput { key: String, id: String, value: String },
    OpenPanel(String),
    /// Continuar uma conversa de agente num terminal.
    Resume { provider: String, id: String, dir: String },
    /// Uma extensão trocou o idioma: o app grava a escolha.
    SetLanguage(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PanelInfo {
    /// "ext/painel"
    pub key: String,
    pub ext: String,
    pub id: String,
    pub title: String,
    pub tooltip: String,
    pub icon: String,
    pub refresh_ms: u64,
    /// De quanto em quanto tempo `onBackground` é chamado com o painel fechado. 0: nunca.
    pub background_ms: u64,
    /// Abre como aba ao lado dos arquivos, e não como janela.
    pub tab: bool,
    pub badge: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum State { Active, Failed(String), Blocked(String), /** O usuário desligou. */ Off }

#[derive(Debug, Clone)]
pub struct ExtInfo { pub manifest: Manifest, pub bundled: bool, pub state: State }

/// Estado compartilhado com as funções nativas (ficam no `Context`, sem globais de thread).
struct Shared {
    id: String,
    perms: Permissions,
    root: RefCell<Option<String>>,
    outs: RefCell<Vec<Out>>,
    /// O que a extensão mantém na barra de status.
    status_item: RefCell<Option<Value>>,
    panel_badge: RefCell<String>,
    panels: RefCell<Vec<PanelInfo>>,
    refresh_requests: RefCell<Vec<String>>,
    langs: Rc<RefCell<Catalog>>,
    agents: Arc<Feed>,
    /// Ainda executando o código da extensão pela primeira vez.
    loading: Cell<bool>,
}

struct Loaded {
    info: ExtInfo,
    ctx: Option<Context>,
    assets: HashMap<String, String>,
}

pub struct ExtHost {
    exts: Vec<Loaded>,
    root: Option<String>,
    open: Option<String>,
    /// Painéis abertos como aba.
    docked: Vec<String>,
    pub agents: Arc<Feed>,
    agents_seen: u64,
    cache: HashMap<String, (String, Rc<Value>)>,
    dirty: bool,
    last_tick: HashMap<String, Instant>,
    last_background: HashMap<String, Instant>,
    pub langs: Rc<RefCell<Catalog>>,
    /// Idioma com que os painéis foram registrados.
    lang_applied: String,
    /// Textos de extensões de terceiros.
    pub translator: RefCell<Translator>,
    /// Pasta de onde ler as embutidas, em vez do que está no binário (só para quem desenvolve o Ced).
    pub dev: Option<PathBuf>,
}

fn arg_str(args: &[JsValue], i: usize, ctx: &mut Context) -> JsResult<String> {
    Ok(args.get_or_undefined(i).to_string(ctx)?.to_std_string_escaped())
}

fn shared(ctx: &Context) -> &Shared { ctx.get_data::<Shared>().expect("Shared") }

fn js_s(s: &str) -> JsValue { JsValue::from(JsString::from(s)) }

/// `__out(kind, json)`: devolve "" se aceito ou o motivo da recusa (a prelude transforma em exceção).
fn native_out(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let kind = arg_str(args, 0, ctx)?;
    let raw = arg_str(args, 1, ctx)?;
    if kind.starts_with("lang.") && raw.len() > languages::MAX_BODY { return Ok(js_s(tr("language: dictionary too large"))); }
    let body: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let sh = shared(ctx);
    let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let deny = |m: String| Ok(js_s(&m));
    match kind.as_str() {
        "status" => {
            if !sh.perms.allows_ui("status") { return deny(tr("permission denied: the extension did not declare ui:\"status\"").into()); }
            sh.outs.borrow_mut().push(Out::Status(text("text")));
        }
        "statusItem" => {
            if !sh.perms.allows_ui("status") { return deny(tr("permission denied: the extension did not declare ui:\"status\"").into()); }
            *sh.status_item.borrow_mut() = body.get("node").filter(|n| n.is_object()).cloned();
        }
        "panelBadge" => {
            if !sh.perms.allows_ui("panel") { return deny(tr("permission denied: the extension did not declare ui:\"panel\"").into()); }
            *sh.panel_badge.borrow_mut() = text("text");
        }
        "error" => sh.outs.borrow_mut().push(Out::Error(sh.id.clone(), text("text"))),
        "log" => eprintln!("[ext {}] {}", sh.id, text("text")),
        "panel" => {
            if !sh.perms.allows_ui("panel") { return deny(tr("permission denied: the extension did not declare ui:\"panel\"").into()); }
            let id = text("id");
            let info = PanelInfo { key: format!("{}/{}", sh.id, id), ext: sh.id.clone(), id, title: text("title"), tooltip: text("tooltip"),
                icon: text("icon"), refresh_ms: body.get("refreshMs").and_then(Value::as_u64).unwrap_or(0), background_ms: match body.get("backgroundMs").and_then(Value::as_u64).unwrap_or(0) { 0 => 0, ms => ms.clamp(2_000, 3_600_000) }, tab: text("place") == "tab", badge: String::new() };
            let mut ps = sh.panels.borrow_mut();
            // no lugar: registrar de novo (troca de idioma) não muda a ordem dos botões
            match ps.iter_mut().find(|p| p.key == info.key) { Some(p) => *p = info, None => ps.push(info) }
        }
        "refresh" => sh.refresh_requests.borrow_mut().push(text("id")),
        "open" => sh.outs.borrow_mut().push(Out::OpenPanel(format!("{}/{}", sh.id, text("id")))),
        "setInput" => sh.outs.borrow_mut().push(Out::SetInput { key: String::new(), id: text("id"), value: text("value") }),
        "lang.register" | "lang.set" | "lang.glossary" => {
            if !sh.perms.allows_ui("language") { return deny(tr("permission denied: the extension did not declare ui:\"language\"").into()); }
            if kind == "lang.register" {
                if let Err(e) = sh.langs.borrow_mut().register(&sh.id, &body) { return deny(e); }
            } else if kind == "lang.glossary" {
                if let Err(e) = sh.langs.borrow_mut().register_glossary(&sh.id, &body) { return deny(e); }
            } else {
                // durante a carga não: quem vale ao abrir o editor é a escolha do usuário
                if sh.loading.get() { return deny(tr("language: it can only be switched after the extension has loaded").into()); }
                let id = text("id");
                if let Err(e) = sh.langs.borrow_mut().choose(&id) { return deny(e); }
                sh.outs.borrow_mut().push(Out::SetLanguage(id));
            }
        }
        "exec" => {
            let program = text("program");
            if !sh.perms.allows_exec(&program) {
                return deny(tr_args("permission denied: the extension did not declare running «{program}»", &[("program", &program)]));
            }
            let Some(cwd) = sh.root.borrow().clone() else { return deny(tr("no project folder open").into()); };
            if !sh.perms.workspace { return deny(tr("permission denied: workspace").into()); }
            let args: Vec<String> = body.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            sh.outs.borrow_mut().push(Out::Exec { ext: sh.id.clone(), call: body.get("call").and_then(Value::as_u64).unwrap_or(0), program, args, cwd });
        }
        other => return deny(tr_args("unknown operation: {name}", &[("name", &other)])),
    }
    Ok(js_s(""))
}

fn native_root(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sh = shared(ctx);
    Ok(js_s(&if sh.perms.workspace { sh.root.borrow().clone().unwrap_or_default() } else { String::new() }))
}

fn native_tr(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = arg_str(args, 0, ctx)?;
    Ok(js_s(tr(&text)))
}

/// `__agents(op, id, seq, name)`: JSON do que se sabe dos agentes, ou `{"error": …}`.
fn native_agents(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let (op, id) = (arg_str(args, 0, ctx)?, arg_str(args, 1, ctx)?);
    // terceiro argumento: número (`events`, `event`) ou a pasta do projeto (`list`)
    let project = if op == "list" { arg_str(args, 2, ctx)? } else { String::new() };
    let seq = if op == "list" { 0 } else { args.get_or_undefined(2).to_number(ctx)? as u64 };
    let sh = shared(ctx);
    if !sh.perms.agents { return Ok(js_s(&serde_json::json!({ "error": tr("permission denied: the extension did not declare agents:\"read\"") }).to_string())); }
    if matches!(op.as_str(), "reject" | "restore" | "resume" | "finish" | "name") && !sh.perms.agents_manage {
        return Ok(js_s(&serde_json::json!({ "error": tr("permission denied: the extension did not declare agents:\"manage\"") }).to_string()));
    }
    let snap = sh.agents.snapshot();
    let done = |r: Result<(), String>| match r { Ok(()) => Value::Null, Err(e) => serde_json::json!({ "error": e }) };
    let v = match op.as_str() {
        "projects" => serde_json::json!({ "ready": sh.agents.version() > 0, "projects": snap.projects() }),
        "reject" | "restore" => done(crate::tasks::store::Store::local().reject(&id, op == "reject")),
        "finish" => done(crate::tasks::store::Store::local().finish_session(&id)),
        "name" => match crate::tasks::store::Store::local().name_agent(&id, &arg_str(args, 3, ctx)?) { Ok(n) => Value::String(n), Err(e) => serde_json::json!({ "error": e }) },
        "resume" => done(match snap.agents.iter().find(|a| a.id == id && a.parent.is_none() && !a.live) {
            Some(a) => { sh.outs.borrow_mut().push(Out::Resume { provider: a.provider.into(), id: id.clone(), dir: a.project.clone() }); Ok(()) }
            None => Err(tr("this conversation cannot be continued").into()),
        }),
        "tasks" => Value::Array(snap.tasks.clone()),
        "list" => snap.list(&id, &project),
        "events" => snap.events(&id, if seq == 0 { usize::MAX } else { seq as usize }),
        _ => snap.event(&id, seq),
    };
    Ok(js_s(&v.to_string()))
}

/// `{"current": id, "list": [{id, name}]}`
fn native_langs(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c = shared(ctx).langs.borrow();
    let list: Vec<Value> = c.list().iter().map(|(id, name)| serde_json::json!({"id": id, "name": name})).collect();
    Ok(js_s(&serde_json::json!({"current": c.current(), "list": list}).to_string()))
}

fn call_str(ctx: &mut Context, code: &str) -> Result<String, String> {
    let r = ctx.eval(Source::from_bytes(code)).map_err(|e| e.to_string());
    let _ = ctx.run_jobs();
    let v = r?;
    v.to_string(ctx).map(|s| s.to_std_string_escaped()).map_err(|e| e.to_string())
}

fn q(s: &str) -> String { serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()) }

fn make_context(m: &Manifest, root: &Option<String>, langs: &Rc<RefCell<Catalog>>, agents: &Arc<Feed>) -> Result<Context, String> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(20_000_000);
    ctx.runtime_limits_mut().set_recursion_limit(600);
    ctx.insert_data(Shared { id: m.id.clone(), perms: m.permissions.clone(), root: RefCell::new(root.clone()),
        outs: RefCell::new(Vec::new()), status_item: RefCell::default(), panel_badge: RefCell::default(), panels: RefCell::new(Vec::new()), refresh_requests: RefCell::new(Vec::new()),
        langs: langs.clone(), agents: agents.clone(), loading: Cell::new(true) });
    ctx.register_global_callable(js_string!("__out"), 2, NativeFunction::from_fn_ptr(native_out)).map_err(|e| e.to_string())?;
    ctx.register_global_callable(js_string!("__root"), 0, NativeFunction::from_fn_ptr(native_root)).map_err(|e| e.to_string())?;
    ctx.register_global_callable(js_string!("__tr"), 1, NativeFunction::from_fn_ptr(native_tr)).map_err(|e| e.to_string())?;
    ctx.register_global_callable(js_string!("__langs"), 0, NativeFunction::from_fn_ptr(native_langs)).map_err(|e| e.to_string())?;
    ctx.register_global_callable(js_string!("__agents"), 4, NativeFunction::from_fn_ptr(native_agents)).map_err(|e| e.to_string())?;
    // cada carga numera os pedidos numa faixa própria: a resposta de antes de recarregar não serve a um pedido novo
    static LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let first = (LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % (1 << 20)) * (1 << 32) + 1;
    ctx.eval(Source::from_bytes(&format!("var __first = {first};"))).map_err(|e| e.to_string())?;
    ctx.eval(Source::from_bytes(PRELUDE)).map_err(|e| format!("prelude: {e}"))?;
    Ok(ctx)
}

#[cfg(not(test))]
fn translations_dir() -> PathBuf { registry::base_dir().join("translations") }
/// Os testes não tocam na configuração do usuário.
#[cfg(test)]
fn translations_dir() -> PathBuf { std::env::temp_dir().join(format!("ced-tr-{}-{:?}", std::process::id(), std::thread::current().id())) }

impl Default for ExtHost { fn default() -> Self { Self::new() } }

impl ExtHost {
    pub fn new() -> ExtHost {
        ExtHost { exts: Vec::new(), root: None, open: None, docked: Vec::new(), agents: Arc::default(), agents_seen: 0, cache: HashMap::new(), dirty: true, last_tick: HashMap::new(), last_background: HashMap::new(),
            langs: Rc::default(), lang_applied: languages::BASE_ID.to_string(), translator: RefCell::new(Translator::new(translations_dir())), dev: None }
    }

    /// Carrega uma extensão a partir de arquivos já lidos. `blocked` impede a execução (sem consentimento).
    pub fn add(&mut self, m: Manifest, code: &str, assets: HashMap<String, String>, bundled: bool, _dir: Option<PathBuf>, stopped: Option<State>) {
        if self.exts.iter().any(|e| e.info.manifest.id == m.id) {
            let id = m.id.clone();
            self.exts.push(Loaded { info: ExtInfo { manifest: m, bundled, state: State::Failed(tr_args("there is already an extension with the id «{id}»", &[("id", &id)])) }, ctx: None, assets });
            return;
        }
        if let Some(state) = stopped {
            self.exts.push(Loaded { info: ExtInfo { manifest: m, bundled, state }, ctx: None, assets });
            return;
        }
        if m.main.is_empty() {
            // só temas ou ícones: não há código para executar
            let mut texts = literals::Literals::default();
            for t in [&m.name, &m.description].into_iter().chain(&m.modifies) { texts.add(t); }
            self.translator.borrow_mut().add(&m.id, texts, m.language.clone());
            self.exts.push(Loaded { info: ExtInfo { manifest: m, bundled, state: State::Active }, ctx: None, assets });
            return;
        }
        if !bundled {
            // só o que está escrito na extensão pode ser traduzido
            // quem registra idiomas já traz os próprios textos prontos: do código dela nada é traduzido
            let mut texts = if m.permissions.allows_ui("language") { literals::Literals::default() } else { literals::collect(code, &m.main) };
            for t in [&m.name, &m.description].into_iter().chain(&m.modifies) { texts.add(t); }
            self.translator.borrow_mut().add(&m.id, texts, m.language.clone());
        }
        let built = ts::transpile(code, &m.main).and_then(|js| {
            let mut ctx = make_context(&m, &self.root, &self.langs, &self.agents)?;
            ctx.eval(Source::from_bytes(&js)).map_err(|e| e.to_string())?;
            let _ = ctx.run_jobs();
            shared(&ctx).loading.set(false);
            Ok(ctx)
        });
        let (ctx, state) = match built { Ok(c) => (Some(c), State::Active), Err(e) => { self.langs.borrow_mut().remove_owner(&m.id); (None, State::Failed(e)) } };
        self.exts.push(Loaded { info: ExtInfo { manifest: m, bundled, state }, ctx, assets });
        self.dirty = true;
        self.sync_language();
    }

    pub fn infos(&self) -> Vec<ExtInfo> { self.exts.iter().map(|e| e.info.clone()).collect() }

    pub fn clear(&mut self) { self.exts.clear(); self.cache.clear(); self.open = None; self.docked.clear(); self.agents.stop(); self.dirty = true; self.langs.borrow_mut().clear(); self.translator.get_mut().clear(); self.lang_applied = languages::BASE_ID.to_string(); }

    /// Escolha do usuário (settings.ini).
    pub fn set_language(&mut self, id: &str) { self.langs.borrow_mut().set_wanted(id); self.sync_language(); }

    /// Depois de uma troca de idioma, os painéis registram título e dica de novo e são redesenhados.
    fn sync_language(&mut self) {
        let (current, words) = { let c = self.langs.borrow(); (c.current().to_string(), c.words()) };
        self.translator.get_mut().configure(&current, words);
        if current == self.lang_applied { return; }
        self.lang_applied = current;
        for e in &mut self.exts {
            if let Some(c) = &mut e.ctx { if let Err(err) = call_str(c, "__ced_relang()") { eprintln!("[ext {}] {err}", e.info.manifest.id); } }
        }
        self.dirty = true;
    }

    /// Temas das extensões ativas, com o id completo (`extensão/tema`).
    pub fn themes(&self) -> Vec<(String, themes::ThemeSpec)> {
        self.exts.iter().filter(|e| e.info.state == State::Active)
            .flat_map(|e| e.info.manifest.themes.iter().map(|t| (format!("{}/{}", e.info.manifest.id, t.id), t.clone()))).collect()
    }

    /// (extensão, nó) de cada item fixo da barra de status.
    pub fn status_items(&self) -> Vec<(String, Value)> {
        self.exts.iter().filter_map(|e| Some((e.info.manifest.id.clone(), shared(e.ctx.as_ref()?).status_item.borrow().clone()?))).collect()
    }

    pub fn panels(&self) -> Vec<PanelInfo> {
        let mut all: Vec<PanelInfo> = self.exts.iter().filter_map(|e| e.ctx.as_ref().map(|c| (shared(c), e.info.manifest.id.clone()))).flat_map(|(s, ext)| {
            let badge = s.panel_badge.borrow().clone();
            s.panels.borrow().clone().into_iter().map(move |mut p| { if p.ext == ext { p.badge = badge.clone(); } p })
        }).collect();
        let mut t = self.translator.borrow_mut();
        for p in &mut all {
            for text in [&mut p.title, &mut p.tooltip] { if let Some(Answer::Full(x)) = t.lookup(&p.ext, text, false) { *text = x; } }
        }
        all
    }

    #[cfg(test)]
    pub fn words(&self) -> Arc<crate::translate::Words> { self.langs.borrow().words() }

    pub fn set_provider(&mut self, p: Arc<dyn Provider>) { self.translator.borrow_mut().set_provider(p); self.dirty = true; }

    /// Recolhe traduções prontas e despacha as que faltam (chamado a cada quadro).
    pub fn pump_translations(&mut self) { if self.translator.get_mut().pump() { self.dirty = true; } }

    pub fn translating(&self) -> bool { self.translator.borrow().busy() }

    /// Conteúdo de um arquivo da extensão (ex.: o `icon.svg`).
    pub fn asset(&self, ext: &str, name: &str) -> Option<String> {
        self.exts.iter().find(|e| e.info.manifest.id == ext).and_then(|e| e.assets.get(name).cloned())
    }

    pub fn set_root(&mut self, root: Option<String>) {
        self.root = root.clone();
        for e in &self.exts { if let Some(c) = &e.ctx { *shared(c).root.borrow_mut() = root.clone(); } }
        self.dirty = true;
    }

    pub fn root_changed(&mut self) {
        for key in self.panels().into_iter().map(|p| p.key) {
            let (_, id) = Self::split(&key);
            self.call(&key, format!("__ced_fs({})", q(id)));
        }
    }

    fn ctx_of(&mut self, ext: &str) -> Option<&mut Context> {
        self.exts.iter_mut().find(|e| e.info.manifest.id == ext).and_then(|e| e.ctx.as_mut())
    }

    fn split(key: &str) -> (&str, &str) { key.split_once('/').unwrap_or((key, "")) }

    fn call(&mut self, key: &str, code: String) {
        let (ext, _) = Self::split(key);
        let ext = ext.to_string();
        if let Some(c) = self.ctx_of(&ext) { if let Err(e) = call_str(c, &code) { eprintln!("[ext {ext}] {e}"); } }
        self.dirty = true;
    }

    pub fn open_panel(&mut self, key: &str) {
        if self.open.as_deref() == Some(key) { return; }
        self.close_panel();
        self.open = Some(key.to_string());
        self.opened(key);
    }

    fn opened(&mut self, key: &str) {
        self.cache.remove(key);
        self.last_tick.insert(key.to_string(), Instant::now());
        self.watch_agents();
        let (_, id) = Self::split(key);
        self.call(key, format!("__ced_open({})", q(id)));
    }

    /// Abre o painel como aba (sem efeito se já estiver aberto).
    pub fn dock(&mut self, key: &str) {
        if self.is_docked(key) { return; }
        self.docked.push(key.to_string());
        self.opened(key);
    }

    pub fn undock(&mut self, key: &str) {
        let Some(i) = self.docked.iter().position(|k| k == key) else { return };
        self.docked.remove(i);
        let (_, id) = Self::split(key);
        self.call(key, format!("__ced_close({})", q(id)));
        self.watch_agents();
    }

    pub fn docked(&self) -> &[String] { &self.docked }
    pub fn is_docked(&self, key: &str) -> bool { self.docked.iter().any(|k| k == key) }

    fn shown(&self) -> Vec<String> { self.open.iter().chain(&self.docked).cloned().collect() }

    /// Os registros dos agentes só são lidos enquanto um painel que os usa está aberto.
    fn watch_agents(&self) {
        let used = self.shown().iter().any(|k| { let ext = Self::split(k).0; self.exts.iter().any(|e| e.info.manifest.id == ext && e.info.manifest.permissions.agents) });
        if used { self.agents.start(); } else { self.agents.stop(); }
    }

    pub fn close_panel(&mut self) {
        if let Some(k) = self.open.take() {
            let (_, id) = Self::split(&k);
            let id = id.to_string();
            self.call(&k, format!("__ced_close({})", q(&id)));
            self.watch_agents();
        }
    }

    pub fn open_key(&self) -> Option<&str> { self.open.as_deref() }

    /// Chamada a cada quadro: dispara `onTick` do painel aberto conforme o `refreshMs` dele.
    pub fn tick(&mut self) {
        let shown = self.shown();
        self.tick_hidden(&shown, false);
        if shown.is_empty() { return; }
        let v = self.agents.version();
        if v != self.agents_seen { self.agents_seen = v; self.dirty = true; }
        for p in self.panels().into_iter().filter(|p| p.refresh_ms > 0 && shown.contains(&p.key)) {
            if self.last_tick.get(&p.key).is_some_and(|t| t.elapsed() < Duration::from_millis(p.refresh_ms)) { continue; }
            self.last_tick.insert(p.key.clone(), Instant::now());
            self.call(&p.key, format!("__ced_tick({})", q(&p.id)));
        }
    }

    /// Os painéis fechados que mantêm algo à vista (o número do botão): chama `onBackground` de quem chegou a hora, ou de todos.
    fn tick_hidden(&mut self, shown: &[String], all: bool) {
        for p in self.panels().into_iter().filter(|p| p.background_ms > 0 && !shown.contains(&p.key)) {
            if !all && self.last_background.get(&p.key).is_some_and(|t| t.elapsed() < Duration::from_millis(p.background_ms)) { continue; }
            self.last_background.insert(p.key.clone(), Instant::now());
            self.call(&p.key, format!("__ced_background({})", q(&p.id)));
        }
    }

    /// Em quanto tempo o app precisa acordar, mesmo parado, para `onBackground`.
    pub fn background_due(&self) -> Option<Duration> {
        let shown = self.shown();
        self.panels().iter().filter(|p| p.background_ms > 0 && !shown.contains(&p.key))
            .map(|p| Duration::from_millis(p.background_ms).saturating_sub(self.last_background.get(&p.key).map_or(Duration::ZERO, |t| t.elapsed()))).min()
    }

    /// Põe um número no botão de uma extensão.
    #[cfg(test)]
    pub fn show_badge(&mut self, ext: &str, text: &str) { *shared(self.ctx_of(ext).unwrap()).panel_badge.borrow_mut() = text.to_string(); }

    /// Faz de conta que passou este tempo desde a última conta de cada painel fechado.
    #[cfg(test)]
    pub fn pass(&mut self, time: Duration) { for t in self.last_background.values_mut() { *t = t.checked_sub(time).unwrap_or(*t); } }

    #[cfg(test)]
    pub fn tick_now(&mut self, key: &str) { self.call(key, format!("__ced_tick({})", q(Self::split(key).1))); }

    /// Mudou algo em disco no projeto: avisa o painel aberto (atualização automática).
    pub fn fs_changed(&mut self) {
        let shown = self.shown();
        self.tick_hidden(&shown, true);
        for k in shown {
            let (_, id) = Self::split(&k);
            let id = id.to_string();
            self.call(&k, format!("__ced_fs({})", q(&id)));
        }
    }

    pub fn event(&mut self, key: &str, action: &str, payload: &Value, inputs: &HashMap<String, String>) {
        let (_, id) = Self::split(key);
        let id = id.to_string();
        let inputs = serde_json::to_string(inputs).unwrap_or_default();
        self.call(key, format!("__ced_event({}, {}, {}, {})", q(&id), q(action), q(&payload.to_string()), q(&inputs)));
    }

    pub fn resolve(&mut self, ext: &str, call: u64, result: &Value) {
        let code = format!("__ced_resolve({}, {})", call, q(&result.to_string()));
        if let Some(c) = self.ctx_of(ext) { if let Err(e) = call_str(c, &code) { eprintln!("[ext {ext}] {e}"); } }
        self.dirty = true;
    }

    /// Árvore da interface do painel. `inputs` (texto digitado, caixas marcadas) vai para a extensão antes de desenhar;
    /// o resultado fica em cache até algo mudar (evento, resposta de programa, mudança nos campos).
    pub fn render(&mut self, key: &str, inputs: &HashMap<String, String>) -> Option<Rc<Value>> {
        let (ext, id) = Self::split(key);
        let (ext, id) = (ext.to_string(), id.to_string());
        if self.dirty { self.cache.clear(); self.dirty = false; }
        let mut sorted: Vec<_> = inputs.iter().filter(|(k, _)| !k.starts_with("__")).collect();
        sorted.sort();
        let sig = serde_json::to_string(&sorted).unwrap_or_default();
        if let Some((s, v)) = self.cache.get(key) { if *s == sig { return Some(v.clone()); } }
        let c = self.ctx_of(&ext)?;
        let obj: HashMap<&str, &str> = sorted.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let _ = call_str(c, &format!("__ced_inputs({})", q(&serde_json::to_string(&obj).unwrap_or_default())));
        let s = call_str(c, &format!("__ced_render({})", q(&id))).ok()?;
        let mut v: Value = serde_json::from_str(&s).ok()?;
        if v.is_null() { return None; }
        let t = self.translator.get_mut();
        localize::localize(&mut v, &mut |text| t.lookup(&ext, text, false));
        let v = Rc::new(v);
        self.cache.insert(key.to_string(), (sig, v.clone()));
        Some(v)
    }

    pub fn needs_repaint(&self) -> bool {
        let shown = self.shown();
        !shown.is_empty() && self.panels().iter().any(|p| p.refresh_ms > 0 && shown.contains(&p.key))
    }

    /// Pedidos acumulados pelas extensões desde a última chamada.
    pub fn take_outs(&mut self) -> Vec<Out> {
        self.sync_language();
        let mut v = Vec::new();
        let shown = self.shown();
        let mut refresh = false;
        for e in &self.exts {
            let Some(c) = &e.ctx else { continue };
            let sh = shared(c);
            for mut o in sh.outs.borrow_mut().drain(..) {
                if let Out::SetInput { key, .. } = &mut o { *key = shown.iter().find(|k| Self::split(k).0 == sh.id).cloned().unwrap_or_default(); }
                if let Out::Status(text) | Out::Error(_, text) = &mut o {
                    if let Some(Answer::Full(x)) = self.translator.borrow_mut().lookup(&e.info.manifest.id, text, false) { *text = x; }
                }
                v.push(o);
            }
            if !sh.refresh_requests.borrow_mut().drain(..).collect::<Vec<_>>().is_empty() { refresh = true; }
        }
        if refresh { self.dirty = true; }
        v
    }

    /// Carrega as extensões embutidas e as instaladas pelo usuário (com o consentimento registrado).
    pub fn load_all(&mut self, user_dir: &Path, reg: &registry::Registry) {
        for b in bundled::EXTENSIONS {
            match manifest::parse(b.manifest) {
                Ok(m) => {
                    let (m, code, assets) = self.dev.as_ref().and_then(|d| b.from_dir(d, &m)).unwrap_or_else(|| (m, b.code.into(), b.assets()));
                    let off = reg.is_off(&m.id).then_some(State::Off);
                    self.add(m, &code, assets, true, None, off);
                }
                Err(e) => eprintln!("invalid built-in extension «{}»: {e}", b.id),
            }
        }
        let Ok(rd) = std::fs::read_dir(user_dir) else { return };
        let mut dirs: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
        dirs.sort_by_key(|e| e.file_name());
        for d in dirs {
            let p = d.path();
            let name = d.file_name().to_string_lossy().to_string();
            let m = match std::fs::read_to_string(p.join("extension.json")).map_err(|e| e.to_string()).and_then(|t| manifest::parse(&t)) {
                Ok(m) => m,
                Err(e) => { eprintln!("extension «{name}»: {e}"); continue; }
            };
            let blocked = match reg.get(&m.id) {
                None => Some(tr_mark("no consent on record: reinstall it from the link").to_string()),
                Some(g) if g.perms != m.permissions.key() => Some(tr_mark("the permissions changed after installation: reinstall from the link to review them").to_string()),
                Some(_) => None,
            };
            let stopped = blocked.map(State::Blocked).or_else(|| reg.is_off(&m.id).then_some(State::Off));
            let code = std::fs::read_to_string(p.join(&m.main)).unwrap_or_default();
            let mut assets = HashMap::new();
            for i in m.icon.iter().chain(m.icons.values()) { if let Ok(s) = std::fs::read_to_string(p.join(i)) { assets.insert(i.clone(), s); } }
            self.add(m, &code, assets, false, Some(p), stopped);
        }
    }
}

// ---------------- execução de programas (fora do motor JS) ----------------

pub const EXEC_TIMEOUT: Duration = Duration::from_secs(120);
const OUT_CAP: usize = 2 * 1024 * 1024;

/// Roda `program` sem shell. Nunca falha: erros viram `{code:-1, ok:false, stderr}`.
pub fn run_exec(program: &str, args: &[String], cwd: &str, timeout: Duration) -> Value {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut c = Command::new(program);
    c.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C.UTF-8");
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => return serde_json::json!({"code": -1, "ok": false, "stdout": "", "stderr": tr_args("could not run «{program}»: {e}", &[("program", &program), ("e", &e)]), "timedOut": false}),
    };
    fn drain<R: Read + Send + 'static>(mut r: R) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            while let Ok(n) = r.read(&mut chunk) {
                if n == 0 { break; }
                if buf.len() < OUT_CAP { buf.extend_from_slice(&chunk[..n.min(OUT_CAP - buf.len())]); }
            }
            buf
        })
    }
    let (o, e) = (drain(child.stdout.take().unwrap()), drain(child.stderr.take().unwrap()));
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() > timeout => { timed_out = true; let _ = child.kill(); break child.wait().ok(); }
            Ok(None) => std::thread::sleep(Duration::from_millis(8)),
            Err(_) => break None,
        }
    };
    let (so, se) = (o.join().unwrap_or_default(), e.join().unwrap_or_default());
    let code = status.and_then(|s| s.code()).unwrap_or(-1);
    serde_json::json!({"code": code, "ok": code == 0 && !timed_out, "stdout": String::from_utf8_lossy(&so), "stderr": String::from_utf8_lossy(&se), "timedOut": timed_out})
}

