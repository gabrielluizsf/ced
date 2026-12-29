use super::parse::{millis, Log, MAX_EVENTS};
use super::files::now_ms;
use super::scan::World;
use super::tail::{Tail, HEAD, LAST, MAX_LINE};
use super::*;
use std::io::Write;
use std::path::{Path, PathBuf};

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-agents-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const AT: &str = "2026-12-28T15:57:47.838Z";

fn say(content: Value) -> String { json!({"parentUuid": null, "type": "assistant", "timestamp": AT, "cwd": "/p/app", "effort": "medium", "message": {"model": "claude-x", "content": content, "usage": {"input_tokens": 5, "cache_read_input_tokens": 100}}}).to_string() }
fn user(content: Value) -> String { json!({"parentUuid": null, "type": "user", "timestamp": "2026-12-28T15:57:49.838Z", "message": {"content": content}}).to_string() }
fn tool(id: &str, name: &str, input: Value) -> String { say(json!([{"type": "tool_use", "id": id, "name": name, "input": input}])) }
fn done(id: &str, out: &str, err: bool) -> String { user(json!([{"type": "tool_result", "tool_use_id": id, "is_error": err, "content": out}])) }

fn write(p: &Path, lines: &[String]) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, lines.join("\n") + "\n").unwrap(); }

