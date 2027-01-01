use super::*;
use eframe::egui::{epaint::ClippedShape, Event, PointerButton, RawInput, Shape};
use std::time::{Duration, Instant};

const SCREEN: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1000.0, 700.0) };

struct Rig { app: App, time: f64, dir: std::path::PathBuf }

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("ced-search-ui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("proj/pasta")).unwrap();
        std::fs::write(dir.join("proj/pasta/Receita.txt"), "bolo\n").unwrap();
        std::fs::write(dir.join("proj/lista.txt"), "a receita da torta\n").unwrap();
        let mut app = App::new(egui::Context::default(), crate::settings::Settings::load(&dir.join("settings.ini")));
        app.set_root(dir.join("proj").to_str().unwrap());
        app.search_show();
        Rig { app, time: 0.0, dir }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<ClippedShape> {
        self.time += 0.1;
        let raw = RawInput { screen_rect: Some(SCREEN), time: Some(self.time), focused: true, events, ..Default::default() };
        let ctx = self.app.ctx.clone();
        ctx.run(raw, |ctx| eframe::App::update(&mut self.app, ctx, &mut eframe::Frame::_new_kittest())).shapes
    }

    fn search(&mut self, text: &str) -> Vec<ClippedShape> {
        for _ in 0..3 { self.frame(vec![]); }
        self.frame(vec![Event::Text(text.into())]);
        let end = Instant::now() + Duration::from_secs(15);
        while self.app.search.last_query != text || self.app.search.running {
            assert!(Instant::now() < end, "a busca não terminou");
            std::thread::sleep(Duration::from_millis(20));
            self.frame(vec![]);
        }
        self.frame(vec![])
    }

    fn click(&mut self, pos: Pos2) {
        let b = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        for e in [Event::PointerMoved(pos), b(true), b(false)] { self.frame(vec![e]); }
    }
}

impl Drop for Rig { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

fn texts(v: &[ClippedShape]) -> Vec<(Pos2, String)> {
    fn add(s: &Shape, out: &mut Vec<(Pos2, String)>) {
        match s { Shape::Text(t) => out.push((t.pos + t.galley.size() / 2.0, t.galley.text().to_string())), Shape::Vec(v) => v.iter().for_each(|s| add(s, out)), _ => {} }
    }
    let mut out = Vec::new();
    for s in v { add(&s.shape, &mut out); }
    out
}

#[test]
fn the_card_stays_in_the_middle_and_fits_small_windows() {
    for size in [Vec2::new(1920.0, 1040.0), Vec2::new(640.0, 400.0)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        for open in [0.0, 0.5, 1.0] {
            let r = card(screen, open);
            assert!((r.center() - screen.center()).length() < 0.1 && screen.contains_rect(r), "{size} {open}: {r}");
        }
    }
}

#[test]
fn the_empty_field_shows_only_the_magnifier() {
    let mut r = Rig::new("vazio");
    for _ in 0..3 { r.frame(vec![]); }
    let shapes = r.frame(vec![]);
    let inside = card(SCREEN, 0.0);
    // o resto da janela continua desenhado por baixo do cartão
    let near: Vec<_> = texts(&shapes).into_iter().filter(|(p, s)| inside.contains(*p) && s.to_lowercase().contains("search files and contents")).filter(|(_, s)| !s.contains("Ctrl")).collect();
    assert!(near.is_empty(), "{near:?}");
    assert!(r.app.ctx.wants_keyboard_input(), "já dá para digitar");
}

#[test]
fn a_result_opens_with_enter_or_a_click_and_outside_closes() {
    let mut r = Rig::new("abrir");
    let shapes = r.search("receita");
    assert_eq!(r.app.search.hits.len(), 2, "{:?}", r.app.search.hits);
    let (at, _) = texts(&shapes).into_iter().find(|(_, s)| s.starts_with("lista.txt:1")).expect("o acerto no texto");
    assert!(card(SCREEN, 1.0).contains(at));
    r.click(card(SCREEN, 1.0).left_bottom() + Vec2::new(300.0, -10.0));
    assert!(r.app.search.open, "clicar no próprio cartão não fecha");
    r.click(at);
    assert!(!r.app.search.open && r.app.docs[r.app.active].path.ends_with("lista.txt"));

    r.app.search_show();
    r.search("receita");
    r.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert!(!r.app.search.open && r.app.docs[r.app.active].path.ends_with("Receita.txt"), "o nome do arquivo vem primeiro");

    r.app.search_show();
    for _ in 0..3 { r.frame(vec![]); }
    r.click(Pos2::new(20.0, 690.0));
    assert!(!r.app.search.open);
}

#[test]
fn the_typed_part_of_a_name_is_found_in_any_case() {
    assert_eq!(split("src/ext/mod.rs"), ("src/ext", "mod.rs"));
    assert_eq!(split(r"src\mod.rs"), ("src", "mod.rs"));
    assert_eq!(found("Ação.RS", "ção"), (1, 4));
    assert_eq!(found("mod.rs", "x"), (0, 0));
    assert_eq!(found("mod.rs", ""), (0, 0));
}
