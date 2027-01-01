//! Um arquivo JSON por tarefa, numa pasta só do usuário.

use super::estimate::{record, Times};
use super::picture;
use super::step::Step;
use crate::agents::clean;
use crate::agents::files::{now_ms, regular, small_json};
use crate::i18n::tr_args;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX_STEPS: usize = 30;
/// Tarefas mostradas: as mexidas no último mês, no máximo estas.
const MONTH: i64 = 30 * 24 * 3600 * 1000;
const MAX_SHOWN: usize = 80;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Task {
    pub id: String,
    pub project: String,
    pub path: String,
    pub title: String,
    pub steps: Vec<Step>,
    pub begun: i64,
    pub updated: i64,
    pub image: i64,
    pub source: String,
    /// O usuário não quis o resultado.
    pub rejected: bool,
    /// A conversa que faz a tarefa (vazio: não se sabe).
    pub session: String,
}

pub struct Store { dir: PathBuf }

pub fn valid_id(id: &str) -> bool { (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') }

/// Pasta só do usuário: os títulos e as notas falam do trabalho dele.
pub fn private_dir(d: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(d)?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700))?; }
    Ok(())
}

impl Task {
    fn json(&self) -> Value {
        json!({ "project": self.project, "path": self.path, "title": self.title, "steps": self.steps.iter().map(Step::json).collect::<Vec<_>>(), "begun": self.begun, "updated": self.updated, "image": self.image, "source": self.source, "rejected": self.rejected, "session": self.session })
    }
    fn from_json(id: &str, v: &Value) -> Task {
        let text = |k: &str, n: usize| clean::one_line(v.get(k).and_then(Value::as_str).unwrap_or(""), n);
        let int = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0).max(0);
        let steps = v.get("steps").and_then(Value::as_array).into_iter().flatten().take(MAX_STEPS).map(Step::from_json).collect();
        Task { id: id.into(), project: text("project", 200), path: text("path", 400), title: text("title", 200), steps, begun: int("begun"), updated: int("updated"), image: int("image"), source: text("source", 1000), rejected: v.get("rejected").and_then(Value::as_bool).unwrap_or(false), session: text("session", 80) }
    }
}

impl Store {
    pub fn new(dir: PathBuf) -> Store { Store { dir } }
    pub fn local() -> Store { Store::new(Store::local_dir()) }
    pub fn local_dir() -> PathBuf { crate::ext::registry::base_dir().join("tasks") }

    pub(super) fn dir(&self) -> &Path { &self.dir }

    pub fn picture(&self, id: &str) -> Option<PathBuf> { valid_id(id).then(|| self.dir.join(format!("{id}.png"))) }

    /// Começa (ou recomeça) a tarefa. `path` é a pasta do projeto.
    pub fn begin(&self, id: &str, project: &str, path: &str, title: &str, steps: &[String]) -> Result<(), String> {
        if steps.is_empty() || steps.len() > MAX_STEPS { return Err(tr_args("a task has 1 to {n} steps", &[("n", &MAX_STEPS)])); }
        self.locked(id, || {
            let now = now_ms();
            self.save(&Task { id: id.into(), project: clean::one_line(project, 200), path: clean::one_line(path, 400), title: clean::one_line(title, 200), steps: steps.iter().map(|s| Step::parse(s)).collect(), begun: now, updated: now, session: super::owner::session(), ..Task::default() })
        })
    }

    /// Passo `n` (a partir de 1). Pôr um em "running" termina os anteriores; repetir só troca a nota.
    pub fn set(&self, id: &str, n: usize, state: &str, note: &str) -> Result<Task, String> {
        if !matches!(state, "running" | "done" | "failed") { return Err(tr_args("unknown state «{state}» (running, done or failed)", &[("state", &state)])); }
        self.locked(id, || {
            let mut t = self.load(id)?;
            if n < 1 || n > t.steps.len() { return Err(tr_args("the task «{id}» has no step {n}", &[("id", &id), ("n", &n)])); }
            let (now, project) = (now_ms(), t.project.clone());
            let finish = |s: &mut Step| {
                if s.state == "running" && !s.you { let _ = record(&self.dir, &project, &s.name, (now - s.start) / 1000); }
                s.state = "done".into();
                s.end = now;
            };
            match state {
                "running" => {
                    for s in t.steps[..n - 1].iter_mut().filter(|s| s.state != "done") { finish(s); }
                    // voltar a um passo recomeça os que vêm depois
                    for s in &mut t.steps[n..] { *s = Step { name: s.name.clone(), state: "todo".into(), you: s.you, guess: s.guess, ..Step::default() }; }
                    let s = &mut t.steps[n - 1];
                    if s.state != "running" { s.start = now; }
                    s.end = 0;
                }
                "done" => if t.steps[n - 1].state != "done" { finish(&mut t.steps[n - 1]); },
                _ => t.steps[n - 1].end = now,
            }
            let s = &mut t.steps[n - 1];
            s.state = state.into();
            s.note = clean::one_line(note, 200);
            t.updated = now;
            self.save(&t)?;
            Ok(t)
        })
    }

