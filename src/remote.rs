//! O que um agente de IA pode pedir ao editor aberto (chega pelo servidor MCP).
//! Nada aqui digita em terminal ocupado: o agente não responde por você nem comanda outro agente.

use crate::app::*;
use crate::doc::Doc;
use crate::i18n::{tr, tr_args};
use crate::tasks::door::{listen, Request};
use crate::{lang, machine, theme_list};
use serde_json::{json, Value};
use std::path::Path;

const AGENTS: &str = "agents/main";
const MAX_SELECTION: usize = 20_000;
const MAX_PROBLEMS: usize = 200;
const MAX_PANES: usize = 6;

fn arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> { a.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| tr_args("missing: {name}", &[("name", &k)])) }

impl App {
    pub fn listen_agents(&self) {
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        listen(move |r| { let _ = tx.send(Msg::Ask(r)); wake(); });
    }

    pub fn on_ask(&mut self, r: Request) {
        // o teclado continua onde o usuário estava
        let focus = self.focus;
        let done = self.asked(&r.op, &r.args);
        self.focus = focus;
        if focus != Focus::Editor { if let Some(d) = self.cur_doc() { d.focus_editor = false; } }
        r.answer(done);
        self.ctx.request_repaint();
    }

    pub fn asked(&mut self, op: &str, a: &Value) -> Result<Value, String> {
        let ok = |s: String| Ok(Value::String(s));
        match op {
            "agents" => self.show_agents(),
            "state" => Ok(self.remote_state()),
            "problems" => {
                let only = match a.get("path").and_then(Value::as_str) { Some(p) => Some(self.full_path(p)), None => None };
                Ok(self.remote_problems(only.as_deref()))
            }
            "open" => {
                let path = self.full_path(arg(a, "path")?);
                if !Path::new(&path).is_file() { return Err(tr_args("File not found: {file}", &[("file", &path)])); }
                let n = |k: &str| a.get(k).and_then(Value::as_u64).unwrap_or(1).clamp(1, 100_000_000) as usize - 1;
                if a.get("line").is_some() { self.open_at(&path, n("line"), n("column")); } else { self.open_doc(&path); }
                if self.find_doc(&path).is_none() { return Err(tr("Ced is asking the user about this file").into()); }
                ok(format!("open: {path}"))
            }
            "close" => {
                let path = self.full_path(arg(a, "path")?);
                let i = self.find_doc(&path).ok_or_else(|| tr_args("File not open: {file}", &[("file", &path)]))?;
                if self.docs[i].dirty && !self.save_doc(i) { return Err(tr("the file could not be saved, so it stays open").into()); }
                self.close_doc(i, false);
                ok(format!("closed: {path}"))
            }
            "folder" => {
                let path = self.full_path(arg(a, "path")?);
                if !Path::new(&path).is_dir() { return Err(tr("The folder no longer exists").into()); }
                self.save_all();
                self.set_root(&path);
                ok(format!("folder: {path}"))
            }
            "search" => {
                if self.root.is_none() { return Err(tr("Open a folder first").into()); }
                self.search.query = arg(a, "text")?.chars().take(500).collect();
                self.search_show();
                ok("search shown to the user".into())
            }
            "theme" => {
                let id = arg(a, "name")?;
                if theme_list::known(id).is_none() { return Err(tr_args("unknown theme «{name}» (available: {list})", &[("name", &id), ("list", &theme_list::all().iter().map(|t| t.id).collect::<Vec<_>>().join(", "))])); }
                self.set_theme(id);
                self.save_settings();
                ok(format!("theme: {id}"))
            }
            "extension" => {
                if self.ext.review.is_some() { return Err(tr("the user is still deciding about another extension").into()); }
                let path = self.full_path(arg(a, "path")?);
                self.ext_fetched(Ok(crate::ext::install::package_from_dir(Path::new(&path))?));
                if self.ext.review.is_none() { return Err(self.ext.msg.clone()); }
                ok("Ced is showing the permissions; the user decides whether to install it".into())
            }
            "message" => { let t = crate::agents::clean::one_line(arg(a, "text")?, 200); self.status(t); ok("shown".into()) }
            "run" => self.remote_run(arg(a, "what")? == "tests"),
            _ => Err(tr_args("unknown operation: {name}", &[("name", &op)])),
        }
    }

    /// Abre a aba Agents. Se o usuário está escrevendo num arquivo, ela aparece sem tomar o lugar dele.
    fn show_agents(&mut self) -> Result<Value, String> {
        if !self.ext.host.panels().iter().any(|p| p.key == AGENTS) { return Err(tr("the Agents extension is off").into()); }
        if self.ext.host.is_docked(AGENTS) && self.focus == Focus::Editor { return Ok(Value::Null); }
        let front = self.ext.front.clone();
        let writing = self.focus == Focus::Editor && !self.docs.is_empty();
        self.ext_dock(AGENTS);
        if writing { self.ext.front = front; }
        Ok(Value::Null)
    }