#[test]
fn reads_timestamps() {
    assert_eq!(millis("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(millis("2000-03-01T00:00:00.250Z"), Some(951_868_800_250));
    assert_eq!(millis(AT), Some(1_798_473_467_838));
    for bad in ["", "ontem", "2026-13-01T00:00:00Z", "2026-12-28Tç5:57:47"] { assert_eq!(millis(bad), None, "{bad}"); }
}

#[test]
fn a_command_runs_and_then_has_a_result() {
    let mut l = Log::new(false);
    l.line(&tool("t1", "Bash", json!({"command": "cargo test", "description": "Roda os testes"})));
    let now = l.running().expect("em execução");
    assert_eq!((now.title.as_str(), now.text.as_str()), ("Roda os testes", "cargo test"));
    l.line(&done("t1", "\u{1b}[31mfalhou\u{1b}[0m", true));
    assert!(l.running().is_none());
    let e = &l.events[0];
    assert_eq!((e.ok, e.ms, e.result.as_deref()), (Some(false), Some(2000), Some("falhou")));
    assert_eq!((l.context, l.tools, l.model.as_str()), (105, 1, "claude-x"));
}

#[test]
fn slash_commands_are_shown_as_typed() {
    let mut l = Log::new(false);
    l.line(&user(json!("<command-name>/clear</command-name>\n<command-message>clear</command-message>")));
    l.line(&user(json!("<local-command-stdout></local-command-stdout>")));
    assert_eq!(l.events.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["/clear"]);
    l.line(&user(json!("arruma o jogo")));
    assert_eq!(l.first_prompt, "arruma o jogo", "o nome da conversa vem do primeiro pedido de verdade");
}

#[test]
fn hostile_text_is_cleaned_and_limited() {
    assert_eq!(clean::text("a\u{202e}b\u{2066}c\x07\u{200b}\u{1b}]0;titulo\u{7}d\u{1b}[2Je", 99), "abcde");
    assert_eq!(clean::text("ééééé", 3), "ééé…");
    let mut l = Log::new(false);
    l.line(&("[".repeat(200_000) + &"]".repeat(200_000)));
    l.line(&format!("{{\"parentUuid\":{}1{}}}", "{\"a\":".repeat(100_000), "}".repeat(100_000)));
    l.line("{\"type\":\"user\"");
    l.line("{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\"}]}}");
    l.line(&say(json!([{"type": "text", "text": "x".repeat(1_000_000)}])));
    assert!(l.events.iter().all(|e| e.text.len() < 13_000));
    for i in 0..MAX_EVENTS * 2 { l.line(&tool(&format!("k{i}"), "Read", json!({"file_path": "/a"}))); }
    assert_eq!(l.events.len(), MAX_EVENTS);
    l.line(&done("k0", "já saiu da lista", false));
}

#[test]
fn a_huge_log_is_read_only_at_both_ends_and_then_followed() {
    let p = tmp("tail").join("a.jsonl");
    let mut f = std::fs::File::create(&p).unwrap();
    writeln!(f, "primeira").unwrap();
    let filler = "y".repeat(1023);
    for _ in 0..(HEAD + LAST) / 1024 + 4096 { writeln!(f, "{filler}").unwrap(); }
    writeln!(f, "ultima").unwrap();
    write!(f, "incompl").unwrap();
    let mut t = Tail::new(p.clone(), LAST);
    let mut got: Vec<String> = vec![];
    t.poll(&mut |l| got.push(l.to_string())).unwrap();
    assert_eq!((got[0].as_str(), got.last().unwrap().as_str()), ("primeira", "ultima"));
    assert!((got.len() as u64) <= (HEAD + LAST) / 1024 + 2 && got[1..got.len() - 1].iter().all(|l| l.len() == 1023), "nenhuma linha pela metade");
    got.clear();
    writeln!(f, "eta").unwrap();
    f.write_all(&vec![b'z'; MAX_LINE + 10]).unwrap();
    writeln!(f, "\ndepois").unwrap();
    t.poll(&mut |l| got.push(l.to_string())).unwrap();
    assert_eq!(got, ["incompleta", "depois"], "a linha gigante é pulada");
    std::fs::write(&p, "novo\n").unwrap();
    assert!(t.shrunk());
}

fn claude(base: PathBuf) -> World { let none = base.join("nada"); World::new(base, none.clone(), none) }

/// Sessão aberta com dois agentes: um criado por ela e outro criado pelo primeiro.
fn world(n: &str) -> PathBuf {
    let base = tmp(n);
    let proj = base.join("projects/-p-app");
    write(&proj.join("s1.jsonl"), &[
        user(json!("faz o site")), tool("call-a", "Agent", json!({"description": "Site", "prompt": "crie"})),
        tool("m1", "SendMessage", json!({"to": "aaa", "summary": "mude a cor", "message": "use verde"})),
        tool("b1", "Bash", json!({"command": "ls"})),
    ]);
    let sub = proj.join("s1/subagents");
    write(&sub.join("agent-aaa.jsonl"), &[user(json!("crie")), tool("call-b", "Agent", json!({"description": "Ler", "prompt": "leia"})), say(json!([{"type": "text", "text": "site pronto"}]))]);
    write(&sub.join("agent-aaa.meta.json"), &[json!({"agentType": "general-purpose", "description": "Site", "toolUseId": "call-a", "finished": true}).to_string()]);
    write(&sub.join("agent-bbb.jsonl"), &[user(json!("leia")), tool("h", "SubagentHandback", json!({"message": "li tudo"}))]);
    write(&sub.join("agent-bbb.meta.json"), &[json!({"agentType": "Explore", "description": "Ler", "toolUseId": "call-b"}).to_string()]);
    write(&base.join("sessions/1.json"), &[json!({"pid": std::process::id(), "sessionId": "s1", "status": "busy", "name": "meu site"}).to_string()]);
    base
}

#[test]
fn links_each_agent_to_who_created_it_and_collects_messages() {
    let s = claude(world("tree")).refresh(now_ms());
    let a = |id: &str| s.agents.iter().find(|a| a.id == id).unwrap_or_else(|| panic!("sem {id}"));
    assert_eq!(s.agents.len(), 3);
    assert_eq!((a("s1").title.as_str(), a("s1").state, a("s1").parent.as_deref()), ("meu site", "working", None));
    assert_eq!(a("s1").now.as_ref().unwrap().text, "ls");
    assert_eq!((a("aaa").parent.as_deref(), a("aaa").state), (Some("s1"), "done"));
    assert_eq!((a("bbb").parent.as_deref(), a("bbb").role.as_str(), a("bbb").state), (Some("aaa"), "Explore", "working"));
    let mut l: Vec<(&str, &str, &str)> = s.links.iter().map(|l| (l.from.as_str(), l.to.as_str(), l.event.text.as_str())).collect();
    l.sort();
    assert_eq!(l, [("aaa", "bbb", "leia"), ("aaa", "s1", "site pronto"), ("bbb", "aaa", "li tudo"), ("s1", "aaa", "crie"), ("s1", "aaa", "use verde")]);
    assert_eq!(s.event("s1", 3)["text"], "ls");
    assert!(s.event("nada", 0).is_null() && s.events("nada", 9).as_array().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn symlinks_and_strange_names_are_not_followed() {
    let base = world("links");
    let secret = base.join("segredo.txt");
    write(&secret, &[user(json!("segredo"))]);
    std::os::unix::fs::symlink(&secret, base.join("projects/-p-app/atalho.jsonl")).unwrap();
    std::os::unix::fs::symlink(&base, base.join("projects/pasta")).unwrap();
    write(&base.join("projects/-p-app/a b$.jsonl"), &[user(json!("x"))]);
    let s = claude(base).refresh(now_ms());
    assert_eq!(s.agents.len(), 3, "{:?}", s.agents.iter().map(|a| &a.id).collect::<Vec<_>>());
}

#[test]
fn a_second_look_only_adds_what_is_new() {
    let base = world("again");
    let mut w = claude(base.clone());
    let first = w.refresh(1_798_473_468_000);
    assert_eq!(first, w.refresh(1_798_473_468_000));
    let mut f = std::fs::OpenOptions::new().append(true).open(base.join("projects/-p-app/s1.jsonl")).unwrap();
    writeln!(f, "{}", done("b1", "a.txt", false)).unwrap();
    let s = w.refresh(1_798_473_468_000);
    let e = s.agents[0].events.iter().find(|e| e.tool == "Bash").unwrap().clone();
    assert_eq!((e.ok, e.result.as_deref()), (Some(true), Some("a.txt")));
    assert_eq!(s.agents[0].events.len(), first.agents[0].events.len());
}

/// Mede com os registros reais desta máquina: `cargo test real_logs -- --ignored --nocapture`.
#[test]
#[ignore = "lê os registros reais do Claude Code e mede o tempo"]
fn real_logs() {
    let mut w = World::local();
    for n in 0..3 {
        let t = std::time::Instant::now();
        let s = w.refresh(now_ms());
        println!("leitura {n}: {:?}, {} agentes, {} mensagens", t.elapsed(), s.agents.len(), s.links.len());
        if n == 2 { for a in &s.agents { println!("  {} sub={} {} aberto={} eventos={} agora={} projeto={}", a.provider, a.parent.is_some(), a.state, a.live, a.events.len(), a.now.is_some(), crate::platform::file_name(&a.project)); } }
    }
}

fn codex_line(at: &str, kind: &str, payload: Value) -> String { json!({"timestamp": at, "type": kind, "payload": payload}).to_string() }

#[test]
fn codex_commands_subagents_and_messages() {
    let base = tmp("codex");
    let day = base.join("codex/sessions/2026/12/28");
    let l = |k: &str, p: Value| codex_line(AT, k, p);
    write(&day.join("rollout-2026-12-28T08-00-00-main1.jsonl"), &[
        l("session_meta", json!({"id": "main1", "cwd": "/p/jogo", "source": "cli"})),
        l("turn_context", json!({"model": "gpt-x", "effort": "high"})),
        l("event_msg", json!({"type": "task_started"})),
        l("event_msg", json!({"type": "item_completed", "item": {"type": "UserMessage", "content": [{"type": "text", "text": "conserta"}]}})),
        l("event_msg", json!({"type": "item_completed", "item": {"type": "CommandExecution", "command": ["/bin/zsh", "-lc", "make test"], "aggregated_output": "erro", "exit_code": 2, "status": "failed"}})),
        l("response_item", json!({"type": "function_call", "name": "send_message", "call_id": "c1", "arguments": "{\"target\":\"/root/pesquisa\",\"message\":\"anda\"}"})),
        l("response_item", json!({"type": "custom_tool_call", "name": "exec", "call_id": "c2", "input": "const r = await tools.exec_command({cmd:\"sleep 9 && echo \\\"oi\\\"\",\"workdir\":\"/p\"})"})),
    ]);
    write(&day.join("rollout-2026-12-28T08-00-01-sub1.jsonl"), &[
        l("session_meta", json!({"id": "sub1", "cwd": "/p/outra", "source": {"subagent": {"thread_spawn": {"parent_thread_id": "main1", "agent_nickname": "Ana", "agent_path": "/root/pesquisa"}}}})),
        l("session_meta", json!({"id": "main1", "cwd": "/p/jogo", "source": "cli"})),
        l("event_msg", json!({"type": "user_message", "message": "pesquise"})),
        l("event_msg", json!({"type": "agent_message", "message": "achei"})),
        l("event_msg", json!({"type": "task_complete"})),
    ]);
    let none = base.join("nada");
    let s = World::new(none.clone(), base.join("codex"), none).refresh(now_ms());
    let a = |id: &str| s.agents.iter().find(|a| a.id == id).unwrap();
    assert_eq!((a("main1").provider, a("main1").state, a("main1").model.as_str(), a("main1").project.as_str()), ("codex", "working", "gpt-x", "/p/jogo"));
    assert_eq!(a("main1").now.as_ref().unwrap().text, "sleep 9 && echo \"oi\"");
    let cmd = a("main1").events.iter().find(|e| e.tool == "shell").unwrap();
    assert_eq!((cmd.text.as_str(), cmd.ok, cmd.result.as_deref()), ("make test", Some(false), Some("erro")));
    assert_eq!((a("sub1").parent.as_deref(), a("sub1").title.as_str(), a("sub1").project.as_str(), a("sub1").state), (Some("main1"), "Ana", "/p/jogo", "done"));
    let mut l: Vec<_> = s.links.iter().map(|l| (l.from.as_str(), l.to.as_str(), l.event.text.as_str())).collect();
    l.sort();
    assert_eq!(l, [("main1", "sub1", "anda"), ("main1", "sub1", "pesquise"), ("sub1", "main1", "achei")]);
}

fn opencode_db(dir: &Path) -> PathBuf {
    let p = dir.join("opencode.db");
    let c = rusqlite::Connection::open(&p).unwrap();
    c.execute_batch("CREATE TABLE session_v2(id TEXT, parent_id TEXT, directory TEXT, title TEXT, agent TEXT, model TEXT, time_created INTEGER, time_updated INTEGER, time_busy INTEGER, time_idle INTEGER);
        CREATE TABLE session_message(id TEXT, session_id TEXT, type TEXT, seq INTEGER, time_created INTEGER, data TEXT);
        CREATE TABLE session_part(message_id TEXT, session_id TEXT, ordinal INTEGER, data TEXT);").unwrap();
    let now = now_ms();
    let session = |id: &str, parent: Option<&str>, busy: i64| { c.execute("INSERT INTO session_v2 VALUES(?1,?2,'/p/loja','','build','{\"id\":\"big\"}',?3,?3,?4,?5)", (id, parent, now, now + busy, now)).unwrap(); };
    session("s1", None, 1);
    session("s2", Some("s1"), -1);
    let msg = |id: &str, sid: &str, seq: i64, kind: &str, data: Value| { c.execute("INSERT INTO session_message VALUES(?1,?2,?3,?4,?5,?6)", (id, sid, kind, seq, now, data.to_string())).unwrap(); };
    msg("m1", "s1", 1, "user", json!({"text": "arruma a loja"}));
    msg("m2", "s1", 9000, "assistant", json!({"content": [], "tokens": {"input": 7, "cache": {"read": 3}}}));
    msg("m3", "s2", 1, "user", json!({"text": "procure"}));
    msg("m4", "s2", 2, "assistant", json!({"content": [{"type": "text", "text": "achei tudo"}]}));
    let part = |ord: i64, data: Value| { c.execute("INSERT INTO session_part VALUES('m2','s1',?1,?2)", (ord, data.to_string())).unwrap(); };
    part(0, json!({"type": "tool", "name": "shell", "state": {"status": "completed", "input": {"command": "ls"}, "content": [{"type": "text", "text": "a\u{202e}b"}], "metadata": {"exit": 1}}, "time": {"ran": 10, "completed": 25}}));
    part(1, json!({"type": "tool", "name": "shell", "state": {"status": "running", "input": {"command": "npm test"}}}));
    p
}

#[test]
fn opencode_reads_the_database_without_writing_to_it() {
    let d = tmp("opencode");
    let p = opencode_db(&d);
    let before = std::fs::read(&p).unwrap();
    let none = d.join("nada");
    let mut w = World::new(none.clone(), none, p.clone());
    let s = w.refresh(now_ms());
    assert_eq!(s.agents.len(), 2);
    let (a, b) = (s.agents.iter().find(|a| a.id == "s1").unwrap(), s.agents.iter().find(|a| a.id == "s2").unwrap());
    assert_eq!((a.title.as_str(), a.model.as_str(), a.context, b.parent.as_deref(), b.state), ("arruma a loja", "big", 10, Some("s1"), "done"));
    let e = &a.events[1];
    assert_eq!((e.text.as_str(), e.ok, e.ms, e.result.as_deref()), ("ls", Some(false), Some(15), Some("ab")));
    assert_eq!(a.events[2].ok, None);
    assert_eq!(s.links.len(), 2);
    assert_eq!(std::fs::read(&p).unwrap(), before);
    assert_eq!(s, w.refresh(now_ms()));
}

#[test]
fn a_broken_or_strange_database_is_ignored() {
    let d = tmp("bad-db");
    let none = d.join("nada");
    std::fs::write(d.join("lixo.db"), vec![7u8; 9000]).unwrap();
    rusqlite::Connection::open(d.join("outro.db")).unwrap().execute_batch("CREATE TABLE x(a); CREATE VIEW session_v2 AS SELECT load_extension('x') AS id, 1 AS time_updated").unwrap();
    for f in ["lixo.db", "outro.db", "nada.db"] { assert!(World::new(none.clone(), none.clone(), d.join(f)).refresh(now_ms()).agents.is_empty(), "{f}"); }
}

#[test]
fn the_bundled_sqlite_has_the_wal_page_size_fix() { assert!(rusqlite::version_number() >= 3_054_000, "{}", rusqlite::version()); }
