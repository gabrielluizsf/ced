//! A tela de extensões sem janela: entra clique, sai escolha.
use super::*;
use crate::ext::bundled::MANAGER;
use crate::ext::registry::Registry;
use crate::ext::{ExtHost, State};
use eframe::egui::{Event, PointerButton};

struct Rig { ctx: egui::Context, app: App, size: Vec2, time: f64, texts: Vec<(String, Rect)> }

impl Rig {
    fn new(width: f32) -> Rig {
        let ctx = egui::Context::default();
        let base = std::env::temp_dir().join(format!("ced-manager-{}", std::process::id()));
        let mut app = App::new(ctx.clone(), crate::settings::Settings::load(&base.join("settings.ini")));
        // só as embutidas, com um registro de mentira: nada do usuário é lido nem gravado
        app.ext.reg = Registry::load(&base.join("extensions.json"));
        app.ext.host.load_all(&base.join("none"), &app.ext.reg);
        let mut r = Rig { ctx, app, size: Vec2::new(width, 700.0), time: 0.0, texts: vec![] };
        for _ in 0..3 { r.frame(vec![]); }
        r
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput { time: Some(self.time), focused: true, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), events, ..Default::default() };
        let app = &mut self.app;
        let out = self.ctx.run(raw, |ctx| { egui::CentralPanel::default().show(ctx, |ui| app.ext_manager(ui)); });
        self.texts = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))), _ => None }).collect();
    }

    fn at(&self, text: &str) -> Option<Rect> { self.texts.iter().find(|t| t.0 == text).map(|t| t.1) }

    fn click(&mut self, p: Pos2) {
        let press = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.frame(vec![]);
    }

    fn picked(&self) -> Option<&str> { self.app.ext.view.picked.as_ref().map(|p| p.0.as_str()) }
}

#[test]
fn wide_screen_shows_the_list_and_the_details_together() {
    let mut r = Rig::new(1100.0);
    assert!(r.at("Search extensions").is_some() && r.at("Permissions").is_some(), "{:?}", r.texts);
    r.click(r.at("Docker").unwrap().center());
    assert_eq!(r.picked(), Some("docker"));
    assert!(r.at("Runs the docker program (list, start, stop, remove, view logs)").is_some());
    assert!(r.at("Search extensions").is_some());
}

#[test]
fn narrow_screen_goes_to_the_details_and_back() {
    let mut r = Rig::new(480.0);
    assert!(r.at("Permissions").is_none());
    r.click(r.at("Docker").unwrap().center());
    assert!(r.at("Permissions").is_some() && r.at("Search extensions").is_none());
    let title = r.at("Docker").unwrap();
    // o botão de voltar fica logo acima do cartão, à esquerda
    r.click(Pos2::new(26.0, title.top() - 42.0));
    assert_eq!(r.picked(), None);
    assert!(r.at("Search extensions").is_some());
}

#[test]
fn the_switch_asks_to_turn_off_without_opening_the_row() {
    let mut r = Rig::new(480.0);
    let infos = r.app.ext.host.infos();
    let docker = infos.iter().find(|i| i.manifest.id == "docker").unwrap();
    let area = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 54.0));
    let mut run = |spot: Pos2| {
        let mut got = Vec::new();
        let press = |pressed| Event::PointerButton { pos: spot, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        for events in [vec![Event::PointerMoved(spot)], vec![press(true)], vec![press(false)]] {
            r.time += 0.05;
            let raw = egui::RawInput { time: Some(r.time), focused: true, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, r.size)), events, ..Default::default() };
            let app = &r.app;
            let _ = r.ctx.run(raw, |ctx| { egui::CentralPanel::default().show(ctx, |ui| {
                let mut act = None;
                app.ext_list_row(&mut ui.new_child(UiBuilder::new().max_rect(area)), docker, "Docker", "about", false, &mut act);
                if let Some(a) = act { got.push(match a { Act::Turn(id, on) => format!("{id} {on}"), Act::Pick(p) => format!("pick {}", p.unwrap().0), Act::Remove(id) => format!("remove {id}") }); }
            }); });
        }
        got
    };
    assert_eq!(run(Pos2::new(area.right() - 12.0 - switch::SIZE.x / 2.0, area.center().y)), ["docker false"]);
    assert_eq!(run(area.left_center() + Vec2::new(80.0, 0.0)), ["pick docker"]);
}

#[test]
fn turned_off_extension_does_not_run_and_the_ones_of_the_editor_always_do() {
    let d = std::env::temp_dir().join(format!("ced-manager-off-{}", std::process::id()));
    let mut reg = Registry::load(&d.join("extensions.json"));
    reg.set_off("docker", true).unwrap();
    reg.set_off(MANAGER, true).unwrap();
    reg.set_off("icons", true).unwrap();
    let mut h = ExtHost::new();
    h.load_all(&d.join("none"), &reg);
    let state = |id: &str| h.infos().into_iter().find(|i| i.manifest.id == id).unwrap().state;
    assert_eq!(state("docker"), State::Off);
    assert_eq!((state(MANAGER), state("icons")), (State::Active, State::Active));
    assert!(h.file_icons().contains_key("rs"));
    // só desenhos ou cores: nada de botão na barra de cima
    assert!(h.panels().iter().all(|p| p.ext != "icons" && p.ext != "carbon"));
    let panels: Vec<String> = h.panels().into_iter().map(|p| p.key).collect();
    assert!(!panels.iter().any(|k| k.starts_with("docker/")), "sem botão na barra: {panels:?}");
    assert!(panels.contains(&format!("{MANAGER}/main")));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn without_the_agents_the_robot_button_goes_away_and_the_machine_stays() {
    let d = std::env::temp_dir().join(format!("ced-manager-agents-{}", std::process::id()));
    let load = |off: &[&str]| {
        let mut reg = Registry::load(&d.join(format!("{}.json", off.join("-"))));
        for id in off { reg.set_off(id, true).unwrap(); }
        let mut h = ExtHost::new();
        h.load_all(&d.join("none"), &reg);
        let robot = h.panels().iter().any(|p| p.key == "agents/main");
        (robot, h.status_items().into_iter().map(|i| i.0).collect::<Vec<_>>())
    };
    assert_eq!(load(&[]), (true, vec!["machine".to_string()]));
    assert_eq!(load(&["agents"]), (false, vec!["machine".to_string()]));
    assert_eq!(load(&["machine"]), (true, vec![]));
    std::fs::remove_dir_all(d).unwrap();
}