    fn full_path(&self, p: &str) -> String {
        let p = Path::new(p);
        let full = match &self.root { Some(r) if p.is_relative() => Path::new(r).join(p), _ => p.to_path_buf() };
        crate::settings::canonical(&full.to_string_lossy())
    }

    fn selection(&self, d: &Doc) -> String {
        let r = eframe::egui::TextEdit::load_state(&self.ctx, crate::editor::text_id(d)).and_then(|s| s.cursor.char_range());
        let Some(r) = r else { return String::new() };
        let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
        d.text.chars().skip(a).take((b - a).min(MAX_SELECTION)).collect()
    }

    fn remote_state(&self) -> Value {
        let files: Vec<Value> = self.docs.iter().map(|d| { let (e, w) = d.counts(); json!({ "path": d.path, "errors": e, "warnings": w, "unsaved": d.dirty }) }).collect();
        let active = self.docs.get(self.active).map(|d| json!({ "path": d.path, "language": lang::detect(&d.path).map(|l| l.name), "line": d.cursor.0 + 1, "column": d.cursor.1 + 1,
            "line_text": crate::doc::line_text(&d.text, d.cursor.0).chars().take(1000).collect::<String>(), "selection": self.selection(d) }));
        let m = machine::now();
        json!({ "folder": self.root, "active_file": active, "showing": self.ext_front(), "open_files": files, "theme": self.theme.id, "status": self.status,
            "machine": { "cpu_percent": m.cpu.map(f32::round), "cpu_celsius": m.temp.map(f32::round), "memory_free_mb": m.memory.map(|x| x.0 >> 20), "memory_total_mb": m.memory.map(|x| x.1 >> 20) } })
    }

    fn remote_problems(&self, only: Option<&str>) -> Value {
        let all = self.docs.iter().filter(|d| only.is_none_or(|p| p == d.path)).flat_map(|d| d.diags.iter().map(move |g| json!({
            "path": d.path, "line": g.l1 + 1, "column": g.c1 + 1, "severity": if g.sev == 1 { "error" } else { "warning" }, "message": g.msg, "source": g.src, "code": g.code })));
        let v: Vec<Value> = all.take(MAX_PROBLEMS).collect();
        json!({ "problems": v, "note": "Only files open in Ced are covered." })
    }

    /// Um terminal sem nada rodando; se todos estão ocupados, abre outro ao lado.
    pub(crate) fn free_pane(&mut self) -> Result<i32, String> {
        self.ensure_panes();
        let leaves = self.layout.leaves();
        // fora do Linux não dá para saber se um terminal está ocupado
        let free = |p: &crate::terminal::Pane| !p.started() || (cfg!(target_os = "linux") && p.jobs().is_empty() && !p.has_pending());
        if let Some(id) = leaves.iter().find(|id| self.panes.get(id).is_some_and(free)) { return Ok(*id); }
        if leaves.len() >= MAX_PANES { return Err(tr("all terminals are busy").into()); }
        let id = leaves.last().and_then(|l| self.layout.split(*l, crate::term_layout::SplitDir::Right)).ok_or_else(|| tr("all terminals are busy").to_string())?;
        self.ensure_panes();
        Ok(id)
    }

    fn remote_run(&mut self, test: bool) -> Result<Value, String> {
        self.save_all();
        let suites = match &self.root { Some(r) if test => crate::suites::discover(lang::Flavor::native(), r), _ => Vec::new() };
        let mut jobs: Vec<(String, String)> = suites.into_iter().map(|s| (s.cmd, s.dir)).collect();
        if jobs.is_empty() {
            let d = self.docs.get(self.active).ok_or_else(|| tr("No file open").to_string())?;
            let l = lang::detect(&d.path).ok_or_else(|| tr_args("Unrecognized language: {path}", &[("path", &d.path)]))?;
            let cmd = if test { lang::test_command(l, &d.path) } else { lang::run_command(l, &d.path) };
            jobs.push((cmd.ok_or_else(|| tr_args(if test { "{lang} has no test command" } else { "{lang} has no run command" }, &[("lang", &l.name)]))?, self.term_cwd()));
        }
        let mut started = Vec::new();
        for (cmd, dir) in jobs {
            let id = self.free_pane()?;
            let wake = self.wake.clone();
            self.term_visible = true;
            if let Some(p) = self.panes.get_mut(&id) { p.exec(&cmd, &dir, wake)?; }
            started.push(cmd);
        }
        Ok(json!({ "started_in_ced": started }))
    }
}
