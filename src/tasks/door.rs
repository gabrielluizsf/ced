//! "Campainha": leva um pedido a um Ced aberto e traz a resposta; sem nenhum aberto, abre um.
//! Tudo passa por uma pasta só do usuário (nada de rede). Cada Ced segura uma trava compartilhada enquanto vive.

use super::store::{private_dir, Store};
use crate::agents::files::{now_ms, regular, small_json};
use crate::i18n::tr;
use notify::{RecursiveMode, Watcher};
use serde_json::{json, Value};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Se o aviso do sistema falhar, a pasta é olhada de tempos em tempos.
const LOOK: Duration = Duration::from_secs(2);
/// Um Ced recém-chamado ainda está abrindo; depois disso o pedido perde a validade.
const OPENING: i64 = 20_000;
const ANSWER: Duration = Duration::from_secs(5);

/// Um pedido que chegou a este Ced.
pub struct Request { pub op: String, pub args: Value, reply: PathBuf }

#[derive(Debug, PartialEq)]
pub enum Sent { Answer(Result<Value, String>), Opening, NoScreen }

impl Request {
    pub fn answer(self, r: Result<Value, String>) {
        let v = match r { Ok(v) => json!({ "ok": v }), Err(e) => json!({ "error": e }) };
        // maior que isto, quem pediu não lê: melhor dizer do que deixar esperando
        let v = if v.to_string().len() as u64 > crate::agents::files::MAX_JSON { json!({ "error": tr("the answer is too large") }) } else { v };
        let _ = put(&self.reply, &v);
    }
}

/// Grava inteiro: quem lê nunca vê metade.
fn put(p: &Path, v: &Value) -> std::io::Result<()> { let tmp = p.with_extension("tmp"); std::fs::write(&tmp, v.to_string())?; patient(|| std::fs::rename(&tmp, p)) }

/// No Windows outro programa (o antivírus, quase sempre) segura um arquivo novo por um instante: espera um pouco por ele.
fn patient<T>(mut go: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..50 {
        match go() {
            // acesso negado, arquivo em uso, trecho travado
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(Duration::from_millis(10)),
            r => return r,
        }
    }
    go()
}

fn dir() -> PathBuf { Store::local_dir().join("open") }
fn lock_file(d: &Path) -> std::io::Result<File> { private_dir(d)?; OpenOptions::new().create(true).truncate(false).read(true).write(true).open(d.join("alive")) }

/// Existe um Ced aberto (que segura a trava)?
fn someone(d: &Path) -> bool { lock_file(d).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock))) }

/// O que o painel Agents mostra agora; `null` sem um Ced aberto (e não abre um).
pub fn agents_panel(project: &str) -> Value {
    if !someone(&dir()) { return Value::Null; }
    match send("panel_read", json!({ "key": "agents/main" }), project, true) { Ok(Sent::Answer(Ok(Value::String(s)))) => serde_json::from_str(&s).unwrap_or(Value::Null), Ok(Sent::Answer(Ok(v))) => v, _ => Value::Null }
}

/// Pedidos para este Ced ou para qualquer um: vale o primeiro que renomear o arquivo.
fn take(d: &Path, pid: u32) -> Vec<Request> {
    let mut v: Vec<(i64, Request)> = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let (to, id) = name.strip_suffix(".ask")?.split_once('-')?;
        let (_, at) = regular(&e.path())?;
        if now_ms() - at > OPENING { let _ = std::fs::remove_file(e.path()); return None; }
        if to != "any" && to != pid.to_string() { return None; }
        let mine = d.join(format!("{id}.{pid}"));
        std::fs::rename(e.path(), &mine).ok()?;
        // já é deste Ced: não conseguir ler agora perderia o pedido
        let v = patient(|| File::open(&mine).map(drop)).ok().and_then(|_| small_json(&mine));
        let _ = patient(|| std::fs::remove_file(&mine));
        let v = v?;
        Some((at, Request { op: v.get("op")?.as_str()?.to_string(), args: v.get("args").cloned().unwrap_or(Value::Null), reply: d.join(format!("{id}.reply")) }))
    }).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// Respostas que ninguém veio buscar.
fn sweep(d: &Path) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "reply" || x == "tmp") && regular(&p).is_some_and(|(_, at)| now_ms() - at > 60_000) { let _ = std::fs::remove_file(p); }
    }
}

/// Olhar a pasta também gera aviso (de leitura): contá-lo faria o Ced se acordar sem parar.
fn news(e: &notify::Result<notify::Event>) -> bool { !matches!(e, Ok(e) if e.kind.is_access()) }

/// Entrega os pedidos a `ring` enquanto o Ced estiver aberto.
pub fn listen(ring: impl Fn(Request) + Send + 'static) {
    std::thread::spawn(move || {
        let d = dir();
        let Ok(f) = lock_file(&d) else { return };
        if f.lock_shared().is_err() { return; }
        let _ = std::fs::remove_file(d.join("opening"));
        let (tx, rx) = std::sync::mpsc::channel();
        let mut w = notify::recommended_watcher(move |e| { if news(&e) { let _ = tx.send(()); } }).ok();
        if let Some(w) = &mut w { let _ = w.watch(&d, RecursiveMode::NonRecursive); }
        let me = std::process::id();
        sweep(&d);
        loop {
            for r in take(&d, me) { ring(r); }
            if w.is_some() { let _ = rx.recv_timeout(LOOK); while rx.try_recv().is_ok() {} } else { std::thread::sleep(LOOK); }
        }
    });
}

