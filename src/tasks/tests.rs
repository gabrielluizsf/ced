use super::estimate::{record, Times};
use super::mcp::Server;
use super::door::Sent;
use super::step::Step;
use super::store::Store;
use crate::agents::files::now_ms;
use serde_json::{json, Value};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-tasks-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn steps(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

#[test]
fn a_step_says_how_long_it_takes() {
    let p = |t: &str| { let s = Step::parse(t); (s.name, s.guess, s.you) };
    for (text, name, guess, you) in [("Pintar", "Pintar", 0, false), ("Pintar ~90s", "Pintar", 90, false), ("Montar tudo ~6m", "Montar tudo", 360, false), ("Compilar ~9999h", "Compilar", 86400, false),
        ("Mostrar ~você", "Mostrar", 0, true), ("Review ~you", "Review", 0, true), ("Subir ~/x", "Subir ~/x", 0, false), ("~3m", "~3m", 0, false), ("a ~é", "a ~é", 0, false), ("a ~", "a ~", 0, false)] {
        assert_eq!(p(text), (name.to_string(), guess, you), "{text}");
    }
}

#[test]
fn learns_the_real_times_of_each_project() {
    let d = tmp("times");
    let want = |p: &str, n: &str, g: i64| Times::load(&d).expect(p, n, g);
    assert_eq!((want("p", "a", 0), want("p", "a", 60)), (0, 60));
    record(&d, "p", "a", 600).unwrap();
    assert_eq!((want("p", "a", 60), want("p", "a", 0)), (60, 600), "um tempo só não vence a estimativa");
    std::fs::OpenOptions::new().append(true).open(d.join("times.jsonl")).and_then(|mut f| std::io::Write::write_all(&mut f, b"lixo\n{\"project\":\"p\",\"name\":\"a\",\"seconds\":-4}\n")).unwrap();
    record(&d, "p", "a", 9000).unwrap();
    record(&d, "p", "a", 610).unwrap();
    assert_eq!((want("p", "a", 60), want("q", "a", 60)), (610, 60));
}

#[test]
fn starting_a_step_ends_the_ones_before_it() {
    let s = Store::new(tmp("steps").join("dentro"));
    s.begin("rosto", "farm", "/p/farm", "Nariz", &steps(&["a ~5m", "b", "c ~you"])).unwrap();
    s.set("rosto", 1, "running", "").unwrap();
    let first = s.set("rosto", 1, "running", "na metade").unwrap();
    assert_eq!(first.steps[0].note, "na metade");
    let t = s.set("rosto", 2, "running", "").unwrap();
    assert_eq!(t.steps.iter().map(|s| s.state.as_str()).collect::<Vec<_>>(), ["done", "running", "todo"]);
    assert_eq!(t.steps[0].start, first.steps[0].start, "a nota não zera o relógio");
    let back = s.set("rosto", 1, "running", "").unwrap();
    assert_eq!((back.steps[1].state.as_str(), back.steps[1].start), ("todo", 0));
    for (n, state) in [(4, "done"), (0, "done"), (1, "odd")] { assert!(s.set("rosto", n, state, "").is_err()); }
    let v = s.recent(now_ms());
    assert_eq!((v.len(), v[0]["id"].as_str(), v[0]["steps"][0]["expect"].as_i64()), (1, Some("rosto"), Some(300)));
    assert!(s.recent(now_ms() + 40 * 24 * 3600 * 1000).is_empty());
}

#[test]
fn names_never_leave_the_folder_and_text_is_cleaned() {
    let d = tmp("safe");
    let s = Store::new(d.join("in"));
    for id in ["../fora", "a/b", "", "A", "a.b", &"x".repeat(41)] { assert!(s.begin(id, "p", "", "t", &steps(&["a"])).is_err(), "{id}"); assert!(s.picture(id).is_none()); }
    assert!(s.begin("a", "p", "", "t", &[]).is_err() && s.begin("a", "p", "", "t", &vec!["x".to_string(); 31]).is_err());
    s.begin("a", "p", "", "t\u{1b}[31m\u{202e}\nx", &steps(&["a"])).unwrap();
    assert!(!s.recent(now_ms())[0]["title"].as_str().unwrap().contains(['\u{1b}', '\u{202e}', '\n']));
    std::fs::write(d.join("in/b.json"), "{\"steps\":7}").unwrap();
    std::fs::write(d.join("in/c.json"), "lixo").unwrap();
    assert_eq!(s.recent(now_ms()).len(), 2);
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(d.join("in")).unwrap().permissions().mode() & 0o777, 0o700); }
}

