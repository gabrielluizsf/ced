//! Arrastar e apagar na árvore, com o editor inteiro desenhado: entra mouse e teclado, sai mudança no disco.
use crate::app::{App, Focus, Modal};
use crate::tree_drag::allowed;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use eframe::App as _;
use std::path::PathBuf;

struct Rig { ctx: egui::Context, app: App, dir: PathBuf, time: f64, texts: Vec<(String, Pos2)>, dropped: Vec<PathBuf> }

fn texts(s: &egui::Shape, out: &mut Vec<(String, Pos2)>) {
    match s {
        egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect().center())),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

impl Rig {
    /// projeto/{pasta/dentro.txt, outra/, a.txt}
    fn new(name: &str) -> Rig {
        let base = std::env::temp_dir().join(format!("ced-drag-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("projeto");
        std::fs::create_dir_all(dir.join("pasta")).unwrap();
        std::fs::create_dir_all(dir.join("outra")).unwrap();
        std::fs::write(dir.join("a.txt"), "do a").unwrap();
        std::fs::write(dir.join("pasta/dentro.txt"), "de dentro").unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone(), crate::settings::Settings::load(&base.join("settings.ini")));
        app.set_root(&dir.to_string_lossy());
        let dir = PathBuf::from(app.root.clone().unwrap());
        let mut r = Rig { ctx, app, dir, time: 0.0, texts: vec![], dropped: vec![] };
        for _ in 0..3 { r.frame(vec![], Modifiers::NONE); }
        r
    }
    fn p(&self, rel: &str) -> String { rel.split('/').fold(self.dir.clone(), |d, n| d.join(n)).to_string_lossy().into_owned() }
    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 0.05;
        let raw = egui::RawInput { time: Some(self.time), focused: true, modifiers, events, dropped_files: std::mem::take(&mut self.dropped).into_iter().map(|p| egui::DroppedFile { path: Some(p), ..Default::default() }).collect(), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))), ..Default::default() };
        let (app, mut frame) = (&mut self.app, eframe::Frame::_new_kittest());
        let out = self.ctx.run(raw, |ctx| app.update(ctx, &mut frame));
        self.texts.clear();
        for s in &out.shapes { texts(&s.shape, &mut self.texts); }
    }
    /// Onde a linha está na árvore (à esquerda).
    fn at(&self, name: &str) -> Pos2 { self.texts.iter().find(|(t, p)| t == name && p.x < 250.0).unwrap_or_else(|| panic!("sem {name}: {:?}", self.texts)).1 }
    fn mouse(&mut self, e: Event) { self.frame(vec![e], Modifiers::NONE); }
    fn button(&mut self, pos: Pos2, pressed: bool) { self.mouse(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }); }
    fn hold(&mut self, from: Pos2, to: Pos2) {
        self.mouse(Event::PointerMoved(from));
        self.button(from, true);
        self.mouse(Event::PointerMoved(from + Vec2::new(12.0, 0.0)));
        self.mouse(Event::PointerMoved(to));
    }
    fn drag(&mut self, from: Pos2, to: Pos2) { self.hold(from, to); self.button(to, false); self.frame(vec![], Modifiers::NONE); }
    fn accept(&mut self) {
        let Some(Modal::Confirm { action, .. }) = self.app.modal.take() else { panic!("sem pergunta") };
        self.app.confirm_ok(action);
        for _ in 0..2 { self.frame(vec![], Modifiers::NONE); }
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) { self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }], modifiers); }
}

impl Drop for Rig { fn drop(&mut self) { let _ = std::fs::remove_dir_all(self.dir.parent().unwrap()); } }

#[test]
fn a_folder_never_goes_into_itself() {
    let j = |a: &[&str]| a.iter().fold(PathBuf::from("p"), |d, n| d.join(n)).to_string_lossy().into_owned();
    assert!(allowed(&j(&["a.txt"]), &j(&["b"])));
    assert!(!allowed(&j(&["b"]), &j(&["b"])) && !allowed(&j(&["b"]), &j(&["b", "c", "d"])));
    assert!(!allowed(&j(&["b", "x"]), &j(&["b"])), "já está lá");
    assert!(allowed(&j(&["b"]), &j(&["bola"])), "o começo do nome igual não é a mesma pasta");
}

#[test]
fn dropping_on_a_folder_asks_and_moves_with_the_open_tab() {
    let mut r = Rig::new("move");
    let (old, new) = (r.p("a.txt"), r.p("pasta/a.txt"));
    r.app.open_doc(&old);
    r.frame(vec![], Modifiers::NONE);
    r.drag(r.at("a.txt"), r.at("pasta"));
    assert!(PathBuf::from(&old).exists(), "nada muda antes da resposta");
    r.accept();
    assert!(!PathBuf::from(&old).exists());
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "do a");
    assert_eq!((r.app.docs[0].path.as_str(), r.app.tree_sel.as_deref()), (new.as_str(), Some(new.as_str())));
    assert!(r.app.expanded.contains(&r.p("pasta")));
}

#[test]
fn dropping_on_the_empty_area_moves_to_the_project_folder() {
    let mut r = Rig::new("root");
    r.app.expanded.insert(r.p("pasta"));
    r.frame(vec![], Modifiers::NONE);
    r.frame(vec![], Modifiers::NONE);
    let from = r.at("dentro.txt");
    r.drag(from, Pos2::new(from.x, 500.0));
    r.accept();
    assert!(r.dir.join("dentro.txt").exists() && !r.dir.join("pasta/dentro.txt").exists());
}