/// O Ced em cujo terminal este processo roda.
#[cfg(windows)]
fn parent_ced() -> Option<u32> { crate::winproc::ancestors().into_iter().find(|p| p.name.eq_ignore_ascii_case("ced.exe")).map(|p| p.pid) }
#[cfg(not(windows))]
fn parent_ced() -> Option<u32> {
    super::owner::ancestors().into_iter().find(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).is_ok_and(|c| c.trim() == "ced"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn has_screen() -> bool { ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty())) }
#[cfg(any(not(unix), target_os = "macos"))]
fn has_screen() -> bool { true }

fn young(p: &Path) -> bool { regular(p).is_some_and(|(_, at)| now_ms() - at < OPENING) }

fn open_ced(d: &Path, project: &str) -> std::io::Result<()> {
    if young(&d.join("opening")) { return Ok(()); }
    std::fs::write(d.join("opening"), "")?;
    let mut c = Command::new(std::env::current_exe()?);
    if Path::new(project).is_dir() { c.arg(project); }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // grupo próprio: fechar o agente não fecha o editor
    #[cfg(unix)]
    { use std::os::unix::process::CommandExt; c.process_group(0); }
    c.spawn().map(|_| ())
}

/// Leva o pedido ao Ced, abrindo-o em `project` se preciso. `wait`: espera a resposta.
pub fn send(op: &str, args: Value, project: &str, wait: bool) -> std::io::Result<Sent> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let d = dir();
    let there = someone(&d);
    if !there && !has_screen() { return Ok(Sent::NoScreen); }
    let to = Some(()).filter(|_| there).and_then(|_| parent_ced()).map_or("any".into(), |p| p.to_string());
    let id = format!("{}n{}n{}", now_ms(), std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let (ask, reply) = (d.join(format!("{to}-{id}.ask")), d.join(format!("{id}.reply")));
    put(&ask, &json!({ "op": op, "args": args }))?;
    if !there { open_ced(&d, project)?; }
    if !wait { return Ok(if there { Sent::Answer(Ok(Value::Null)) } else { Sent::Opening }); }
    let end = Instant::now() + if there { ANSWER } else { Duration::from_millis(OPENING as u64) };
    while Instant::now() < end {
        if let Some(v) = small_json(&reply) {
            let _ = std::fs::remove_file(&reply);
            return Ok(Sent::Answer(match v.get("error").and_then(Value::as_str) { Some(e) => Err(e.into()), None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)) }));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    // ninguém atendeu: o pedido não deve ser cumprido mais tarde, de surpresa
    let _ = std::fs::remove_file(&ask);
    Ok(Sent::Answer(Err(tr("Ced did not answer (is its window minimized or busy?)").into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Olhar a pasta avisava a si mesmo, e o Ced parado gastava mais de um núcleo.
    #[test]
    fn looking_at_the_folder_does_not_wake_the_editor_again() {
        let d = std::env::temp_dir().join(format!("ced-door-quiet-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut w = notify::recommended_watcher(move |e| { if news(&e) { let _ = tx.send(()); } }).unwrap();
        w.watch(&d, RecursiveMode::NonRecursive).unwrap();
        for _ in 0..5 { take(&d, 1); }
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "acordou sozinho");
        put(&d.join("any-a.ask"), &json!({"op": "state"})).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok(), "um pedido tem que acordar");
        drop(w);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_request_is_taken_once_by_its_target_and_answered() {
        let d = std::env::temp_dir().join(format!("ced-door-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(!someone(&d));
        let f = lock_file(&d).unwrap();
        f.lock_shared().unwrap();
        assert!(someone(&d));
        put(&d.join("7-a.ask"), &json!({"op": "open", "args": {"x": 1}})).unwrap();
        assert!(take(&d, 8).is_empty());
        let mut v = take(&d, 7);
        assert!(v.len() == 1 && take(&d, 7).is_empty());
        let r = v.remove(0);
        assert_eq!((r.op.as_str(), &r.args), ("open", &json!({"x": 1})));
        r.answer(Err("não".into()));
        assert_eq!(small_json(&d.join("a.reply")), Some(json!({"error": "não"})));
        Request { op: String::new(), args: Value::Null, reply: d.join("g.reply") }.answer(Ok("x".repeat(2 << 20).into()));
        assert_eq!(small_json(&d.join("g.reply")), Some(json!({"error": "the answer is too large"})));
        put(&d.join("any-b.ask"), &json!({"op": "state"})).unwrap();
        assert!(take(&d, 8).len() == 1 && take(&d, 7).is_empty());
        std::fs::write(d.join("any-c.ask"), "lixo").unwrap();
        assert!(take(&d, 8).is_empty());
        let old = d.join("any-d.ask");
        put(&old, &json!({"op": "run"})).unwrap();
        File::options().write(true).open(&old).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(60)).unwrap();
        assert!(take(&d, 8).is_empty() && !old.exists(), "pedido velho não é cumprido de surpresa");
        drop(f);
        assert!(!someone(&d), "fechar o Ced solta a trava");
    }
}