#[test]
fn only_a_reasonable_png_becomes_a_picture() {
    let d = tmp("png");
    let s = Store::new(d.join("in"));
    s.begin("a", "p", "", "t", &steps(&["a"])).unwrap();
    std::fs::write(d.join("x.png"), "segredo").unwrap();
    assert!(s.set_image("a", &d.join("x.png")).is_err() && s.set_image("a", &d.join("nada.png")).is_err());
    let make = |w: u32, h: u32, data: bool| {
        let mut out = Vec::new();
        let mut w_ = png::Encoder::new(&mut out, w, h);
        w_.set_color(png::ColorType::Rgb);
        let mut w_ = w_.write_header().unwrap();
        if data { w_.write_image_data(&vec![200; (w * h * 3) as usize]).unwrap(); }
        let _ = w_.finish();
        std::fs::write(d.join("y.png"), out).unwrap();
    };
    make(60_000, 60_000, false);
    assert!(s.set_image("a", &d.join("y.png")).is_err(), "o cabeçalho promete imagem gigante");
    make(2000, 500, true);
    s.set_image("a", &d.join("y.png")).unwrap();
    let p = crate::image_file::decode(&std::fs::read(s.picture("a").unwrap()).unwrap(), "").unwrap().0;
    assert_eq!((p.w, p.h, &p.rgba[..4]), (960, 240, &[200, 200, 200, 255][..]));
    #[cfg(unix)]
    { std::os::unix::fs::symlink(d.join("y.png"), d.join("l.png")).unwrap(); assert!(s.set_image("a", &d.join("l.png")).is_err()); }
}

fn server(name: &str) -> (Server, Store) { let d = tmp(name); (Server::new(Store::new(d.clone()), "/p/loja".into(), |op, _, _, wait| Ok(Sent::Answer(if op == "open" { Err("no file".into()) } else { Ok(json!({"op": op, "wait": wait})) }))), Store::new(d)) }
fn ask(s: &Server, method: &str, params: Value) -> Value { s.answer(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string()).unwrap() }

#[test]
fn speaks_both_generations_of_the_protocol() {
    let (s, _) = server("mcp");
    let r = ask(&s, "initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!((r["result"]["protocolVersion"].as_str(), r["result"]["serverInfo"]["name"].as_str()), (Some("2025-06-18"), Some("ced")));
    assert_eq!(ask(&s, "initialize", json!({"protocolVersion": "1999"}))["result"]["protocolVersion"], "2025-11-25");
    let meta = |v: &str| json!({"_meta": {"io.modelcontextprotocol/protocolVersion": v}});
    let r = ask(&s, "server/discover", meta("2026-07-28"));
    assert_eq!((r["result"]["supportedVersions"][0].as_str(), r["result"]["resultType"].as_str()), (Some("2026-07-28"), Some("complete")));
    assert_eq!(ask(&s, "tools/list", meta("1900-01-01"))["error"]["code"], -32022);
    assert_eq!(ask(&s, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().len(), 14);
    assert_eq!(ask(&s, "nada", json!({}))["error"]["code"], -32601);
    assert!(s.answer(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
}

#[test]
fn tools_record_the_task_and_report_errors() {
    let (s, store) = server("tools");
    let call = |name: &str, a: Value| { let r = ask(&s, "tools/call", json!({"name": name, "arguments": a})); (r["result"]["isError"].as_bool().unwrap(), r["result"]["content"][0]["text"].as_str().unwrap().to_string()) };
    assert!(!call("task_begin", json!({"id": "a", "title": "Loja", "steps": ["Ler ~1m", "Testar"]})).0);
    assert_eq!(call("task_step", json!({"id": "a", "step": 2, "state": "running"})), (false, "Step 2 of 2: running".into()));
    let v = store.recent(now_ms());
    assert_eq!((v[0]["project"].as_str(), v[0]["path"].as_str(), v[0]["steps"][0]["state"].as_str()), (Some("loja"), Some("/p/loja"), Some("done")));
    assert!(!call("task_reject", json!({"id": "a"})).0);
    assert_eq!(store.recent(now_ms())[0]["rejected"], true);
    assert!(!call("task_reject", json!({"id": "a", "rejected": false})).0);
    assert_eq!(store.recent(now_ms())[0]["rejected"], false);
    for (n, a) in [("task_begin", json!({"id": "../x", "title": "t", "steps": ["a"]})), ("task_begin", json!({"id": "x", "title": "t", "steps": [1]})), ("task_step", json!({"id": "nada", "step": 1, "state": "done"})),
        ("task_step", json!({"id": "a", "step": 99999999999u64, "state": "done"})), ("task_image", json!({"id": "a", "path": "x.png"})), ("rm", json!({})), ("task_step", Value::Null)] { assert!(call(n, a.clone()).0, "{n} {a}"); }
}

#[test]
fn editor_tools_reach_the_editor() {
    let (s, _) = server("editor");
    let call = |name: &str| ask(&s, "tools/call", json!({"name": name, "arguments": {}}))["result"].clone();
    assert_eq!(call("editor_state")["content"][0]["text"], r#"{"op":"state","wait":true}"#);
    assert_eq!((call("editor_open")["isError"].as_bool(), call("editor_nada")["isError"].as_bool()), (Some(true), Some(true)));
    let list = ask(&s, "tools/list", json!({}));
    for t in list["result"]["tools"].as_array().unwrap() { assert!(t["inputSchema"]["type"] == "object" && t["description"].as_str().unwrap().len() > 20, "{t}"); }
}

#[test]
fn a_huge_or_broken_line_does_not_stop_the_server() {
    let (s, _) = server("lines");
    let input = format!("{}\nlixo\n\n{}\n", "x".repeat(900_000), json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}));
    let mut out = Vec::new();
    s.serve(input.as_bytes(), &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.iter().map(|l| l["error"]["code"].as_i64().unwrap_or(0)).collect::<Vec<_>>(), [-32700, -32700, 0]);
    assert_eq!(lines[2]["id"], 9);
}
