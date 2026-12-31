use super::*;
use std::fs;

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-pick-{n}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    PathBuf::from(crate::settings::canonical(&d.to_string_lossy()))
}

#[test]
fn parent_chain() {
    let base = std::env::temp_dir().join("ced-pick").join("a");
    assert_eq!(parent(&base), Some(std::env::temp_dir().join("ced-pick")));
    assert_eq!(parent(Path::new("")), None);
    if cfg!(windows) { assert_eq!(parent(Path::new("C:\\")), Some(PathBuf::new())); } else { assert_eq!(parent(Path::new("/")), None); }
}

#[test]
fn folders_first_sorted_and_files_only_when_asked() {
    let d = tmp("lista");
    for s in ["Beta", "alfa", ".oculta", "Gama"] { fs::create_dir_all(d.join(s)).unwrap(); }
    for s in ["Aviso.txt", "a.rs", ".env"] { fs::write(d.join(s), "x").unwrap(); }
    let names = |h, f| list(&d, h, f).into_iter().map(|e| e.name).collect::<Vec<_>>();
    assert_eq!(names(false, false), ["alfa", "Beta", "Gama"]);
    assert_eq!(names(true, false), [".oculta", "alfa", "Beta", "Gama"]);
    assert_eq!(names(false, true), ["alfa", "Beta", "Gama", "a.rs", "Aviso.txt"]);
    assert_eq!(names(true, true), [".oculta", "alfa", "Beta", "Gama", ".env", "a.rs", "Aviso.txt"]);
    fs::remove_dir_all(&d).unwrap();
    assert!(list(&d, false, true).is_empty());
}

#[cfg(unix)]
#[test]
fn links_count_as_what_they_point_to_and_pipes_are_left_out() {
    let d = tmp("links");
    fs::create_dir(d.join("pasta")).unwrap();
    std::os::unix::fs::symlink(d.join("pasta"), d.join("atalho")).unwrap();
    std::os::unix::fs::symlink(d.join("sumiu"), d.join("quebrado")).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(d.join("canal")).status().unwrap().success());
    assert_eq!(list(&d, true, true).iter().map(|e| (e.name.as_str(), e.dir)).collect::<Vec<_>>(), [("atalho", true), ("pasta", true)]);
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn empty_path_lists_roots() { assert!(!list(Path::new(""), false, false).is_empty(), "drives (Windows) ou o conteúdo de / (Unix)"); }

#[test]
fn arrows_go_back_and_forward() {
    let [a, b, c] = ["a", "b", "c"].map(PathBuf::from);
    let mut s = PickerState::new(a.clone(), false);
    s.go_back();
    assert_eq!(s.cwd, a);
    s.go(b.clone());
    s.go(b.clone());
    s.go(c.clone());
    s.go_back();
    assert_eq!(s.cwd, b);
    s.go_back();
    assert_eq!(s.cwd, a, "ficar na mesma pasta não conta");
    s.go_forward();
    s.go_forward();
    assert_eq!(s.cwd, c);
    s.go_back();
    s.go(a);
    s.go_forward();
    assert_eq!(s.cwd, PathBuf::from("a"), "um caminho novo apaga o avançar");
}

fn center(shape: &egui::Shape, text: &str) -> Option<Pos2> {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
        egui::Shape::Vec(v) => v.iter().find_map(|s| center(s, text)),
        _ => None,
    }
}

struct Rig { app: App, time: f64 }

impl Rig {
    fn new(d: &Path) -> Rig { Rig { app: App::new(egui::Context::default(), crate::settings::Settings::load(&d.join("cfg").join("settings.ini"))), time: 0.0 } }
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape> {
        self.time += 0.1;
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))), time: Some(self.time), events, ..Default::default() };
        let ctx = self.app.ctx.clone();
        ctx.run(raw, |ctx| eframe::App::update(&mut self.app, ctx, &mut eframe::Frame::_new_kittest())).shapes
    }
    fn find(&mut self, text: &str) -> Option<Pos2> { for _ in 0..3 { self.frame(vec![]); } self.frame(vec![]).iter().find_map(|s| center(&s.shape, text)) }
    fn click(&mut self, text: &str) {
        let pos = self.find(text).unwrap_or_else(|| panic!("{text} não está na tela"));
        let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
    }
}

#[test]
fn a_file_is_opened_by_clicking_through_the_folders() {
    let d = tmp("abrir");
    fs::create_dir(d.join("pasta")).unwrap();
    fs::write(d.join("pasta").join("nota.txt"), "oi").unwrap();
    let mut r = Rig::new(&d);
    r.app.modal = Some(Modal::Pick(PickerState::new(d.clone(), true)));
    r.click("pasta");
    r.click("nota.txt");
    assert!(r.app.modal.is_none());
    assert_eq!(r.app.docs.iter().map(|x| x.path.clone()).collect::<Vec<_>>(), [d.join("pasta").join("nota.txt").to_string_lossy()]);
    assert_eq!(r.app.root.as_deref(), d.join("pasta").to_str(), "sem projeto, a pasta do arquivo vira o projeto");
    // com um projeto aberto, um arquivo de fora não troca o projeto
    fs::write(d.join("fora.txt"), "oi").unwrap();
    r.app.open_picked(&d.join("fora.txt"));
    assert_eq!((r.app.docs.len(), r.app.root.as_deref()), (2, d.join("pasta").to_str()));
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn the_folder_window_shows_many_folders_and_no_text_field() {
    let d = tmp("grande");
    for i in 0..40 { fs::create_dir(d.join(format!("p{i:02}"))).unwrap(); }
    let mut r = Rig::new(&d);
    r.app.modal = Some(Modal::Pick(PickerState::new(d.clone(), false)));
    assert!(r.find("p16").is_some(), "cabem mais de 16 pastas numa tela de 700 de altura");
    assert!(r.find("Open this folder").is_some_and(|p| p.y < 700.0));
    r.frame(vec![egui::Event::Text("x".into())]);
    assert!(!r.app.ctx.wants_keyboard_input());
    r.click("p03");
    r.click("Open this folder");
    assert_eq!(r.app.root.as_deref(), d.join("p03").to_str());
    fs::remove_dir_all(&d).unwrap();
}
