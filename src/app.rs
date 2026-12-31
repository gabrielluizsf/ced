//! Estado e lógica do Ced: documentos, LSP, árvore, terminais, atalhos e comandos. O desenho fica em `ui.rs`/`editor.rs`.
use crate::doc::{self, Doc};
use crate::edit::At;
use crate::highlight::Highlighter;
use crate::i18n::{tr, tr_args};
use crate::keymap::Keymap;
use crate::lang;
use crate::lsp::{self, CompItem, Lsp, LspEvent};
use crate::md::Block;
use crate::search::Hit;
use crate::settings::Settings;
use crate::term_layout::{Layout, SplitDir};
use crate::terminal::{Palette, Pane};
use crate::theme::{theme_find, Theme};
use eframe::egui::{self, Pos2};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SERVER_PORT: u16 = 5500;
pub const AUTOSAVE_MS: u64 = 800;
pub const CHANGE_MS: u64 = 250;
/// Acima disto o Ced confirma antes de abrir.
const BIG_FILE: u64 = 8 << 20;
/// Memória gasta pelo editor por byte de texto (medido em `edit::tests::bench`: 2,5 num arquivo
/// recém-aberto e 7 com tudo colorido).
const MEM_PER_BYTE: u64 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsKind { Create, Remove, Rename, Data }

pub enum Msg {
    SearchBatch { gen: u64, hits: Vec<Hit> },
    SearchDone { gen: u64 },
    DocText { path: String, idx: usize, title: String, text: String },
    Fs { paths: Vec<PathBuf>, kind: FsKind },
    ExtExec { ext: String, call: u64, result: serde_json::Value },
    ExtFetched(Result<crate::ext::install::Package, String>),
    /// Mudou um arquivo de alguma extensão.
    ExtFiles,
    /// Pedido de um agente (servidor MCP).
    Ask(crate::tasks::door::Request),
}

#[derive(Debug, Clone)]
pub struct Entry { pub name: String, pub path: String, pub is_dir: bool, pub kind: crate::icons::Kind }

pub struct Popup {
    pub path: String,
    pub idx: usize,
    pub pos: Pos2,
    pub diags: Vec<(i64, String)>,
    pub md: Vec<Block>,
    pub text: Option<(String, String)>,
    pub from_mouse: bool,
}

#[allow(dead_code)]
pub struct Completion { pub items: Vec<CompItem>, pub sel: usize, pub start: At, pub pos: Pos2 }

pub enum Req {
    Complete { path: String, at: At },
    Hover { path: String, at: At, pos: Pos2, from_mouse: bool, word: String, chain: String },
    Def { path: String },
}

pub enum PromptKind { NewFile(String), NewDir(String), Rename(String) }

