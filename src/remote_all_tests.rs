//! O Ced inteiro comandado por um agente: texto, árvore, busca, Ajustes e perguntas.
use crate::app::{App, Focus, Modal};
use crate::settings::Settings;
use eframe::egui;
use serde_json::{json, Value};
use std::path::Path;

fn app(name: &str) -> (App, String) {
    let d = std::env::temp_dir().join(format!("ced-ia-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("projeto").join("sub")).unwrap();
    std::fs::write(d.join("projeto").join("a.txt"), "um\ndois\num\n").unwrap();
    std::fs::write(d.join("fora.txt"), "x").unwrap();
    let mut a = App::new(egui::Context::default(), Settings::load(&d.join("settings.ini")));
    let root = crate::settings::canonical(&d.join("projeto").to_string_lossy());
    a.root = Some(root.clone());
    (a, root)
}
fn end(root: &str) { let _ = std::fs::remove_dir_all(Path::new(root).parent().unwrap()); }

/// Toda ferramenta anunciada existe no editor.
#[test]
fn every_tool_is_answered_by_the_editor() {
    let (mut a, d) = app("todas");
    for t in crate::tasks::editor_tools::list() {
        let op = crate::tasks::editor_tools::op(t["name"].as_str().unwrap()).unwrap();
        // a foto é respondida no quadro seguinte
        if op == "screenshot" { continue; }
        if let Err(e) = a.asked(op, &json!({})) { assert!(!e.contains("unknown operation"), "{op}: {e}"); }
        a.modal = None;
    }
    end(&d);
}

#[test]
fn edits_what_is_on_the_screen_and_the_user_can_undo() {
    let (mut a, d) = app("texto");
    a.focus = Focus::Term;
    let mut ask = |op: &str, v: Value| a.asked(op, &v);
    assert_eq!(ask("edit", json!({"path": "a.txt", "old_text": "dois\n", "new_text": "2\ntrês\n"})).unwrap()["line"], 2);
    let r = ask("read", json!({"path": "a.txt", "line": 2, "lines": 2})).unwrap();
    assert_eq!((r["text"].as_str(), r["unsaved"].as_bool(), r["total_lines"].as_u64()), (Some("2\ntrês\n"), Some(true), Some(5)));
    assert_eq!(std::fs::read_to_string(format!("{d}/a.txt")).unwrap(), "um\ndois\num\n", "ainda não salvou");
    for bad in [json!({"old_text": "um", "new_text": "x"}), json!({"old_text": "nada", "new_text": "x"}), json!({"old_text": "", "new_text": "x"}), json!({"old_text": "um"}), json!({"new_text": "x"})] { assert!(ask("edit", bad.clone()).is_err(), "{bad}"); }
    ask("undo", json!({})).unwrap();
    assert_eq!(ask("read", json!({})).unwrap()["text"], "um\ndois\num\n");
    ask("undo", json!({"redo": true})).unwrap();
    assert_eq!(ask("select", json!({"line": 2, "column": 1, "end_line": 3, "end_column": 3})).unwrap()["selected"], "2\ntr");
    assert_eq!(ask("state", Value::Null).unwrap()["active_file"]["selection"], "2\ntr");
    ask("save", json!({})).unwrap();
    assert_eq!(std::fs::read_to_string(format!("{d}/a.txt")).unwrap(), "um\n2\ntrês\num\n");
    assert_eq!(ask("read", json!({"line": 99})).unwrap()["text"], "");
    end(&d);
}

#[test]
fn the_selection_survives_being_drawn_and_the_keyboard_stays() {
    let (mut a, d) = app("desenho");
    a.asked("select", &json!({"path": "a.txt", "line": 1, "column": 1, "end_line": 2, "end_column": 3})).unwrap();
    a.focus = Focus::Term;
    let ctx = a.ctx.clone();
    for _ in 0..3 { let _ = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() }, |c| eframe::App::update(&mut a, c, &mut eframe::Frame::_new_kittest())); }
    assert_eq!(a.asked("state", &Value::Null).unwrap()["active_file"]["selection"], "um\ndo");
    end(&d);
}