    /// Manda para as reprovadas ou traz de volta. A data não muda: não é trabalho novo.
    pub fn reject(&self, id: &str, rejected: bool) -> Result<(), String> {
        self.locked(id, || { let mut t = self.load(id)?; t.rejected = rejected; self.save(&t) })
    }

    /// O usuário diz que o trabalho de uma conversa acabou.
    pub fn finish_session(&self, id: &str) -> Result<(), String> {
        if !crate::agents::files::valid_id(id) { return Err(bad_id(id)); }
        let d = self.dir.join("finished");
        private_dir(&self.dir).and_then(|_| private_dir(&d)).and_then(|_| std::fs::write(d.join(id), "")).map_err(|e| e.to_string())
    }

    /// Desfaz `finish_session`.
    pub fn unfinish_session(&self, id: &str) -> Result<(), String> {
        if !crate::agents::files::valid_id(id) { return Err(bad_id(id)); }
        match std::fs::remove_file(self.dir.join("finished").join(id)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()), _ => Ok(()) }
    }

    /// Conversas dadas por acabadas e quando.
    pub fn finished_sessions(&self) -> std::collections::HashMap<String, i64> {
        std::fs::read_dir(self.dir.join("finished")).into_iter().flatten().flatten().filter_map(|e| Some((e.file_name().into_string().ok()?, regular(&e.path())?.1))).collect()
    }

    /// Guarda uma cópia reduzida da imagem; o original só é aberto se o usuário clicar.
    pub fn set_image(&self, id: &str, path: &Path) -> Result<(), String> {
        let small = picture::preview(path)?;
        self.locked(id, || {
            let mut t = self.load(id)?;
            self.write(&format!("{id}.png"), &small)?;
            t.image = now_ms();
            t.updated = t.image;
            t.source = std::fs::canonicalize(path).unwrap_or_else(|_| path.into()).to_string_lossy().into_owned();
            self.save(&t)
        })
    }

    /// As tarefas recentes para o painel, da mais nova para a mais antiga, com o tempo previsto de cada passo.
    pub fn recent(&self, now: i64) -> Vec<Value> {
        let mut v: Vec<Task> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".json")?;
            regular(&e.path()).filter(|(_, at)| now - at < MONTH)?;
            self.load(id).ok()
        }).collect();
        if v.is_empty() { return Vec::new(); }
        v.sort_by_key(|t| std::cmp::Reverse(t.updated));
        v.truncate(MAX_SHOWN);
        let times = Times::load(&self.dir);
        v.iter().map(|t| {
            let mut j = t.json();
            j["id"] = t.id.clone().into();
            for (s, out) in t.steps.iter().zip(j["steps"].as_array_mut().into_iter().flatten()) { out["expect"] = if s.you { 0 } else { times.expect(&t.project, &s.name, s.guess) }.into(); }
            j
        }).collect()
    }

    fn load(&self, id: &str) -> Result<Task, String> {
        if !valid_id(id) { return Err(bad_id(id)); }
        small_json(&self.dir.join(format!("{id}.json"))).map(|v| Task::from_json(id, &v)).ok_or_else(|| tr_args("there is no task «{id}»: begin it first", &[("id", &id)]))
    }

    fn save(&self, t: &Task) -> Result<(), String> { self.write(&format!("{}.json", t.id), t.json().to_string().as_bytes()) }

    fn write(&self, name: &str, data: &[u8]) -> Result<(), String> {
        let tmp = self.dir.join(format!(".{name}.{}", std::process::id()));
        std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, self.dir.join(name))).map_err(|e| { let _ = std::fs::remove_file(&tmp); e.to_string() })
    }

    /// Um processo por vez: o script e o agente podem avisar juntos.
    fn locked<T>(&self, id: &str, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        if !valid_id(id) { return Err(bad_id(id)); }
        private_dir(&self.dir).map_err(|e| e.to_string())?;
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join("lock")).map_err(|e| e.to_string())?;
        f.lock().map_err(|e| e.to_string())?;
        work()
    }
}

pub(super) fn bad_id(id: &str) -> String { tr_args("invalid task name «{id}» (use a-z, 0-9 and hyphen, up to 40 characters)", &[("id", &clean::one_line(id, 60))]) }