pub enum ConfirmAction { Delete(String), ReloadDisk(String), CloseTerm(i32), QuitWithJobs, InstallLsp(&'static lang::Lang), SaveReadonly(String), OpenBig(String, Option<(usize, usize)>) }

pub struct PickerState { pub cwd: PathBuf, pub input: String, pub show_hidden: bool }

pub enum Modal {
    Prompt { title: String, value: String, kind: PromptKind, first: bool },
    Confirm { msg: String, ok: String, danger: bool, action: ConfirmAction },
    Error(String),
    HtmlRun(String),
    Folder(PickerState),
    Settings,
    Ext(String),
    Targets(Vec<lsp::Target>),
}

#[derive(Default)]
pub struct SearchState {
    pub open: bool,
    pub query: String,
    pub last_query: String,
    pub gen: u64,
    pub hits: Vec<Hit>,
    pub sel: usize,
    pub running: bool,
    pub changed_at: Option<Instant>,
    pub cancel: Option<Arc<AtomicBool>>,
    pub focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus { Editor, Tree, Term, Other }

/// Onde se deixa o caminho de um arquivo para o Ced abrir no próximo quadro.
pub const OPEN_FILE: &str = "ced-open-file";

pub struct App {
    pub ctx: egui::Context,
    pub s: Settings,
    pub keys: Keymap,
    pub theme: &'static Theme,
    pub pal: Palette,
    pub hl: Highlighter,
    pub root: Option<String>,
    pub docs: Vec<Doc>,
    pub active: usize,
    pub nav: Vec<(String, usize, usize)>,
    pub status: String,
    pub focus: Focus,
    pub font_size: f32,
    // árvore
    pub tree_sel: Option<String>,
    pub expanded: HashSet<String>,
    pub tree_cache: HashMap<String, Vec<Entry>>,
    pub tree_dirty_at: Option<Instant>,
    // observação de arquivos
    pub watcher: Option<RecommendedWatcher>,
    pub watched: HashSet<PathBuf>,
    // LSP
    pub servers: HashMap<u64, Lsp>,
    pub server_keys: HashMap<String, u64>,
    pub lsp_failed: HashSet<String>,
    pub lsp_x: crate::lsp_state::LspExtra,
    pub next_server: u64,
    pub lsp_rx: Receiver<LspEvent>,
    pub lsp_tx: Sender<LspEvent>,
    pub reqs: HashMap<(u64, u64), Req>,
    // terminais
    pub layout: Layout,
    pub panes: HashMap<i32, Pane>,
    pub active_term: i32,
    pub term_visible: bool,
    pub term_height: f32,
    pub drag_term: Option<i32>,
    // diálogos e overlays
    pub modal: Option<Modal>,
    pub search: SearchState,
    pub popup: Option<Popup>,
    pub comp: Option<Completion>,
    pub hover_track: Option<(String, At, Instant, bool)>,
    pub popup_rect: Option<egui::Rect>,
    pub last_cursor_pos: Option<Pos2>,
    pub capturing: Option<String>,
    pub licenses: crate::licenses::view::LicensesState,
    pub key_msg: String,
    pub icon_phase_t0: Instant,
    // infraestrutura
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub wake: Arc<dyn Fn() + Send + Sync>,
    pub focus_prev: bool,
    pub allow_close: bool,
    pub need_title: bool,
    pub ext: crate::ext_ui::ExtState,
    /// Agentes esperando uma foto da janela.
    pub shots: Vec<crate::tasks::door::Request>,
}

pub fn quote_path_for_cd(dir: &str) -> String {
    let f = lang::Flavor::native();
    match f { lang::Flavor::Sh => format!("cd {}", lang::sh_quote(dir)), lang::Flavor::Cmd => format!("cd /d {}", lang::quote(f, dir)) }
}

impl App {
    pub fn new(ctx: egui::Context, settings: Settings) -> App {
        crate::fonts::install(&ctx);
        let keys = Keymap::new(settings.keys.clone());
        let theme = theme_find(&settings.theme);
        theme.apply(&ctx);
        let (tx, rx) = channel();
        let (lsp_tx, lsp_rx) = channel();
        let c2 = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || c2.request_repaint());
        let mut app = App {
            ctx, s: settings, keys, theme, pal: Palette::from_theme(theme), hl: Highlighter::new(),
            root: None, docs: Vec::new(), active: 0, nav: Vec::new(), status: String::new(), focus: Focus::Other, font_size: 14.0,
            tree_sel: None, expanded: HashSet::new(), tree_cache: HashMap::new(), tree_dirty_at: None,
            watcher: None, watched: HashSet::new(),
            servers: HashMap::new(), server_keys: HashMap::new(), lsp_failed: HashSet::new(), lsp_x: Default::default(), next_server: 1, lsp_rx, lsp_tx, reqs: HashMap::new(),
            layout: Layout::new(), panes: HashMap::new(), active_term: 1, term_visible: false, term_height: 260.0, drag_term: None,
            modal: None, search: SearchState::default(), popup: None, comp: None, hover_track: None, popup_rect: None, last_cursor_pos: None,
            licenses: crate::licenses::view::LicensesState::new(), capturing: None, key_msg: String::new(), icon_phase_t0: Instant::now(),
            tx, rx, wake, focus_prev: true, allow_close: false, need_title: true, ext: crate::ext_ui::ExtState::new(), shots: Vec::new(),
        };
        // tradutor offline para extensões escritas em outros idiomas
        app.ext.host.set_provider(Arc::new(crate::translate::Dictionary::default()));
        app
    }

    pub fn status(&mut self, s: impl Into<String>) { self.status = s.into(); }

    pub fn error_box(&mut self, msg: impl Into<String>) { self.modal = Some(Modal::Error(msg.into())); }

    // ---------------- tema ----------------
    pub fn set_theme(&mut self, id: &str) {
        self.s.theme = theme_find(id).id.to_string();
        self.refresh_theme();
        self.s.keys = self.keys.overrides.clone();
        self.s.save();
    }

    /// Põe em uso o tema escolhido. Se a extensão dele não está carregada, vale o primeiro e a escolha continua guardada.
    pub fn refresh_theme(&mut self) {
        let t = theme_find(&self.s.theme);
        if std::ptr::eq(t, self.theme) { return; }
        self.theme = t;
        self.pal = Palette::from_theme(t);
        t.apply(&self.ctx);
    }

    pub fn save_settings(&mut self) { self.s.keys = self.keys.overrides.clone(); self.s.save(); }

    // ---------------- documentos ----------------
    pub fn cur_doc(&mut self) -> Option<&mut Doc> { let i = self.active; self.docs.get_mut(i) }

    pub fn find_doc(&self, path: &str) -> Option<usize> { self.docs.iter().position(|d| d.path == path) }

    pub fn open_doc(&mut self, path: &str) -> Option<usize> { self.open_doc_at(path, None, false) }

    /// `big_ok`: o usuário já confirmou a abertura de um arquivo que gasta muita memória.
    fn open_doc_at(&mut self, path: &str, pos: Option<(usize, usize)>, big_ok: bool) -> Option<usize> {
        let i = match self.find_doc(path) {
            Some(i) => { self.ext.front = None; self.active = i; self.focus = Focus::Editor; self.docs[i].focus_editor = true; i }
            None => {
                // um arquivo que uma extensão sabe mostrar vai para o painel dela
                if pos.is_none() && self.ext_open_file(path) { return None; }
                let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                let huge = size > BIG_FILE && !big_ok && crate::image_file::kind(path).is_none();
                let opened = huge.then(|| Doc::open_huge(path, &self.ctx).ok()).flatten();
                if huge && opened.is_none() {
                    self.ask_big(path, size, pos);
                    return None;
                }
                match opened.map_or_else(|| Doc::open(path), Ok) {
                    Ok(d) => {
                        let enc = d.enc;
                        self.ext.front = None;
                        self.docs.push(d);
                        self.active = self.docs.len() - 1;
                        self.focus = Focus::Editor;
                        self.watch_dir(&crate::platform::dir_name(path));
                        self.lsp_attach(self.active);
                        if enc.kind != crate::encoding::Kind::Utf8 { self.status(tr_args("Encoding: {name} (saving keeps it)", &[("name", &tr(enc.name()))])); }
                        self.active
                    }
                    Err(e) => { self.status(e); return None; }
                }
            }
        };
        if pos.is_some() {
            let d = &mut self.docs[i];
            if d.two_views() && d.preview { d.preview = false; }
            d.goto = pos;
        }
        Some(i)
    }

    /// Editar um arquivo grande carrega tudo: avisa quanto de memória isso gasta.
    pub fn ask_big(&mut self, path: &str, size: u64, pos: Option<(usize, usize)>) {
        self.modal = Some(Modal::Confirm {
            msg: tr_args("\"{name}\" is {mb} MB. Opened in the editor, it may take about {mem} MB of memory, and code suggestions stay off.\n\nOpen it anyway?", &[("name", &crate::platform::file_name(path)), ("mb", &(size >> 20)), ("mem", &((size * MEM_PER_BYTE) >> 20))]),
            ok: tr("Open").into(), danger: true, action: ConfirmAction::OpenBig(path.to_string(), pos),
        });
    }

    /// Abre e posiciona o cursor em (linha, coluna em caracteres), base 0.
    pub fn open_at(&mut self, path: &str, line: usize, col: usize) { self.open_doc_at(path, Some((line, col)), false); }

    /// Salvar automático: num arquivo somente leitura, pergunta uma única vez.
    pub fn save_doc(&mut self, i: usize) -> bool { self.save_doc_with(i, false, false).is_some() }

    /// `ask`: pergunta de novo mesmo que já tenha perguntado (salvar pedido pelo usuário).
    /// `None` = não salvou; `Some(true)` = salvou e já deixou um aviso na barra de status.
    fn save_doc_with(&mut self, i: usize, ask: bool, force: bool) -> Option<bool> {
        let d = self.docs.get_mut(i)?;
        match d.save_with(force) {
            Ok(()) => { let n = d.notice.take(); let noticed = n.is_some(); if let Some(n) = n { self.status = n; } Some(noticed) }
            Err(e) => {
                if crate::fsops::is_readonly(Path::new(&d.path)) && (ask || !d.ro_asked) && self.modal.is_none() {
                    d.ro_asked = true;
                    self.modal = Some(Modal::Confirm {
                        msg: tr_args("\"{name}\" is read-only. Write it anyway?\n\nIt stays read-only afterwards.", &[("name", &d.name())]),
                        ok: tr("Write").into(), danger: true, action: ConfirmAction::SaveReadonly(d.path.clone()),
                    });
                }
                self.status = e;
                None
            }
        }
    }

    pub fn save_all(&mut self) {
        for i in 0..self.docs.len() { if self.docs[i].dirty { self.save_doc(i); } }
    }

    pub fn close_doc(&mut self, i: usize, save: bool) {
        if i >= self.docs.len() { return; }
        if save && self.docs[i].dirty {
            // a pergunta do somente leitura precisa do documento aberto; fechar de novo descarta as alterações
            let asked = self.docs[i].ro_asked;
            if !self.save_doc(i) && !asked && self.docs[i].ro_asked { return; }
        }
        self.lsp_detach(i);
        self.popup = None;
        self.comp = None;
        // quem reabre o arquivo volta para o mesmo lugar
        let (id, sel) = (crate::editor::text_id(&self.docs[i]), self.docs[i].field.sel);
        self.ctx.data_mut(|m| m.insert_temp(id, sel));
        self.docs.remove(i);
        if self.active >= self.docs.len() && !self.docs.is_empty() { self.active = self.docs.len() - 1; }
        if i < self.active { self.active -= 1; }
        if let Some(d) = self.docs.get_mut(self.active) { d.focus_editor = true; }
    }

    pub fn docs_path_changed(&mut self, from: &str, to: &str) {
        for i in 0..self.docs.len() {
            let p = self.docs[i].path.clone();
            if Path::new(&p).starts_with(from) {
                let np = format!("{}{}", to, &p[from.len()..]);
                self.lsp_detach(i);
                self.docs[i].set_path(&np);
                self.lsp_attach(i);
            }
        }
    }

    // ---------------- pasta aberta ----------------
    pub fn set_root(&mut self, path: &str) {
        let path = crate::settings::canonical(path);
        self.servers.clear();
        self.server_keys.clear();
        self.lsp_failed.clear();
        self.lsp_x = Default::default();
        self.reqs.clear();
        for d in &mut self.docs { d.server = None; d.opened = false; d.diags.clear(); }
        self.watcher = None;
        self.watched.clear();
        self.tree_cache.clear();
        self.expanded.clear();
        self.tree_sel = None;
        self.root = Some(path.clone());
        self.ensure_watcher();
        self.watch_dir(&path);
        self.s.add_recent(&path);
        self.save_settings();
        self.need_title = true;
        self.ext_root_changed();
        for i in 0..self.docs.len() { self.lsp_attach(i); }
        let cd = crate::terminal::typed(cfg!(windows), &quote_path_for_cd(&path));
        // um terminal ocupado receberia o texto dentro do programa que está rodando
        for p in self.panes.values() { if p.started() && p.jobs().is_empty() { p.write(cd.clone()); } }
        self.status(tr_args("Folder opened: {path}", &[("path", &path)]));
    }

    // ---------------- observação de arquivos ----------------
    fn ensure_watcher(&mut self) {
        if self.watcher.is_some() { return; }
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            use notify::event::ModifyKind;
            let kind = match ev.kind {
                EventKind::Create(_) => FsKind::Create,
                EventKind::Remove(_) => FsKind::Remove,
                EventKind::Modify(ModifyKind::Name(_)) => FsKind::Rename,
                EventKind::Modify(_) => FsKind::Data,
                _ => return,
            };
            let _ = tx.send(Msg::Fs { paths: ev.paths, kind });
            wake();
        });
        self.watcher = w.ok();
    }