#[test]
fn files_change_only_inside_the_project_and_deleting_waits_for_the_user() {
    let (mut a, d) = app("arvore");
    let on = |p: &str| Path::new(&d).join(p).exists();
    let file = |a: &mut App, action: &str, path: &str, to: &str| a.asked("file", &json!({"action": action, "path": path, "to": to}));
    file(&mut a, "create", "sub/novo.txt", "").unwrap();
    file(&mut a, "create_folder", "sub/pasta", "").unwrap();
    file(&mut a, "rename", "sub/novo.txt", "b.txt").unwrap();
    assert!(on("sub/b.txt") && on("sub/pasta") && !on("sub/novo.txt"));
    file(&mut a, "show", "sub/b.txt", "").unwrap();
    assert_eq!(a.tree_sel.as_deref(), Some(format!("{d}/sub/b.txt").as_str()).filter(|_| !cfg!(windows)).or(a.tree_sel.as_deref()));
    for (action, path, to) in [("delete", "../fora.txt", ""), ("delete", ".", ""), ("delete", "sub/..", ""), ("rename", "a.txt", "../fora2.txt"), ("rename", "a.txt", ".."), ("move", "a.txt", ".."), ("move", "../fora.txt", "sub"), ("create", "../x.txt", ""),
        ("create", "a.txt", ""), ("rename", "a.txt", "sub"), ("delete", "nada", ""), ("move", "sub", "sub"), ("nada", "a.txt", "")] { assert!(file(&mut a, action, path, to).is_err(), "{action} {path} {to}"); }
    assert!(a.modal.is_none() && on("../fora.txt") && on("a.txt"));
    file(&mut a, "delete", "a.txt", "").unwrap();
    assert!(on("a.txt") && matches!(a.modal, Some(Modal::Confirm { .. })), "só com a resposta do usuário");
    assert!(file(&mut a, "move", "a.txt", "sub").is_err(), "uma pergunta por vez");
    end(&d);
}

#[test]
fn agents_answer_only_when_the_user_allowed_it() {
    let (mut a, d) = app("resposta");
    a.asked("file", &json!({"action": "delete", "path": "a.txt"})).unwrap();
    let q = a.asked("state", &Value::Null).unwrap()["question"].clone();
    assert_eq!((q["choices"].clone(), q["you_may_answer"].clone()), (json!(["confirm", "cancel"]), json!(false)));
    let yes = json!({"question": q["text"], "choice": "confirm"});
    assert!(a.asked("answer", &yes).is_err() && Path::new(&d).join("a.txt").exists());
    assert!(a.asked("settings_set", &json!({"agents_may_answer": true})).is_err() && !a.s.ai_answers, "o agente não se libera sozinho");
    a.s.ai_answers = true;
    assert!(a.asked("answer", &json!({"question": "outra", "choice": "confirm"})).is_err());
    assert!(a.asked("answer", &json!({"question": q["text"], "choice": "server"})).is_err());
    a.asked("answer", &yes).unwrap();
    assert!(a.modal.is_none() && !Path::new(&d).join("a.txt").exists());
    a.tree_sel = Some(d.clone());
    a.tree_new(false);
    let t = a.asked("state", &Value::Null).unwrap()["question"]["text"].clone();
    assert!(a.asked("answer", &json!({"question": t, "choice": "confirm"})).is_err() && a.modal.is_some(), "falta o nome");
    a.asked("answer", &json!({"question": t, "choice": "confirm", "text": "c.txt"})).unwrap();
    assert!(Path::new(&d).join("c.txt").exists());
    let s = Settings { ai_answers: true, ..Default::default() };
    let mut back = Settings::default();
    back.parse(&s.to_text());
    assert!(back.ai_answers && !Settings::default().ai_answers);
    end(&d);
}

