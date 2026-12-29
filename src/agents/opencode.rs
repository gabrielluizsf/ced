//! OpenCode: um banco SQLite. Aberto só para leitura, com consultas curtas que não atrapalham quem escreve.

use super::files::{processes, regular};
use super::parse::{describe, result_text, s, Log, MAX_TEXT};
use super::{clean, Agent, Event};
use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection, OpenFlags, Row};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_SESSIONS: i64 = 40;
const MAX_MESSAGES: i64 = 120;
const MAX_VALUE: i32 = 4 * 1024 * 1024;
const COLUMNS: [&str; 10] = ["id", "parent_id", "directory", "title", "agent", "model", "time_created", "time_updated", "time_busy", "time_idle"];

struct Session { id: String, parent: Option<String>, dir: String, title: String, role: String, model: String, created: i64, updated: i64, busy: bool }

struct Read { updated: i64, busy: bool, log: Log, now: Option<Event> }

pub struct OpenCode { path: PathBuf, seen: HashMap<String, Read>, last: (i64, i64) }

fn text(r: &Row, i: usize) -> String { r.get::<_, Option<String>>(i).ok().flatten().unwrap_or_default() }
fn int(r: &Row, i: usize) -> i64 { r.get::<_, Option<i64>>(i).ok().flatten().unwrap_or(0) }

fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    c.busy_timeout(Duration::from_millis(200))?;
    // o banco é de outro programa: nada definido dentro dele é executado
    c.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    c.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    c.set_limit(Limit::SQLITE_LIMIT_LENGTH, 2 * MAX_VALUE)?;
    c.pragma_update(None, "query_only", true)?;
    Ok(c)
}

fn sessions(c: &Connection) -> rusqlite::Result<Vec<Session>> {
    let have: Vec<String> = c.prepare("SELECT name FROM pragma_table_info('session_v2')")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    // versões diferentes têm colunas diferentes
    let cols: Vec<String> = COLUMNS.iter().map(|k| if have.iter().any(|h| h == k) { format!("substr({k}, 1, 1000)") } else { "NULL".into() }).collect();
    let sql = format!("SELECT {} FROM session_v2 ORDER BY time_updated DESC LIMIT {MAX_SESSIONS}", cols.join(", "));
    let number = |r: &Row, i: usize| text(r, i).parse::<i64>().unwrap_or(0);
    let rows = c.prepare(&sql)?.query_map([], |r| {
        let (busy, idle) = (number(r, 8), number(r, 9));
        let model = text(r, 5);
        let model = serde_json::from_str::<Value>(&model).map(|v| s(&v, "id").to_string()).unwrap_or(model);
        Ok(Session { id: text(r, 0), parent: Some(text(r, 1)).filter(|p| !p.is_empty()), dir: clean::one_line(&text(r, 2), 400), title: clean::one_line(&text(r, 3), 120),
            role: clean::one_line(&text(r, 4), 60), model: clean::one_line(&model, 60), created: number(r, 6), updated: number(r, 7), busy: busy > idle })
    })?.collect();
    rows
}

/// Conversa de uma sessão: o começo (o pedido) e as mensagens mais recentes.
fn conversation(c: &Connection, id: &str, sub: bool) -> rusqlite::Result<(Log, Option<Event>)> {
    let mut log = Log::new(sub);
    let mut now = None;
    let mut q = c.prepare("SELECT id, type, time_created, CASE WHEN length(data) <= ?3 THEN data END, seq FROM session_message WHERE session_id = ?1 AND (seq >= (SELECT min(seq) FROM (SELECT seq FROM session_message WHERE session_id = ?1 ORDER BY seq DESC LIMIT ?2)) OR seq <= (SELECT max(seq) FROM (SELECT seq FROM session_message WHERE session_id = ?1 ORDER BY seq LIMIT 3))) ORDER BY seq")?;
    let mut parts = c.prepare("SELECT CASE WHEN length(data) <= ?3 THEN data END FROM session_part WHERE session_id = ?1 AND message_id = ?2 ORDER BY ordinal LIMIT 200")?;
    let rows: Vec<(String, String, i64, String)> = q.query_map((id, MAX_MESSAGES, MAX_VALUE), |r| Ok((text(r, 0), text(r, 1), int(r, 2), text(r, 3))))?.collect::<Result<_, _>>()?;
    for (mid, kind, at, data) in rows {
        let d: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
        log.updated = log.updated.max(at);
        match kind.as_str() {
            "user" => log.asked(s(&d, "text"), at),
            "synthetic" => { log.add(Event { at, kind: "notice", text: [s(&d, "description"), s(&d, "text")].into_iter().find(|t| !t.is_empty()).unwrap_or("").into(), ..Event::default() }); }
            "idle" => if let Some(m) = d.pointer("/error/message").and_then(Value::as_str) { log.add(Event { at, kind: "notice", text: m.into(), ok: Some(false), ..Event::default() }); },
            "assistant" => {
                let n = |k: &str| d.pointer(k).and_then(Value::as_u64).unwrap_or(0);
                let total = n("/tokens/input").saturating_add(n("/tokens/cache/read")).saturating_add(n("/tokens/cache/write"));
                if total > 0 { log.context = total; }
                let inside = d.get("content").and_then(Value::as_array).filter(|a| !a.is_empty()).cloned();
                let blocks = match inside { Some(b) => b, None => parts.query_map((id, &mid, MAX_VALUE), |r| Ok(text(r, 0)))?.filter_map(|t| serde_json::from_str(&t.ok()?).ok()).collect() };
                now = None;
                for b in &blocks { if let Some(e) = block(&mut log, b, at) { now = Some(e); } }
            }
            _ => {}
        }
    }
    Ok((log, now))
}

