use super::*;
use eframe::egui::{Event, Pos2, Rect};

fn v(s: &str) -> Vec<String> { s.split_whitespace().map(str::to_string).collect() }

#[test]
fn the_saved_order_wins_and_new_items_go_beside_their_neighbour() {
    let d = v("a b git | theme");
    assert_eq!(arrange(&[], &d), d);
    assert_eq!(arrange(&v("theme b a | git"), &d), v("theme b a | git"));
    assert_eq!(arrange(&v("b a | theme"), &d), v("b git a | theme"), "extensão nova");
    assert_eq!(arrange(&v("a a sumiu b"), &d), v("a sumiu b git | theme"), "repetido, desligado e sem o espaço do título");
}

#[test]
fn the_icon_goes_where_the_mouse_is() {
    let places: Vec<(String, f32)> = [("a", 10.0), ("b", 20.0), ("|", 50.0), ("c", 90.0)].map(|(s, x)| (s.to_string(), x)).to_vec();
    let go = |id: &str, x: f32| { let mut o = v("a oculto b | c"); place(&mut o, id, &places, x); o };
    assert_eq!(go("a", 30.0), v("oculto b a | c"));
    assert_eq!(go("a", 60.0), v("oculto b | a c"));
    assert_eq!(go("a", 99.0), v("oculto b | c a"));
    assert_eq!(go("c", 0.0), v("c a oculto b |"));
    assert_eq!(go("a", 12.0), v("oculto a b | c"));
    let mut o = v("a");
    place(&mut o, "a", &[], 5.0);
    assert_eq!(o, v("a"));
}

struct Rig { app: App, time: f64, dir: std::path::PathBuf }

impl Rig {
    fn new(n: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("ced-bar-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = App::new(egui::Context::default(), crate::settings::Settings::load(&dir.join("settings.ini")));
        let mut r = Rig { app, time: 0.0, dir };
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }
    fn frame(&mut self, events: Vec<Event>) { self.sent(events); }
    /// O que o quadro pediu à janela.
    fn sent(&mut self, events: Vec<Event>) -> Vec<egui::ViewportCommand> {
        self.time += 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 600.0))), time: Some(self.time), events, ..Default::default() };
        let ctx = self.app.ctx.clone();
        let out = ctx.run(raw, |ctx| eframe::App::update(&mut self.app, ctx, &mut eframe::Frame::_new_kittest()));
        out.viewport_output.into_values().flat_map(|v| v.commands).collect()
    }
    fn button(&mut self, pos: Pos2, pressed: bool) { self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }]); }
    fn at(&self, id: &str) -> Pos2 { Pos2::new(self.app.bar.places.iter().find(|p| p.0 == id).unwrap().1, 20.0) }
    fn seen(&self) -> Vec<&str> { self.app.bar.places.iter().map(|p| p.0.as_str()).collect() }
    /// Aperta em `id` e leva até `x`, sem soltar.
    fn carry(&mut self, id: &str, x: f32) -> Pos2 {
        let from = self.at(id);
        self.frame(vec![Event::PointerMoved(from)]);
        self.button(from, true);
        let to = Pos2::new(x, 20.0);
        for k in 1..=10 { self.frame(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 10.0))]); }
        self.frame(vec![]);
        to
    }
    fn saved(&self) -> Vec<String> { crate::settings::Settings::load(&self.dir.join("settings.ini")).bar }
}