    pub fn watch_dir(&mut self, dir: &str) {
        self.ensure_watcher();
        let p = PathBuf::from(dir);
        if self.watched.contains(&p) { return; }
        if let Some(w) = self.watcher.as_mut() {
            if w.watch(&p, RecursiveMode::NonRecursive).is_ok() { self.watched.insert(p); }
        }
    }

    fn on_fs(&mut self, paths: Vec<PathBuf>, kind: FsKind) {
        let now = Instant::now();
        for p in &paths {
            if crate::fsops::is_temp_path(p) { continue; } // temporário do salvar atômico (rfs_br)
            let ps = p.to_string_lossy().into_owned();
            if let Some(i) = self.find_doc(&ps) {
                if kind != FsKind::Remove && !self.docs[i].is_self_save() { self.docs[i].reload_at = Some(now + Duration::from_millis(150)); }
            }
            if kind != FsKind::Data {
                if let Some(parent) = p.parent() { if self.watched.contains(parent) { self.tree_dirty_at = Some(now + Duration::from_millis(150)); } }
            }
        }
    }

    // ---------------- LSP ----------------
    pub fn lsp_key(l: &lang::Lang, root: &str) -> String { format!("{}|{}", l.lsp_cmd, root) }

    pub fn lsp_attach(&mut self, i: usize) {
        let Some(root) = self.root.clone() else { return };
        let Some(d) = self.docs.get(i) else { return };
        // o servidor recebe o texto inteiro a cada pausa: num arquivo destes travaria os dois
        if d.huge.is_some() || d.text.len() as u64 > BIG_FILE { return; }
        let Some(l) = lang::detect(&d.path) else { return };
        // fonte de classe Java tirado de um .jar: só leitura, sem servidor
        if Path::new(&d.path).starts_with(crate::lsp_state::virtual_dir()) { return; }
        let key = Self::lsp_key(l, &root);
        if self.lsp_failed.contains(&key) { return; }
        let Some(sid) = self.lsp_server_for(l, &root, &key) else { return };
        self.docs[i].server = Some(sid);
        self.lsp_open_if_ready(i);
    }