/// Um trecho da resposta. Devolve a ferramenta que ainda está executando.
fn block(log: &mut Log, b: &Value, at: i64) -> Option<Event> {
    let time = |k: &str| b.pointer(k).and_then(Value::as_i64);
    match s(b, "type") {
        "text" => { if !s(b, "text").trim().is_empty() { log.add(Event { at: time("/time/created").unwrap_or(at), kind: "say", text: s(b, "text").into(), ..Event::default() }); } None }
        "tool" => {
            let state = b.get("state").unwrap_or(&Value::Null);
            let name = clean::one_line([s(b, "name"), s(b, "tool")].into_iter().find(|x| !x.is_empty()).unwrap_or("?"), 60);
            let (title, body) = describe(&name, state.get("input").unwrap_or(&Value::Null));
            let begun = time("/time/ran").or(time("/time/created")).unwrap_or(at);
            let ended = time("/time/completed");
            let status = s(state, "status");
            let over = matches!(status, "completed" | "error");
            let result = if status == "error" { state.get("error").map(|e| e.as_str().map(str::to_string).unwrap_or_else(|| s(e, "message").to_string())) } else { Some(result_text(state.get("content").or(state.get("output")))) };
            let exit = state.pointer("/metadata/exit").and_then(Value::as_i64).unwrap_or(0);
            log.tools += 1;
            let mut e = Event { at: begun, kind: "tool", tool: name, title, text: body, ok: over.then_some(status == "completed" && exit == 0), ms: ended.map(|x| (x - begun).max(0)), result: result.filter(|_| over).map(|r| clean::text(&r, MAX_TEXT)), ..Event::default() };
            e.seq = log.add(e.clone());
            (!over).then_some(e)
        }
        _ => None,
    }
}

impl OpenCode {
    pub fn new(path: PathBuf) -> OpenCode { OpenCode { path, seen: HashMap::new(), last: (0, 0) } }

    pub fn refresh(&mut self, now: i64) -> Vec<Agent> {
        let Some(changed) = self.changed() else { return Vec::new() };
        // sem banco legível agora (ocupado, formato antigo): nada deste provedor nesta volta
        self.read(now, changed).unwrap_or_default()
    }

    /// Data do banco e do diário dele.
    fn changed(&self) -> Option<(i64, i64)> {
        let mut wal = self.path.clone().into_os_string();
        wal.push("-wal");
        Some((regular(&self.path)?.1, regular(Path::new(&wal)).map_or(0, |x| x.1)))
    }

    fn read(&mut self, now: i64, changed: (i64, i64)) -> rusqlite::Result<Vec<Agent>> {
        let c = connect(&self.path)?;
        let list = sessions(&c)?;
        let open = processes("opencode").is_none_or(|p| !p.is_empty());
        let moved = changed != self.last;
        let mut out = Vec::new();
        for x in &list {
            let stale = self.seen.get(&x.id).is_none_or(|r| r.updated != x.updated || r.busy != x.busy || (x.busy && moved));
            if stale { let (log, running) = conversation(&c, &x.id, x.parent.is_some())?; self.seen.insert(x.id.clone(), Read { updated: x.updated, busy: x.busy, log, now: running }); }
            let r = &self.seen[&x.id];
            let updated = r.log.updated.max(x.updated);
            let live = open && now - updated < if x.busy { 30 * 60_000 } else { 60 * 60_000 };
            let state = if live && x.busy { "working" } else if x.busy { "stopped" } else if live && x.parent.is_none() { "waiting" } else { "done" };
            let title = [&x.title, &r.log.first_prompt].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_else(|| "OpenCode".into());
            out.push(Agent {
                provider: "opencode", id: x.id.clone(), parent: x.parent.clone(), session: x.id.clone(), title, role: x.role.clone(), model: x.model.clone(), effort: String::new(), state, live,
                cwd: x.dir.clone(), project: x.dir.clone(), started: x.created, updated, context: r.log.context, tools: r.log.tools,
                events: r.log.finished_events(state == "done"), now: if state == "working" { r.now.clone().map(std::sync::Arc::new) } else { None },
            });
        }
        self.last = changed;
        self.seen.retain(|id, _| list.iter().any(|x| x.id == *id));
        super::adopt(&mut out);
        Ok(out)
    }
}
