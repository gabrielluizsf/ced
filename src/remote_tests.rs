//! Pedidos dos agentes ao editor, sem janela.

use crate::app::{App, Focus};
use crate::settings::Settings;
use eframe::egui;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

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
    assert_eq!(a.asked("open", &json!({"path": "a.txt", "line": 2, "column": 3})), Ok(json!(format!("open: {d}/a.txt"))));
    assert_eq!(a.docs[0].goto, Some((1, 2)));
    let s = a.asked("state", &Value::Null).unwrap();
    assert_eq!((s["active_file"]["path"].as_str(), s["folder"].as_str()), (Some(format!("{d}/a.txt").as_str()), Some(d.as_str())));
    assert_eq!(a.asked("problems", &json!({"path": "a.txt"})).unwrap()["problems"], json!([]));
    assert!(a.asked("close", &json!({"path": "a.txt"})).is_ok() && a.docs.is_empty());
    for (op, x) in [("open", json!({"path": "nada.txt"})), ("open", json!({})), ("open", json!({"path": "/tmp"})), ("close", json!({"path": "a.txt"})), ("folder", json!({"path": "a.txt"})), ("theme", json!({"name": "x"})), ("rm", json!({})), ("run", json!({"what": "file"}))] {
        assert!(a.asked(op, &x).is_err(), "{op} {x}");
    }
}

/// O terminal onde um agente trabalha não pode receber Ctrl+C nem texto vindos de outro pedido.
#[test]
#[cfg(target_os = "linux")]
fn running_a_file_never_touches_a_busy_terminal() {
    let (mut a, d) = app("run");
    std::fs::write(format!("{d}/x.py"), "print(1)\n").unwrap();
    a.ensure_panes();
    let first = a.active_term;
    a.term_exec("sleep 60");
    let end = Instant::now() + Duration::from_secs(15);
    while !a.panes[&first].jobs().iter().any(|j| j.contains("sleep 60")) {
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
    assert!(a.panes[&first].jobs().iter().any(|j| j.contains("sleep 60")), "o primeiro continua como estava");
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
#[cfg(target_os = "linux")]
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