#[test]
fn an_existing_file_is_never_replaced() {
    let mut r = Rig::new("exists");
    std::fs::write(r.dir.join("pasta/a.txt"), "o outro").unwrap();
    r.drag(r.at("a.txt"), r.at("pasta"));
    r.accept();
    assert!(matches!(r.app.modal, Some(Modal::Error(_))));
    assert_eq!(std::fs::read_to_string(r.dir.join("a.txt")).unwrap(), "do a");
    assert_eq!(std::fs::read_to_string(r.dir.join("pasta/a.txt")).unwrap(), "o outro");
}

#[test]
fn drops_that_mean_nothing_ask_nothing() {
    let mut r = Rig::new("nothing");
    let (a, pasta) = (r.at("a.txt"), r.at("pasta"));
    r.drag(pasta, pasta + Vec2::new(5.0, 0.0));
    assert!(r.app.modal.is_none(), "nela mesma");
    r.drag(a, Pos2::new(a.x, 500.0));
    assert!(r.app.modal.is_none(), "já está na raiz");
    r.drag(a, Pos2::new(700.0, pasta.y));
    assert!(r.app.modal.is_none(), "fora da árvore");
    r.hold(a, pasta);
    r.key(Key::Escape, Modifiers::NONE);
    r.button(pasta, false);
    assert!(r.app.modal.is_none(), "Esc desiste");
}

#[test]
fn a_closed_folder_opens_while_the_file_waits_over_it() {
    let mut r = Rig::new("open");
    let (a, pasta) = (r.at("a.txt"), r.at("pasta"));
    r.hold(a, pasta);
    assert!(!r.app.expanded.contains(&r.p("pasta")));
    for _ in 0..16 { r.frame(vec![], Modifiers::NONE); }
    assert!(r.app.expanded.contains(&r.p("pasta")));
}

#[test]
fn shift_delete_asks_before_deleting() {
    let mut r = Rig::new("delete");
    r.app.tree_sel = Some(r.p("a.txt"));
    r.app.focus = Focus::Tree;
    r.key(Key::Delete, Modifiers::SHIFT);
    assert!(r.dir.join("a.txt").exists());
    r.accept();
    assert!(!r.dir.join("a.txt").exists());
    // no editor, Shift+Delete não apaga arquivos
    r.app.tree_sel = Some(r.p("pasta"));
    r.app.focus = Focus::Editor;
    r.key(Key::Delete, Modifiers::SHIFT);
    assert!(r.app.modal.is_none());
}

/// O egui entrega o Shift+Delete do Windows como "recortar".
#[cfg(windows)]
#[test]
fn shift_delete_arrives_as_cut_on_windows() {
    let mut r = Rig::new("cut");
    r.app.tree_sel = Some(r.p("a.txt"));
    r.app.focus = Focus::Tree;
    r.frame(vec![Event::Cut], Modifiers::CTRL);
    assert!(r.app.modal.is_none(), "Ctrl+X não apaga");
    r.frame(vec![Event::Cut], Modifiers::SHIFT);
    r.accept();
    assert!(!r.dir.join("a.txt").exists());
}

/// Um arquivo e uma pasta fora do projeto.
fn from_outside(r: &Rig) -> (PathBuf, PathBuf) {
    let d = r.dir.parent().unwrap().join("fora");
    std::fs::create_dir_all(d.join("fotos")).unwrap();
    std::fs::write(d.join("nota.txt"), "de fora").unwrap();
    std::fs::write(d.join("fotos/f.txt"), "foto").unwrap();
    (d.join("nota.txt"), d.join("fotos"))
}

#[test]
fn files_from_outside_dropped_on_the_tree_move_into_the_project() {
    let mut r = Rig::new("in");
    let (note, photos) = from_outside(&r);
    let pasta = r.at("pasta");
    r.dropped = vec![note.clone(), photos.clone()];
    r.frame(vec![], Modifiers::NONE);
    assert!(r.app.modal.is_none() && r.app.docs.is_empty(), "espera saber onde caiu");
    r.mouse(Event::PointerMoved(pasta));
    assert!(note.exists(), "nada muda antes da resposta");
    r.accept();
    assert!(!note.exists() && !photos.exists());
    assert_eq!(std::fs::read_to_string(r.dir.join("pasta/nota.txt")).unwrap(), "de fora");
    assert!(r.dir.join("pasta/fotos/f.txt").exists() && r.app.docs.is_empty());
}

#[test]
fn files_from_outside_dropped_on_the_editor_only_open() {
    let mut r = Rig::new("read");
    let (note, _) = from_outside(&r);
    r.dropped = vec![note.clone()];
    r.mouse(Event::PointerMoved(Pos2::new(700.0, 300.0)));
    assert!(r.app.modal.is_none() && note.exists());
    assert_eq!(PathBuf::from(&r.app.docs[0].path), note);
}

#[test]
fn without_the_mouse_position_the_file_only_opens() {
    let mut r = Rig::new("nopos");
    let (note, _) = from_outside(&r);
    r.dropped = vec![note.clone()];
    for _ in 0..24 { r.frame(vec![], Modifiers::NONE); }
    assert!(r.app.modal.is_none() && note.exists());
    assert_eq!(r.app.docs.len(), 1);
}