    pub fn lsp_open_if_ready(&mut self, i: usize) {
        let Some(sid) = self.docs[i].server else { return };
        let Some(s) = self.servers.get(&sid) else { return };
        if !s.is_ready() || self.docs[i].opened { return; }
        let d = &self.docs[i];
        s.did_open(&d.uri, lang::lsp_id(lang::detect(&d.path), &d.path), d.version, &d.text);
        self.docs[i].opened = true;
    }

    pub fn lsp_detach(&mut self, i: usize) {
        let Some(d) = self.docs.get_mut(i) else { return };
        if d.opened { if let Some(s) = d.server.and_then(|sid| self.servers.get(&sid)) { s.did_close(&d.uri); } }
        d.opened = false;
        d.server = None;
        d.diags.clear();
    }

    /// Envia um pedido de posição ao servidor do documento `i`. `at` = (linha, coluna em caracteres).
    pub fn lsp_request(&mut self, i: usize, method: &str, at: At, req: Req) -> bool {
        let Some(d) = self.docs.get(i) else { return false };
        let (Some(sid), true) = (d.server, d.opened) else { return false };
        let Some(s) = self.servers.get(&sid) else { return false };
        if !s.is_ready() { return false; }
        let id = s.request_pos(method, &d.uri, at.0, lsp::utf16_col(d.text.line(at.0), at.1));
        self.reqs.insert((sid, id), req);
        true
    }

    fn on_lsp(&mut self, ev: LspEvent) {
        use crate::lsp::Event;
        match ev.ev {
            Event::Ready => {
                for i in 0..self.docs.len() { if self.docs[i].server == Some(ev.server) { self.lsp_open_if_ready(i); } }
            }
            Event::Diagnostics { uri, diags } => {
                if let Some(d) = self.docs.iter_mut().find(|d| d.uri == uri) {
                    d.diags = diags.iter().filter_map(lsp::parse_diag).collect();
                }
            }
            Event::Message { kind, text } => { if kind <= 2 { self.status(format!("LSP: {text}")); } }
            Event::Exited => self.lsp_exited(ev.server),
            Event::Reply { id, result } => {
                if self.lsp_extra_reply(ev.server, id, &result) { return; }
                let Some(req) = self.reqs.remove(&(ev.server, id)) else { return };
                self.on_reply(req, result);
            }
        }
    }

    fn on_reply(&mut self, req: Req, result: Result<serde_json::Value, String>) {
        match req {
            Req::Complete { path, at } => {
                let Ok(v) = result else { return };
                let items = lsp::parse_completion(&v);
                let Some(i) = self.find_doc(&path) else { return };
                if items.is_empty() { self.status(tr("No suggestions")); return; }
                let start = doc::ident_range(self.docs[i].text.line(at.0), at.1.saturating_sub(1)).filter(|r| r.1 == at.1).map_or(at.1, |r| r.0);
                self.comp = Some(Completion { items, sel: 0, start: (at.0, start), pos: Pos2::ZERO });
            }
            Req::Hover { path, at, pos, from_mouse, word, chain } => {
                let md = result.ok().map(|v| lsp::hover_markdown(&v)).unwrap_or_default();
                let Some(i) = self.find_doc(&path) else { return };
                let diags = self.diags_at(i, at);
                if !md.trim().is_empty() {
                    self.popup = Some(Popup { path, idx: i, pos, diags, md: crate::md::parse(&md), text: None, from_mouse });
                } else if let Some((argv, title)) = lang::detect(&path).and_then(|l| lang::doc_fallback_argv(l, &word, &chain)) {
                    self.popup = Some(Popup { path: path.clone(), idx: i, pos, diags, md: vec![], text: None, from_mouse });
                    let (tx, wake) = (self.tx.clone(), self.wake.clone());
                    std::thread::spawn(move || {
                        let mut c = std::process::Command::new(&argv[0]);
                        c.args(&argv[1..]).stdin(std::process::Stdio::null());
                        crate::platform::quiet(&mut c);
                        if let Ok(o) = c.output() {
                            let mut t = String::from_utf8_lossy(&o.stdout).into_owned();
                            if t.chars().count() > 6000 { t = t.chars().take(6000).collect::<String>() + "\n…"; }
                            if !t.trim().is_empty() { let _ = tx.send(Msg::DocText { path, idx: i, title: title.to_string(), text: t }); wake(); }
                        }
                    });
                } else if !diags.is_empty() {
                    self.popup = Some(Popup { path, idx: i, pos, diags, md: vec![], text: None, from_mouse });
                } else if !from_mouse {
                    self.status(tr("No documentation for this symbol"));
                }
            }
            Req::Def { path } => self.def_reply(path, result),
        }
    }