/// Os que só aceitavam clique deixavam o arrasto passar para a barra, e a janela andava no lugar do ícone.
#[test]
fn dragging_any_icon_moves_it_and_not_the_window() {
    let mut r = Rig::new("todos");
    r.app.load_extensions();
    r.app.root = Some(r.dir.to_string_lossy().into_owned());
    for _ in 0..3 { r.frame(vec![]); }
    let all: Vec<String> = r.seen().into_iter().map(str::to_string).collect();
    for id in ["open_file", "open_folder", "test", "run", "git/main", "theme", "settings"] { assert!(all.iter().any(|a| a == id), "{id}: {all:?}"); }
    for id in &all {
        let (from, to) = (r.at(id), Pos2::new(r.at(id).x + 9.0, 24.0));
        let mut sent = r.sent(vec![Event::PointerMoved(from)]);
        r.button(from, true);
        for k in 1..=5 { sent.extend(r.sent(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 5.0))])); }
        assert!(!sent.contains(&egui::ViewportCommand::StartDrag), "{id} moveu a janela");
        assert_eq!(r.app.bar.moving.as_ref().map(|m| &m.0), Some(id));
        r.button(to, false);
        assert!(r.app.modal.is_none(), "{id}: arrastar não é clicar");
    }
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn icons_are_dragged_across_the_bar_and_stay_there() {
    let mut r = Rig::new("arrasta");
    assert_eq!(r.seen(), ["open_file", "open_folder", "theme", "settings"]);
    let end = r.at("open_folder").x + 12.0;
    let to = r.carry("open_file", end);
    assert_eq!(r.seen()[..2], ["open_folder", "open_file"], "muda já durante o arrasto");
    for _ in 0..4 { r.frame(vec![]); assert_eq!(r.seen()[..2], ["open_folder", "open_file"], "parado, não fica trocando"); }
    assert!(r.saved().is_empty(), "só guarda ao soltar");
    r.button(to, false);
    assert!(r.app.modal.is_none(), "arrastar não é clicar");
    assert_eq!(r.saved()[..2], ["open_folder", "open_file"]);
    let x = r.at("settings").x - 1.0;
    let to = r.carry("open_file", x);
    r.button(to, false);
    r.frame(vec![]);
    assert_eq!(r.seen(), ["open_folder", "theme", "open_file", "settings"], "para o outro lado do título");
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn a_click_still_clicks_and_escape_gives_up() {
    let mut r = Rig::new("clica");
    r.carry("open_folder", 5.0);
    assert_eq!(r.seen()[0], "open_folder");
    r.frame(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert_eq!(r.seen()[0], "open_file");
    r.button(Pos2::new(5.0, 20.0), false);
    r.frame(vec![]);
    assert!(r.app.s.bar.is_empty() && r.app.modal.is_none());
    let p = r.at("settings");
    r.frame(vec![Event::PointerMoved(p)]);
    r.button(p, true);
    r.button(p, false);
    assert!(matches!(r.app.modal, Some(Modal::Settings)));
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn open_buttons_keep_clicking_after_becoming_draggable() {
    let mut r = Rig::new("open-buttons");
    for id in ["open_file", "open_folder"] {
        let p = r.at(id);
        r.frame(vec![Event::PointerMoved(p)]);
        r.button(p, true);
        r.button(p, false);
        assert!(matches!(r.app.modal, Some(Modal::Pick(_))), "{id} must open its picker");
        r.app.modal = None;
        r.frame(vec![]);
    }
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn going_back_to_the_first_order_saves_nothing() {
    let mut r = Rig::new("volta");
    r.app.s.bar = v("open_folder open_file test run | theme settings");
    r.frame(vec![]);
    let to = r.carry("open_file", 5.0);
    r.button(to, false);
    r.frame(vec![]);
    assert!(r.app.s.bar.is_empty() && r.saved().is_empty());
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[test]
fn hidden_icons_leave_no_hole() {
    let mut r = Rig::new("buraco");
    r.app.load_extensions();
    r.app.s.bar = v("open_file test git/main sumiu/x docker/main run open_folder agents/main extensions/main | theme settings");
    r.frame(vec![]);
    r.frame(vec![]);
    let (a, b) = (r.at("open_file").x, r.at("open_folder").x);
    r.app.s.bar = v("open_file open_folder test run | theme settings");
    r.frame(vec![]);
    r.frame(vec![]);
    assert_eq!(b - a, r.at("open_folder").x - r.at("open_file").x);
    let _ = std::fs::remove_dir_all(&r.dir);
}

/// Com 1800 mudanças no Git o botão fica mais largo, e os vizinhos abrem espaço: nada fica por cima de nada.
#[test]
fn a_long_number_widens_its_button_and_covers_nobody() {
    let mut r = Rig::new("numero");
    r.app.load_extensions();
    r.app.root = Some(r.dir.to_string_lossy().into_owned());
    let mut gaps = Vec::new();
    for n in ["", "7", "542", "1800", "23456"] {
        r.app.ext.host.show_badge("git", n);
        for _ in 0..3 { r.frame(vec![]); }
        let mut xs: Vec<f32> = r.app.bar.places.iter().map(|p| p.1).collect();
        xs.sort_by(f32::total_cmp);
        let i = xs.iter().position(|x| *x == r.at("git/main").x).unwrap();
        gaps.push(xs[i + 1] - xs[i - 1]);
    }
    assert_eq!(gaps[0], gaps[1], "um algarismo não muda a barra");
    assert!(gaps[2] > gaps[1] && gaps[3] > gaps[2], "{gaps:?}");
    assert!(gaps.iter().all(|g| *g < gaps[0] + 20.0), "nunca cresce demais: {gaps:?}");
    let _ = std::fs::remove_dir_all(&r.dir);
}
