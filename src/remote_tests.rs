//! Pedidos dos agentes ao editor, sem janela.

use crate::app::{App, Focus};
use crate::settings::Settings;
use eframe::egui;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Um programa que demora, e como ele aparece na lista do que está rodando.
const LONG: (&str, &str) = if cfg!(windows) { ("ping -n 60 127.0.0.1", "-n 60") } else { ("sleep 60", "sleep 60") };

fn at(d: &str, name: &str) -> String { std::path::Path::new(d).join(name).to_string_lossy().into_owned() }

fn app(name: &str) -> (App, String) {
    let d = std::env::temp_dir().join(format!("ced-remote-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("a.txt"), "um\ndois\ntrês\n").unwrap();
    let d = crate::settings::canonical(&d.to_string_lossy());
    // configuração numa pasta à parte: nada do usuário é tocado
    let mut a = App::new(egui::Context::default(), Settings::load(std::path::Path::new(&format!("{d}/settings.ini"))));
    a.root = Some(d.clone());
    (a, d)
}

#[test]
fn opens_reads_and_closes_files_without_taking_the_keyboard() {
    let (mut a, d) = app("open");
    a.focus = Focus::Term;
    assert_eq!(a.asked("open", &json!({"path": "a.txt", "line": 2, "column": 3})), Ok(json!(format!("open: {}", at(&d, "a.txt")))));
    assert_eq!(a.docs[0].goto, Some((1, 2)));
    let s = a.asked("state", &Value::Null).unwrap();
    assert_eq!((s["active_file"]["path"].as_str(), s["folder"].as_str()), (Some(at(&d, "a.txt").as_str()), Some(d.as_str())));
    assert_eq!(a.asked("problems", &json!({"path": "a.txt"})).unwrap()["problems"], json!([]));
    assert!(a.asked("close", &json!({"path": "a.txt"})).is_ok() && a.docs.is_empty());
    for (op, x) in [("open", json!({"path": "nada.txt"})), ("open", json!({})), ("open", json!({"path": std::env::temp_dir()})), ("close", json!({"path": "a.txt"})), ("folder", json!({"path": "a.txt"})), ("theme", json!({"name": "x"})), ("rm", json!({})), ("run", json!({"what": "file"}))] {
        assert!(a.asked(op, &x).is_err(), "{op} {x}");
    }
}

/// O terminal onde um agente trabalha não pode receber Ctrl+C nem texto vindos de outro pedido.
#[test]
#[cfg(any(target_os = "linux", windows))]
fn running_a_file_never_touches_a_busy_terminal() {
    let (mut a, d) = app("run");
    std::fs::write(format!("{d}/x.py"), "print(1)\n").unwrap();
    a.ensure_panes();
    let first = a.active_term;
    a.term_exec(LONG.0);
    let end = Instant::now() + Duration::from_secs(15);
    while !a.panes[&first].jobs().iter().any(|j| j.contains(LONG.1)) {
        assert!(Instant::now() < end, "o sleep não começou");
        let pal = a.pal.clone();
        for p in a.panes.values_mut() { p.poll(&pal); }
        std::thread::sleep(Duration::from_millis(30));
    }
    a.open_doc(&format!("{d}/x.py"));
    let ran = a.asked("run", &json!({"what": "file"}));
    a.set_root(&d);
    std::thread::sleep(Duration::from_millis(400));
    assert!(ran.is_ok(), "{ran:?}");
    assert_eq!(a.layout.count(), 2, "abriu outro terminal");
    assert!(a.panes[&first].jobs().iter().any(|j| j.contains(LONG.1)), "o primeiro continua como estava");
}

/// O texto de uma foto é vazio: salvar ou renomear nunca pode esvaziar o arquivo.
#[test]
fn a_picture_is_opened_as_a_picture_and_never_overwritten() {
    let (mut a, d) = app("picture");
    let p = format!("{d}/foto.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255])).save(&p).unwrap();
    let before = std::fs::read(&p).unwrap();
    assert!(a.asked("open", &json!({"path": "foto.png"})).is_ok());
    assert!(a.docs[0].is_picture() && a.docs[0].preview);
    a.docs[0].touch();
    a.save_all();
    a.docs[0].touch();
    a.close_doc(0, true);
    assert_eq!(std::fs::read(&p).unwrap(), before);
    std::fs::write(format!("{d}/i.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>").unwrap();
    a.open_doc(&format!("{d}/i.svg"));
    assert!(a.docs[0].two_views() && a.docs[0].text.starts_with("<svg"));
}

#[test]
fn only_known_programs_and_clean_names_are_resumed() {
    use crate::resume::command;
    assert_eq!(command("claude", "68cc-86").as_deref(), Some("claude --resume 68cc-86"));
    assert_eq!(command("codex", "a1").as_deref(), Some("codex resume a1"));
    assert_eq!(command("opencode", "ses_1").as_deref(), Some("opencode --session ses_1"));
    for (p, id) in [("claude", "a; rm x"), ("claude", "$(x)"), ("claude", "--help"), ("claude", ""), ("claude", "a\nb"), ("bash", "a")] { assert_eq!(command(p, id), None, "{p} {id:?}"); }
}

#[test]
#[cfg(any(target_os = "linux", windows))]
fn continuing_opens_a_free_terminal_with_the_keyboard_there() {
    let (mut a, d) = app("resume");
    a.focus = Focus::Editor;
    a.resume_agent("claude", "x", &format!("{d}/nao-existe"));
    assert!(a.modal.is_some() && a.focus == Focus::Editor, "diz por que não deu");
    a.modal = None;
    // um identificador que não existe: o programa, se houver, só responde que não achou
    a.resume_agent("claude", "00000000-0000-4000-8000-000000000000", &d);
    assert!(a.modal.is_none() && a.term_visible && a.focus == Focus::Term && a.panes[&a.active_term].started());
}

#[test]
#[cfg(any(target_os = "linux", windows))]
fn an_agent_runs_reads_and_closes_a_terminal_but_never_types_in_a_busy_one() {
    let (mut a, d) = app("term");
    let ran = a.asked("term_run", &json!({"command": if cfg!(windows) { format!("echo so-42 && {}", LONG.0) } else { format!("echo so-$((40+2)); {}", LONG.0) }, "folder": d})).unwrap();
    let id = ran["id"].as_i64().unwrap() as i32;
    let end = Instant::now() + Duration::from_secs(15);
    let mut seen = Value::Null;
    while !seen["text"].as_str().is_some_and(|t| t.contains("so-42")) || seen["running"].as_array().is_none_or(Vec::is_empty) {
        assert!(Instant::now() < end, "{seen}");
        let pal = a.pal.clone();
        for p in a.panes.values_mut() { p.poll(&pal); }
        std::thread::sleep(Duration::from_millis(30));
        seen = a.asked("term_read", &json!({"id": id, "lines": 50})).unwrap();
    }
    assert!(a.asked("term_run", &json!({"command": "echo x", "id": id})).unwrap_err().contains("busy"));
    assert_eq!(a.asked("state", &Value::Null).unwrap()["terminals"]["list"][0]["free"], false);
    let other = a.asked("term_open", &json!({})).unwrap()["id"].as_i64().unwrap() as i32;
    assert!(other != id && a.panes[&other].started());
    a.asked("term_close", &json!({"id": id})).unwrap();
    assert!(a.modal.is_some() && a.layout.has(id), "com algo rodando, quem decide é o usuário");
    a.modal = None;
    let end = Instant::now() + Duration::from_secs(10);
    // o shell recém-aberto ainda roda os arquivos de início dele
    while !crate::remote_term::free(&a.panes[&other]) { assert!(Instant::now() < end); std::thread::sleep(Duration::from_millis(30)); }
    a.asked("term_close", &json!({"id": other})).unwrap();
    assert!(!a.layout.has(other));
    for (op, x) in [("term_read", json!({"id": 99})), ("term_read", json!({})), ("term_run", json!({"command": "a\u{3}b"})), ("term_run", json!({"command": "ls", "folder": "/nao/existe"})), ("term_close", json!({"id": -1}))] { assert!(a.asked(op, &x).is_err(), "{op} {x}"); }
}

#[test]
fn an_agent_uses_an_extension_panel_and_the_user_confirms_what_is_dangerous() {
    let (mut a, _d) = app("panel");
    let m = crate::ext::manifest::parse(r#"{"id":"demo","name":"Demo","permissions":{"ui":["panel"]},"modifies":["x"]}"#).unwrap();
    let code = "let n = 0; ced.ui.registerPanel({ id: 'p', title: 'P', render: () => ced.col([ced.text('n=' + n + ' ' + ced.ui.input('q')), ced.button('+', 'add'), ced.button('zero', 'zero', { confirm: 'Certeza?' })]), actions: { add() { n++; ced.ui.refresh(); }, zero() { n = 0; } } });";
    a.ext.host.add(m, code, Default::default(), true, None, None);
    assert!(a.asked("panel_read", &json!({"key": "demo/p"})).is_err(), "fechado");
    a.asked("panel", &json!({"key": "demo/p"})).unwrap();
    a.asked("panel_act", &json!({"key": "demo/p", "action": "add", "inputs": {"q": "oi"}})).unwrap();
    assert!(a.asked("panel_read", &json!({"key": "demo/p"})).unwrap()["screen"].to_string().contains("n=1 oi"));
    assert!(a.asked("panel_act", &json!({"key": "demo/p", "action": "nada"})).is_err());
    a.asked("panel_act", &json!({"key": "demo/p", "action": "zero"})).unwrap();
    assert!(a.ext.confirm.is_some() && a.asked("panel_read", &json!({"key": "demo/p"})).unwrap()["screen"].to_string().contains("n=1"));
    assert!(a.asked("panel_act", &json!({"key": "demo/p", "action": "add"})).is_err(), "espera o usuário responder");
    a.ext.confirm = None;
    a.asked("panel", &json!({"key": "demo/p", "open": false})).unwrap();
    assert!(a.modal.is_none() && a.asked("panel", &json!({"key": "x/y"})).is_err());
}

#[test]
fn an_agent_runs_editor_commands_except_over_a_dialog() {
    let (mut a, _d) = app("command");
    a.asked("command", &json!({"name": "search"})).unwrap();
    assert!(a.search.open);
    for name in ["run", "term_next", "mouse_def", "x"] { assert!(a.asked("command", &json!({"name": name})).is_err(), "{name}"); }
    a.error_box("x");
    assert!(a.asked("command", &json!({"name": "save"})).is_err());
}