    pub fn diags_at(&self, i: usize, at: At) -> Vec<(i64, String)> {
        let d = &self.docs[i];
        d.diags.iter().filter(|g| { let (a, b) = doc::diag_range(&d.text, g); a <= at && at < b })
            .map(|g| (g.sev, if g.src.is_empty() { g.msg.clone() } else { format!("{} ({})", g.msg, g.src) })).collect()
    }

    pub fn jump_to(&mut self, from: &str, t: &lsp::Target) {
        if self.jump_virtual(from, t) { return; }
        let (line, col16) = (t.line, t.col);
        if let Some(d) = self.docs.iter().find(|d| d.path == from) { self.nav.push((from.to_string(), d.cursor.0, d.cursor.1)); }
        let col = match doc::Doc::open(&t.path) { _ if self.find_doc(&t.path).is_some() => {
            let d = &self.docs[self.find_doc(&t.path).unwrap()];
            lsp::char_col(d.text.line(line), col16)
        } Ok(d) => lsp::char_col(d.text.line(line), col16), Err(_) => col16 };
        self.open_at(&t.path, line, col);
    }

    pub fn nav_back(&mut self) {
        if let Some((p, l, c)) = self.nav.pop() { self.open_at(&p, l, c); } else { self.status(tr("No previous position")); }
    }

