//! A atualização sem internet: o que é oferecido, o que é recusado e o que acontece com o programa instalado.
use super::*;
use eframe::egui;
use serde_json::json;
use std::fs;

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-update-{n}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn rel(tag: &str) -> Release { Release { tag: tag.into(), notes: "novo".into() } }

#[test]
fn versions_compare_as_numbers_and_only_in_the_exact_format() {
    assert!(version::newer("v0.10.0", "v0.9.9") && version::newer("v1.0.0", "v0.99.99"));
    assert!(!version::newer("v0.2.0", "v0.2.0") && !version::newer("v0.1.9", "v0.2.0"));
    for bad in ["0.1.0", "v1.2", "v1.2.3.4", "v1.2.3-beta", "v1.2.x", "v1..3", "v+1.2.3", "v1.2.3/../../x", "v1.2.99999999999", ""] { assert_eq!(version::parse(bad), None, "{bad}"); }
    assert!(version::parse(&version::current()).is_some());
}

#[test]
fn only_a_newer_and_complete_release_is_offered() {
    let asset = |n: &str| json!({"name": n, "state": "uploaded"});
    let ok = json!({"tag_name": "v0.2.0", "draft": false, "prerelease": false, "body": "### New\n\n- **tree:** x\u{1b}[31m", "assets": [asset(check::ASSET), asset(check::SUMS)]});
    let r = check::read(&ok, "v0.1.0").unwrap();
    assert_eq!((r.tag.as_str(), r.notes.as_str()), ("v0.2.0", "### New\n\n- tree: x[31m"));
    assert_eq!(check::read(&ok, "v0.2.0"), None);
    assert_eq!(check::read(&ok, "v0.3.0"), None, "nunca volta de versão");
    for (k, v) in [("draft", json!(true)), ("prerelease", json!(true)), ("tag_name", json!("v9.9.9/../x")), ("assets", json!([asset(check::ASSET)])), ("assets", json!(null))] {
        let mut b = ok.clone();
        b[k] = v;
        assert_eq!(check::read(&b, "v0.1.0"), None, "{k}");
    }
    assert_eq!(check::read(&json!([]), "v0.1.0"), None);
}

#[test]
fn a_file_that_does_not_match_is_refused() {
    let data = b"programa";
    let code = crate::own::sha256::hex(data);
    let sums = format!("{}  outro.zip\n{code}  {}\n", "0".repeat(64), check::ASSET);
    fetch::checked(data, &sums).unwrap();
    fetch::checked(data, &format!("{code} *{}\r\n", check::ASSET)).unwrap();
    assert!(fetch::checked(b"programA", &sums).is_err());
    assert!(fetch::checked(data, "").is_err() && fetch::checked(data, &format!("{code}  outro.zip")).is_err(), "sem o código, não vale");
    assert!(fetch::program("v1/../2").is_err());
}

#[test]
fn the_new_program_replaces_the_old_only_if_it_works() {
    let d = tmp("swap");
    let exe = d.join("ced");
    fs::write(&exe, "velho").unwrap();
    assert!(swap::install(&exe, b"novo", |_| Err("não abre".into())).is_err());
    assert_eq!((fs::read(&exe).unwrap(), fs::read_dir(&d).unwrap().count()), (b"velho".to_vec(), 1), "nada mudou nem sobrou");
    swap::install(&exe, b"novo", |new| { assert_eq!(fs::read(new).unwrap(), b"novo"); Ok(()) }).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"novo");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; assert_eq!(fs::metadata(&exe).unwrap().permissions().mode() & 0o700, 0o700, "executável"); }
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn on_windows_the_old_program_steps_aside_and_comes_back_on_failure() {
    let d = tmp("win");
    let (new, exe, old) = (d.join("new"), d.join("ced.exe"), d.join(format!("ced-old-12{}", std::env::consts::EXE_SUFFIX)));
    fs::write(&exe, "velho").unwrap();
    assert!(swap::replace(true, &new, &exe, &old).is_err(), "o novo sumiu");
    assert_eq!(fs::read(&exe).unwrap(), b"velho");
    fs::write(&new, "novo").unwrap();
    swap::replace(true, &new, &exe, &old).unwrap();
    assert_eq!((fs::read(&exe).unwrap(), fs::read(&old).unwrap()), (b"novo".to_vec(), b"velho".to_vec()));
    fs::write(d.join("ced-old-meu"), "do usuário").unwrap();
    assert_eq!(swap::leftovers(&exe), vec![old], "só apaga o que a atualização deixou");
    fs::remove_dir_all(d).unwrap();
}