#[test]
fn settings_are_read_and_changed_all_or_nothing() {
    let (mut a, d) = app("ajustes");
    let s = a.asked("settings", &Value::Null).unwrap();
    assert_eq!((s["shortcuts"]["save"].as_str(), s["language"].as_str()), (Some("Ctrl+s"), Some("en")));
    let r = a.asked("settings_set", &json!({"shortcuts": {"save": "Ctrl+Shift+s"}, "top_bar": ["settings", "|", "nada"], "look_for_updates": false})).unwrap();
    assert_eq!((r["shortcuts"]["save"].as_str(), r["look_for_updates"].as_bool()), (Some("Ctrl+Shift+s"), Some(false)));
    let at = |id: &str| r["top_bar"].as_array().unwrap().iter().position(|x| x == id).unwrap();
    assert!(at("settings") < at("|") && at("open_file") < at("|"));
    assert!(!r["top_bar"].to_string().contains("nada"));
    for bad in [json!({"shortcuts": {"save": "Ctrl+w"}}), json!({"shortcuts": {"nada": "Ctrl+j"}}), json!({"shortcuts": {"save": "x"}}), json!({"language": "xx"}), json!({}), json!({"theme": "x"})] { assert!(a.asked("settings_set", &bad).is_err(), "{bad}"); }
    assert_eq!(a.asked("settings_set", &json!({"shortcuts": {"save": null}, "top_bar": []})).unwrap()["shortcuts"]["save"], "Ctrl+s");
    assert!(a.s.bar.is_empty());
    for bad in [json!({"id": "extensions", "action": "off"}), json!({"id": "nada", "action": "on"})] { assert!(a.asked("extension_set", &bad).is_err(), "{bad}"); }
    for w in ["update", "restart", "nada"] { assert!(a.asked("window", &json!({"action": w})).is_err(), "{w}"); }
    a.asked("window", &json!({"action": "settings"})).unwrap();
    assert!(matches!(a.modal, Some(Modal::Settings)));
    end(&d);
}

#[test]
fn search_results_and_lists_reach_the_agent() {
    let (mut a, d) = app("busca");
    a.asked("search", &json!({"text": "dois"})).unwrap();
    let end_at = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let r = loop {
        a.tick();
        let r = a.asked("search_read", &Value::Null).unwrap();
        if r["searching"] == false { break r; }
        assert!(std::time::Instant::now() < end_at);
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!((r["hits"][0]["line"].as_u64(), r["hits"].as_array().unwrap().len()), (Some(2), 1));
    a.search_close();
    a.open_doc(&format!("{d}/a.txt"));
    a.comp = Some(crate::app::Completion { items: vec![crate::lsp::CompItem { label: "tres()".into(), insert: "tres".into(), detail: "fn".into(), kind: 3 }], sel: 0, start: (0, 0), pos: egui::Pos2::ZERO });
    assert_eq!(a.asked("symbol_read", &Value::Null).unwrap()["completions"][0]["label"], "tres()");
    assert!(a.asked("symbol_pick", &json!({"index": 1})).is_err());
    a.asked("symbol_pick", &json!({"index": 0})).unwrap();
    assert!(a.docs[0].text.starts_with("tres"));
    end(&d);
}

#[test]
fn terminals_are_arranged() {
    let (mut a, d) = app("terminais");
    a.ensure_panes();
    let one = a.layout.leaves()[0];
    let two = a.layout.split(one, crate::term_layout::SplitDir::Right).unwrap();
    a.ensure_panes();
    a.asked("term_move", &json!({"id": two, "next_to": one, "side": "left"})).unwrap();
    assert_eq!(a.layout.leaves(), [two, one]);
    for bad in [json!({"id": two, "next_to": two, "side": "left"}), json!({"id": 99, "next_to": one, "side": "left"}), json!({"id": two, "next_to": one, "side": "x"})] { assert!(a.asked("term_move", &bad).is_err()); }
    end(&d);
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_project_does_not_lead_outside() {
    let (mut a, d) = app("atalho");
    let out = Path::new(&d).parent().unwrap().join("outra");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("b.txt"), "x").unwrap();
    std::os::unix::fs::symlink(&out, format!("{d}/sai")).unwrap();
    for v in [json!({"action": "create", "path": "sai/c.txt"}), json!({"action": "rename", "path": "sai/b.txt", "to": "z"}), json!({"action": "delete", "path": "sai/b.txt"}), json!({"action": "move", "path": "a.txt", "to": "sai"})] { assert!(a.asked("file", &v).is_err(), "{v}"); }
    assert!(a.modal.is_none() && out.join("b.txt").exists() && !out.join("c.txt").exists());
    a.asked("file", &json!({"action": "rename", "path": "sai", "to": "link"})).unwrap();
    assert!(out.join("b.txt").exists(), "o atalho muda de nome, não a pasta de fora");
    end(&d);
}