    // ---------------- árvore ----------------
    pub fn load_dir(&mut self, dir: &str) {
        if self.tree_cache.contains_key(dir) { return; }
        let mut v: Vec<Entry> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == ".git" || name.starts_with(crate::fsops::TEMP_PREFIX) { continue; }
                let path = e.path();
                let is_dir = path.is_dir();
                let ps = path.to_string_lossy().into_owned();
                let kind = crate::icons::kind_for(&ps, is_dir, false);
                v.push(Entry { name, path: ps, is_dir, kind });
            }
        }
        v.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        self.watch_dir(dir);
        self.tree_cache.insert(dir.to_string(), v);
    }

    pub fn refresh_tree(&mut self) { self.tree_cache.clear(); self.tree_dirty_at = None; }

    /// Pasta de destino para criar itens: a selecionada, a pasta do arquivo selecionado ou a raiz.
    pub fn target_dir(&self) -> Option<String> {
        if let Some(sel) = &self.tree_sel {
            if Path::new(sel).is_dir() { return Some(sel.clone()); }
            return Some(crate::platform::dir_name(sel));
        }
        self.root.clone()
    }

    pub fn tree_new(&mut self, is_dir: bool) {
        if self.root.is_none() { self.status(tr("Open a folder first")); return; }
        let Some(dir) = self.target_dir() else { return };
        let kind = if is_dir { PromptKind::NewDir(dir) } else { PromptKind::NewFile(dir) };
        self.modal = Some(Modal::Prompt { title: if is_dir { tr("New folder").into() } else { tr("New file").into() }, value: String::new(), kind, first: true });
    }

    pub fn tree_rename(&mut self) {
        let Some(p) = self.tree_sel.clone() else { return };
        self.modal = Some(Modal::Prompt { title: tr("Rename").into(), value: crate::platform::file_name(&p), kind: PromptKind::Rename(p), first: true });
    }

    pub fn tree_delete(&mut self) {
        let Some(p) = self.tree_sel.clone() else { return };
        self.modal = Some(Modal::Confirm { msg: tr_args("Delete '{name}' permanently?", &[("name", &crate::platform::file_name(&p))]), ok: tr("Delete").into(), danger: true, action: ConfirmAction::Delete(p) });
    }

    pub fn finish_prompt(&mut self, kind: PromptKind, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() { return; }
        match kind {
            PromptKind::NewFile(dir) | PromptKind::NewDir(dir) if false => { let _ = dir; }
            PromptKind::NewFile(dir) => {
                let p = Path::new(&dir).join(&name);
                match crate::fsops::create_file(&p) {
                    Ok(()) => { self.refresh_tree(); self.expanded.insert(dir); self.open_doc(&p.to_string_lossy()); }
                    Err(e) => self.error_box(e.to_string()),
                }
            }
            PromptKind::NewDir(dir) => {
                match crate::fsops::create_dir(&Path::new(&dir).join(&name)) {
                    Ok(()) => { self.refresh_tree(); self.expanded.insert(dir); }
                    Err(e) => self.error_box(e.to_string()),
                }
            }
            PromptKind::Rename(from) => {
                if name == crate::platform::file_name(&from) { return; }
                let to = Path::new(&crate::platform::dir_name(&from)).join(&name);
                match crate::fsops::rename(Path::new(&from), &to) {
                    Ok(()) => {
                        let to_s = to.to_string_lossy().into_owned();
                        self.docs_path_changed(&from, &to_s);
                        let moved: Vec<String> = self.expanded.iter().filter(|e| Path::new(e).starts_with(&from)).cloned().collect();
                        for e in moved { self.expanded.remove(&e); self.expanded.insert(format!("{}{}", to_s, &e[from.len()..])); }
                        self.tree_sel = Some(to_s);
                        self.refresh_tree();
                    }
                    Err(e) => self.error_box(e.to_string()),
                }
            }
        }
    }

    pub fn delete_path(&mut self, p: &str) {
        match crate::fsops::remove_all(Path::new(p)) {
            Ok(()) => {
                let mut i = 0;
                while i < self.docs.len() { if Path::new(&self.docs[i].path).starts_with(p) { self.close_doc(i, false); } else { i += 1; } }
                self.tree_sel = None;
                self.refresh_tree();
            }
            Err(e) => self.error_box(e.to_string()),
        }
    }

    // ---------------- terminais ----------------
    pub fn term_cwd(&self) -> String {
        self.root.clone().unwrap_or_else(|| crate::platform::home_dir().to_string_lossy().into_owned())
    }

    pub fn ensure_panes(&mut self) {
        for id in self.layout.leaves() { self.panes.entry(id).or_insert_with(|| Pane::new(id)); }
        if !self.layout.has(self.active_term) { self.active_term = self.layout.leaves().first().copied().unwrap_or(1); }
    }

    pub fn term_start(&mut self, id: i32) {
        self.ensure_panes();
        let (cwd, wake) = (self.term_cwd(), self.wake.clone());
        if let Some(p) = self.panes.get_mut(&id) {
            if !p.started() { if let Err(e) = p.start(&cwd, wake) { self.status = format!("Terminal: {e}"); } }
        }
    }

    pub fn term_focus(&mut self, id: i32) {
        self.active_term = id;
        self.term_start(id);
        if let Some(p) = self.panes.get_mut(&id) { p.want_focus = true; }
        self.focus = Focus::Term;
    }

    pub fn term_toggle(&mut self) {
        if self.term_visible {
            self.term_visible = false;
            if let Some(d) = self.cur_doc() { d.focus_editor = true; }
            self.focus = Focus::Editor;
        } else {
            self.term_visible = true;
            self.ensure_panes();
            self.term_focus(self.active_term);
        }
    }

    pub fn term_cycle(&mut self, dir: i32) {
        if !self.term_visible { self.term_toggle(); return; }
        self.ensure_panes();
        let ids = self.layout.leaves();
        if ids.is_empty() { return; }
        let target = if self.focus != Focus::Term {
            if ids.contains(&self.active_term) { self.active_term } else { ids[0] }
        } else {
            let cur = ids.iter().position(|i| *i == self.active_term).unwrap_or(0) as i32;
            ids[(cur + dir).rem_euclid(ids.len() as i32) as usize]
        };
        self.term_focus(target);
    }

    pub fn term_split(&mut self, id: i32, dir: SplitDir) {
        if let Some(n) = self.layout.split(id, dir) { self.ensure_panes(); self.term_focus(n); }
    }

    /// Pede para fechar; avisa se houver processos rodando.
    pub fn term_close_request(&mut self, id: i32) {
        let jobs = self.panes.get(&id).map(|p| p.jobs()).unwrap_or_default();
        if jobs.is_empty() { self.term_close(id); return; }
        self.modal = Some(Modal::Confirm { msg: Self::jobs_msg(&jobs, tr("Close this terminal")), ok: tr("Close anyway").into(), danger: true, action: ConfirmAction::CloseTerm(id) });
    }

    pub fn jobs_msg(jobs: &[String], action: &str) -> String {
        let mut m = String::from(tr("There are still processes running in the terminal:\n\n"));
        for j in jobs.iter().take(6) { m.push_str(&format!("  •  {j}\n")); }
        if jobs.len() > 6 { m.push_str(&tr_args("  …and {n} more\n", &[("n", &(jobs.len() - 6))])); }
        m.push_str(&tr_args("\n{action} will end these processes.", &[("action", &action)]));
        m
    }

    pub fn term_close(&mut self, id: i32) {
        if self.layout.count() > 1 {
            if self.layout.remove(id) {
                self.panes.remove(&id);
                self.ensure_panes();
                let next = self.layout.leaves()[0];
                self.term_focus(next);
            }
        } else {
            if let Some(p) = self.panes.get_mut(&id) { p.shutdown(); }
            self.term_visible = false;
            self.focus = Focus::Editor;
            if let Some(d) = self.cur_doc() { d.focus_editor = true; }
        }
    }

    pub fn all_jobs(&self) -> Vec<String> { self.panes.values().flat_map(|p| p.jobs()).collect() }

    pub fn term_exec(&mut self, cmd: &str) {
        self.term_visible = true;
        self.ensure_panes();
        let (cwd, wake, id) = (self.term_cwd(), self.wake.clone(), self.active_term);
        if let Some(p) = self.panes.get_mut(&id) {
            if let Err(e) = p.exec(cmd, &cwd, wake) { self.status = format!("Terminal: {e}"); }
        }
    }

    // ---------------- testes do projeto ----------------
    /// Roda os testes do projeto: uma suíte por linguagem detectada na pasta (cada uma em seu terminal).
    /// Sem suítes e com arquivo aberto, cai no teste do arquivo atual.
    pub fn do_test(&mut self) {
        let Some(root) = self.root.clone() else { self.do_run(true); return; };
        let suites = crate::suites::discover(crate::lang::Flavor::native(), &root);
        if suites.is_empty() {
            if self.docs.is_empty() { self.status(tr("No test suite found in this project")); } else { self.do_run(true); }
            return;
        }
        for i in 0..self.docs.len() { if self.docs[i].dirty { self.save_doc(i); } }
        self.run_suites(&root, &suites);
    }

    pub fn run_suites(&mut self, root: &str, suites: &[crate::suites::Suite]) {
        self.term_visible = true;
        self.ensure_panes();
        // garante um terminal por suíte, dividindo o último
        let dir = SplitDir::Right;
        while self.layout.count() < suites.len() {
            let last = *self.layout.leaves().last().unwrap();
            if self.layout.split(last, dir).is_none() { break; }
        }
        self.ensure_panes();
        let (wake, ids) = (self.wake.clone(), self.layout.leaves());
        for (id, st) in ids.iter().zip(suites) {
            if let Some(p) = self.panes.get_mut(id) {
                p.label = st.label(root);
                if let Err(e) = p.exec(&st.cmd, &st.dir, wake.clone()) { self.status = format!("Terminal: {e}"); }
            }
        }
        self.status(tr_args("Testing: {suites}", &[("suites", &suites.iter().map(|s| s.label(root)).collect::<Vec<_>>().join(" + "))]));
    }

    // ---------------- comandos ----------------
    pub fn do_run(&mut self, test: bool) {
        let i = self.active;
        let Some(d) = self.docs.get(i) else { self.status(tr("No file open")); return; };
        let path = d.path.clone();
        if d.dirty && !self.save_doc(i) { return; }
        let Some(l) = lang::detect(&path) else { self.status(tr_args("Unrecognized language: {path}", &[("path", &path)])); return; };
        if !test && l.id == lang::LangId::Html { self.modal = Some(Modal::HtmlRun(path)); return; }
        let cmd = if test { lang::test_command(l, &path) } else { lang::run_command(l, &path) };
        match cmd {
            Some(c) => self.term_exec(&c),
            None => self.status(tr_args(if test { "{lang} has no test command" } else { "{lang} has no run command" }, &[("lang", &l.name)])),
        }
    }

    pub fn install_lsp(&mut self, l: &'static lang::Lang) {
        let Some(script) = lang::lsp_install_script(l) else { return };
        // grava o script numa pasta temporária e roda no terminal (o dev acompanha o progresso)
        let p = std::env::temp_dir().join(format!("ced-install-{}.{}", l.lsp_id, if cfg!(windows) { "ps1" } else { "sh" }));
        if crate::fsops::write_text(&p, &script).is_err() { self.status(tr("Could not write the installer")); return; }
        let file = lang::quote(lang::Flavor::native(), &p.to_string_lossy());
        self.term_exec(&if cfg!(windows) { format!("powershell -NoProfile -ExecutionPolicy Bypass -File {file}") } else { format!("sh {file}") });
        self.status(tr_args("Installing the {lang} server…", &[("lang", &l.name)]));
    }

    pub fn run_command(&mut self, id: &str) {
        match id {
            "term_toggle" => if self.root.is_some() { self.term_toggle() },
            "fullscreen" => crate::fullscreen::toggle(&self.ctx),
            "term_next" => if self.root.is_some() { self.term_cycle(1) },
            "term_prev" => if self.root.is_some() { self.term_cycle(-1) },
            "run" => self.do_run(false),
            "test" => self.do_test(),
            "search" => if self.root.is_some() { self.search_show() } else { self.status(tr("Open a folder first")) },
            "open_folder" => self.open_folder_dialog(),
            "save" => { let i = self.active; if i < self.docs.len() && self.save_doc_with(i, true, false) == Some(false) { self.status(tr("Saved")); } }
            "close_tab" => match self.ext_front() { Some(k) => self.ext_undock(&k), None => { let i = self.active; self.close_doc(i, true); } },
            "complete" => self.do_complete(),
            "definition" => self.definition_at_cursor(),
            "docs" | "docs_alt" => self.do_docs(),
            "nav_back" => self.nav_back(),
            "md_preview" => match self.cur_doc() {
                Some(d) if d.two_views() => { d.preview = !d.preview; d.focus_editor = !d.preview; }
                _ => self.status(tr("Open a Markdown file (.md) to toggle the preview")),
            },
            _ => {}
        }
    }

    pub fn open_folder_dialog(&mut self) {
        let start = self.root.clone().or_else(|| self.s.recent.first().and_then(|r| Path::new(r).parent().map(|p| p.to_string_lossy().into_owned())))
            .map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(crate::platform::home_dir);
        self.modal = Some(Modal::Folder(PickerState { input: start.to_string_lossy().into_owned(), cwd: start, show_hidden: false }));
    }

    pub fn cursor_at(&self) -> At { self.docs.get(self.active).map_or((0, 0), |d| d.cursor) }

    pub fn do_complete(&mut self) {
        let i = self.active;
        if i >= self.docs.len() { return; }
        let at = self.cursor_at();
        let path = self.docs[i].path.clone();
        if !self.lsp_request(i, "textDocument/completion", at, Req::Complete { path, at }) { self.status(tr("No language server for this file")); }
    }

    pub fn definition_at_cursor(&mut self) { self.definition_at(self.cursor_at()); }

    pub fn definition_at(&mut self, at: At) { self.def_start(at); }

    /// Documentação/erros do símbolo. `pos` é onde mostrar o popup.
    pub fn docs_at(&mut self, at: At, pos: Pos2, from_mouse: bool) {
        let i = self.active;
        if i >= self.docs.len() { return; }
        let path = self.docs[i].path.clone();
        let line = self.docs[i].text.line(at.0);
        let word = doc::ident_range(line, at.1).map(|(a, b)| line.chars().skip(a).take(b - a).collect::<String>()).unwrap_or_default();
        let chain = doc::chain_at(line, at.1);
        let diags = self.diags_at(i, at);
        let req = Req::Hover { path: path.clone(), at, pos, from_mouse, word, chain };
        if !self.lsp_request(i, "textDocument/hover", at, req) {
            if !diags.is_empty() { self.popup = Some(Popup { path, idx: i, pos, diags, md: vec![], text: None, from_mouse }); }
            else if !from_mouse { self.status(tr("No language server for this file")); }
        }
    }

    pub fn do_docs(&mut self) {
        let at = self.cursor_at();
        let pos = self.comp.as_ref().map(|c| c.pos).unwrap_or(Pos2::new(300.0, 200.0));
        let pos = self.last_cursor_pos.unwrap_or(pos);
        self.docs_at(at, pos, false);
    }

    // ---------------- busca ----------------
    pub fn search_show(&mut self) {
        self.search.open = true;
        self.search.focus = true;
        self.search.sel = 0;
        self.start_search();
    }

    pub fn start_search(&mut self) {
        let Some(root) = self.root.clone() else { return };
        if let Some(c) = &self.search.cancel { c.store(true, std::sync::atomic::Ordering::Relaxed); }
        let cancel = Arc::new(AtomicBool::new(false));
        self.search.cancel = Some(cancel.clone());
        self.search.gen += 1;
        self.search.hits.clear();
        self.search.sel = 0;
        self.search.running = true;
        self.search.last_query = self.search.query.clone();
        let (gen, q, tx, wake) = (self.search.gen, self.search.query.clone(), self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            crate::search::run(&root, &q, 200, &cancel, &mut |hits| { let ok = tx.send(Msg::SearchBatch { gen, hits }).is_ok(); wake(); ok });
            let _ = tx.send(Msg::SearchDone { gen });
            wake();
        });
    }

    pub fn search_close(&mut self) {
        self.search.open = false;
        if let Some(c) = &self.search.cancel { c.store(true, std::sync::atomic::Ordering::Relaxed); }
        if let Some(d) = self.cur_doc() { d.focus_editor = true; }
    }

    // ---------------- ciclo ----------------
    /// Mensagens de threads, eventos de LSP, temporizadores. Chamado a cada quadro.
    pub fn tick(&mut self) {
        while let Ok(ev) = self.lsp_rx.try_recv() { self.on_lsp(ev); }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::SearchBatch { gen, hits } => if gen == self.search.gen { self.search.hits.extend(hits); },
                Msg::SearchDone { gen } => if gen == self.search.gen { self.search.running = false; },
                Msg::DocText { path, idx, title, text } => {
                    if let Some(p) = self.popup.as_mut() { if p.path == path && p.idx == idx { p.text = Some((title, text)); } }
                }
                Msg::Fs { paths, kind } => { self.ext_fs_event(); self.on_fs(paths, kind) }
                Msg::ExtExec { ext, call, result } => self.ext_msg_exec(&ext, call, &result),
                Msg::ExtFetched(r) => self.ext_fetched(r),
                Msg::ExtFiles => self.ext_live_event(),
                Msg::Ask(r) => self.on_ask(r),
            }
        }
        self.ext_tick();
        self.def_tick();
        // uma parte da interface pediu para abrir um arquivo
        if let Some(p) = self.ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::new(OPEN_FILE))) { self.open_doc(&p); }
        let dropped: Vec<String> = self.ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.as_ref()).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect());
        for p in dropped { self.open_doc(&crate::settings::canonical(&p)); }
        let now = Instant::now();
        if self.tree_dirty_at.is_some_and(|t| now >= t) { self.refresh_tree(); }
        // pastas expandidas passam a ser observadas
        let exp: Vec<String> = self.expanded.iter().cloned().collect();
        for e in exp { self.watch_dir(&e); }
        // temporizadores por documento
        for i in 0..self.docs.len() {
            if self.docs[i].dirty && self.docs[i].last_edit.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(AUTOSAVE_MS)) { self.save_doc(i); }
            if self.docs[i].change_at.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(CHANGE_MS)) {
                self.docs[i].change_at = None;
                let d = &self.docs[i];
                if let (true, Some(s)) = (d.opened, d.server.and_then(|sid| self.servers.get(&sid))) { s.did_change(&d.uri, d.version, &d.text); }
            }
            if self.docs[i].reload_at.is_some_and(|t| now >= t) { self.docs[i].reload_at = None; self.reload_doc(i); }
        }
        // terminais
        let pal = self.pal.clone();
        let mut clip = None;
        for p in self.panes.values_mut() { if let Some(c) = p.poll(&pal) { clip = Some(c); } }
        if let Some(c) = clip { self.ctx.copy_text(c); }
        // busca: reinicia depois de uma pausa na digitação
        if self.search.open && self.search.query != self.search.last_query && self.search.changed_at.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(120)) {
            self.search.changed_at = None;
            self.start_search();
        }
    }

    pub fn needs_repaint_soon(&self) -> bool {
        self.lsp_x.busy() || self.docs.iter().any(|d| d.dirty || d.change_at.is_some() || d.reload_at.is_some())
            || self.panes.values().any(|p| p.has_pending())
            || self.tree_dirty_at.is_some() || self.search.changed_at.is_some() || self.search.running
            || self.hover_track.as_ref().is_some_and(|h| !h.3) || self.ext.host.translating()
    }

    fn reload_doc(&mut self, i: usize) {
        if let Some(v) = &mut self.docs[i].huge { v.reload(&self.ctx); return; }
        if self.docs[i].is_picture() { if let Some(v) = &mut self.docs[i].image { v.reload(); } return; }
        let path = self.docs[i].path.clone();
        let Ok((txt, enc)) = crate::fsops::read_any(Path::new(&path)) else { return };
        if txt == *self.docs[i].text { self.docs[i].enc = enc; return; }
        if self.docs[i].dirty {
            self.modal = Some(Modal::Confirm {
                msg: tr_args("The file \"{name}\" changed on disk. Reload and discard your local changes?", &[("name", &crate::platform::file_name(&path))]),
                ok: tr("Reload").into(), danger: true, action: ConfirmAction::ReloadDisk(path),
            });
            return;
        }
        self.docs[i].apply_external(txt);
        self.docs[i].enc = enc;
        let d = &self.docs[i];
        if let (true, Some(s)) = (d.opened, d.server.and_then(|sid| self.servers.get(&sid))) { s.did_change(&d.uri, d.version, &d.text); }
        self.status(tr_args("Reloaded: {path}", &[("path", &path)]));
    }

    pub fn confirm_ok(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::Delete(p) => self.delete_path(&p),
            ConfirmAction::ReloadDisk(path) => {
                if let (Some(i), Ok((txt, enc))) = (self.find_doc(&path), crate::fsops::read_any(Path::new(&path))) {
                    self.docs[i].apply_external(txt);
                    self.docs[i].enc = enc;
                    let d = &self.docs[i];
                    if let (true, Some(s)) = (d.opened, d.server.and_then(|sid| self.servers.get(&sid))) { s.did_change(&d.uri, d.version, &d.text); }
                }
            }
            ConfirmAction::CloseTerm(id) => self.term_close(id),
            ConfirmAction::QuitWithJobs => { self.allow_close = true; self.ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            ConfirmAction::InstallLsp(l) => self.install_lsp(l),
            ConfirmAction::SaveReadonly(path) => { if let Some(i) = self.find_doc(&path) { if self.save_doc_with(i, false, true).is_some() { self.status(tr("Saved")); } } }
            ConfirmAction::OpenBig(path, pos) => { if let Some(i) = self.find_doc(&path) { self.close_doc(i, true); } self.open_doc_at(&path, pos, true); }
        }
    }
}