#[cfg(unix)]
#[test]
fn the_downloaded_program_must_say_it_is_the_right_version() {
    let d = tmp("runs");
    let exe = d.join("ced");
    fs::write(&exe, "velho").unwrap();
    let script = |v: &str| format!("#!/bin/sh\n[ \"$1\" = --is-version ] && [ \"$2\" = {v} ]\n").into_bytes();
    let works = |new: &Path| swap::runs(new, "v0.2.0");
    assert!(swap::install(&exe, &script("0.3.0"), works).is_err());
    assert!(swap::install(&exe, b"\x7fELF quebrado", works).is_err());
    assert_eq!(fs::read(&exe).unwrap(), b"velho");
    swap::install(&exe, &script("0.2.0"), works).unwrap();
    assert_ne!(fs::read(&exe).unwrap(), b"velho");
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn restarting_opens_the_same_folder_once() {
    assert!(restart::command().is_none());
    restart::ask(Path::new("ced-novo"), vec!["minha pasta".into()]);
    let c = restart::command().unwrap();
    assert_eq!((c.get_program().to_str(), c.get_args().map(|a| a.to_str().unwrap()).collect::<Vec<_>>()), (Some("ced-novo"), vec!["minha pasta"]));
    assert!(restart::command().is_none());
}

fn texts(s: &egui::Shape, out: &mut Vec<String>) {
    match s {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

fn shown(app: &mut App) -> Vec<String> {
    let ctx = app.ctx.clone();
    let mut out = vec![];
    for _ in 0..3 {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 700.0))), ..Default::default() };
        let mut frame = eframe::Frame::_new_kittest();
        let o = ctx.run(raw, |ctx| eframe::App::update(app, ctx, &mut frame));
        out.clear();
        o.shapes.iter().for_each(|s| texts(&s.shape, &mut out));
    }
    out
}

#[test]
fn the_button_appears_only_with_a_new_version_and_then_asks_to_restart() {
    let d = tmp("ui");
    let mut app = App::new(egui::Context::default(), crate::settings::Settings::load(&d.join("settings.ini")));
    let has = |v: &[String], t: &str| v.iter().any(|x| x == t);
    assert!(!has(&shown(&mut app), "Update"));
    app.on_update(Event::Found(rel("v9.0.0")));
    assert!(has(&shown(&mut app), "Update"));
    app.update = Step::Working(rel("v9.0.0"));
    assert!(has(&shown(&mut app), "Updating…"));
    app.on_update(Event::Done(rel("v9.0.0"), Err("sem espaço".into())));
    assert!(matches!(app.modal.take(), Some(Modal::Error(_))) && app.update == Step::Found(rel("v9.0.0")), "dá para tentar de novo");
    app.on_update(Event::Done(rel("v9.0.0"), Ok(())));
    let v = shown(&mut app);
    assert!(has(&v, "Restart now") && has(&v, "Later"));
    app.modal = None;
    app.on_update(Event::Found(rel("v9.0.0")));
    assert!(has(&shown(&mut app), "Restart"), "a mesma versão não é oferecida de novo");
    app.on_update(Event::Found(rel("v9.1.0")));
    assert!(has(&shown(&mut app), "Update"));
    app.set_updates(false);
    app.on_update(Event::Found(rel("v9.2.0")));
    assert!(!has(&shown(&mut app), "Update"));
    assert!(crate::settings::Settings::load(&d.join("settings.ini")).no_updates);
    app.set_updates(true);
    assert!(!crate::settings::Settings::load(&d.join("settings.ini")).no_updates);
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn an_open_window_is_not_interrupted() {
    let d = tmp("busy");
    let mut app = App::new(egui::Context::default(), crate::settings::Settings::load(&d.join("settings.ini")));
    app.modal = Some(Modal::Settings);
    app.on_update(Event::Done(rel("v9.0.0"), Ok(())));
    assert!(matches!(app.modal, Some(Modal::Settings)) && app.update == Step::Ready("v9.0.0".into()));
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_build_made_by_a_developer_is_left_alone() {
    let p = |a: &[&str]| a.iter().collect::<PathBuf>();
    assert!(!updatable(&p(&["ced", "target", "release", "ced"])));
    assert_eq!(updatable(&p(&["home", "ana", ".local", "bin", "ced"])), cfg!(all(target_arch = "x86_64", any(target_os = "linux", windows))) && !cfg!(debug_assertions));
}

/// Do GitHub de verdade: a última release publicada baixa, confere e traz um programa.
#[test]
#[ignore = "precisa de internet"]
fn the_published_release_can_be_downloaded() {
    let v: serde_json::Value = serde_json::from_slice(&crate::own::download::get(&format!("https://api.github.com/repos/{}/releases/latest", check::REPO), 2 << 20).unwrap()).unwrap();
    let r = check::read(&v, "v0.0.1").expect("release completa");
    let program = fetch::program(&r.tag).unwrap();
    println!("{} {} bytes", r.tag, program.len());
    assert!(program.starts_with(if cfg!(windows) { b"MZ".as_slice() } else { b"\x7fELF" }));
}
