//! A barra de título própria e as beiradas, sem janela: entra evento, sai comando de janela.
use crate::app::{App, Focus};
use eframe::egui::{self, viewport::ResizeDirection, Event, Id, Key, PointerButton, Pos2, Rect, ViewportCommand, ViewportId};
use eframe::App as _;

struct Rig { ctx: egui::Context, app: App, size: egui::Vec2, time: f64, maximized: bool, fullscreen: bool, shapes: Vec<egui::epaint::ClippedShape> }

impl Rig {
    fn new(width: f32) -> Rig {
        let ctx = egui::Context::default();
        let base = std::env::temp_dir().join(format!("ced-titlebar-{}", std::process::id()));
        let app = App::new(ctx.clone(), crate::settings::Settings::load(&base.join("settings.ini")));
        let mut rig = Rig { ctx, app, size: egui::vec2(width, 400.0), time: 0.0, maximized: false, fullscreen: false, shapes: Vec::new() };
        rig.frame(vec![]);
        rig.frame(vec![]);
        rig
    }

    fn input(&mut self, events: Vec<Event>) -> egui::RawInput {
        self.time += 0.05;
        let mut raw = egui::RawInput { time: Some(self.time), focused: true, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), events, ..Default::default() };
        let view = raw.viewports.entry(ViewportId::ROOT).or_default();
        (view.maximized, view.fullscreen) = (Some(self.maximized), Some(self.fullscreen));
        raw
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<ViewportCommand> {
        let mut raw = self.input(events);
        let (ctx, app) = (self.ctx.clone(), &mut self.app);
        app.raw_input_hook(&ctx, &mut raw);
        let out = ctx.run(raw, |ctx| {
            app.ui_top(ctx);
            crate::window_edges::paint(ctx, app.theme);
        });
        self.shapes = out.shapes;
        out.viewport_output[&ViewportId::ROOT].commands.iter().filter(|c| !matches!(c, ViewportCommand::Title(_))).cloned().collect()
    }

    /// O quadro inteiro do editor, para os atalhos; só devolve os pedidos de tela cheia.
    fn key(&mut self, key: Key) -> Vec<ViewportCommand> {
        let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        // solta antes, senão o egui trata o segundo aperto como repetição
        self.frame(vec![ev(false)]);
        let raw = self.input(vec![ev(true)]);
        let (ctx, app, mut frame) = (self.ctx.clone(), &mut self.app, eframe::Frame::_new_kittest());
        let out = ctx.run(raw, |ctx| app.update(ctx, &mut frame));
        out.viewport_output[&ViewportId::ROOT].commands.iter().filter(|c| matches!(c, ViewportCommand::Fullscreen(_))).cloned().collect()
    }

    fn rect(&self, id: &str) -> Rect { self.ctx.read_response(Id::new(id)).unwrap_or_else(|| panic!("sem {id}")).rect }

    fn press(pos: Pos2, pressed: bool) -> Event { Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() } }

    fn click(&mut self, pos: Pos2) -> Vec<ViewportCommand> {
        let mut out = self.frame(vec![Event::PointerMoved(pos)]);
        out.extend(self.frame(vec![Self::press(pos, true)]));
        out.extend(self.frame(vec![Self::press(pos, false)]));
        out.extend(self.frame(vec![]));
        out
    }

    fn drag(&mut self, from: Pos2) -> Vec<ViewportCommand> {
        let to = from + egui::vec2(30.0, 40.0);
        let mut out = self.frame(vec![Event::PointerMoved(from)]);
        out.extend(self.frame(vec![Self::press(from, true)]));
        out.extend(self.frame(vec![Event::PointerMoved(to)]));
        out.extend(self.frame(vec![Self::press(to, false)]));
        out
    }
}

#[test]
fn window_buttons_send_their_command() {
    let mut rig = Rig::new(900.0);
    for (id, cmd) in [("window-close", ViewportCommand::Close), ("window-minimize", ViewportCommand::Minimized(true)), ("window-maximize", ViewportCommand::Maximized(true))] {
        let at = rig.rect(id).center();
        assert_eq!(rig.click(at), vec![cmd], "{id}");
    }
    rig.maximized = true;
    let at = rig.rect("window-maximize").center();
    assert_eq!(rig.click(at), vec![ViewportCommand::Maximized(false)]);
}

#[test]
fn empty_bar_moves_the_window_and_buttons_do_not() {
    let mut rig = Rig::new(900.0);
    for id in ["titlebar-free", "titlebar-brand"] {
        let at = rig.rect(id).center();
        assert_eq!(rig.drag(at), vec![ViewportCommand::StartDrag], "{id}");
    }
    for id in ["window-close", "window-minimize", "window-maximize"] {
        let at = rig.rect(id).center();
        assert!(!rig.drag(at).contains(&ViewportCommand::StartDrag), "{id}");
    }
    // os botões de ícone da esquerda e da direita ficam fora da área que arrasta
    let free = rig.rect("titlebar-free");
    let right = Pos2::new(free.right() + 20.0, free.center().y);
    let left = Pos2::new(rig.rect("titlebar-brand").right() + 30.0, free.center().y);
    for at in [right, left] { assert!(!rig.drag(at).contains(&ViewportCommand::StartDrag), "{at:?}"); }
}

#[test]
fn double_click_on_empty_bar_toggles_maximize() {
    let mut rig = Rig::new(900.0);
    let at = rig.rect("titlebar-free").center();
    let mut out = rig.click(at);
    out.extend(rig.click(at));
    assert_eq!(out, vec![ViewportCommand::Maximized(true)]);
}

#[test]
fn edge_press_begins_resize_unless_maximized() {
    use ResizeDirection::*;
    let mut rig = Rig::new(900.0);
    let cases = [((450.0, 2.0), North), ((450.0, 398.0), South), ((2.0, 200.0), West), ((898.0, 200.0), East),
        ((2.0, 2.0), NorthWest), ((898.0, 2.0), NorthEast), ((2.0, 398.0), SouthWest), ((898.0, 398.0), SouthEast)];
    for ((x, y), dir) in cases {
        assert_eq!(rig.click(Pos2::new(x, y)), vec![ViewportCommand::BeginResize(dir)], "{x},{y}");
    }
    let inside = Pos2::new(450.0, 200.0);
    assert!(rig.click(inside).is_empty());
    rig.maximized = true;
    for ((x, y), _) in cases {
        assert!(!rig.click(Pos2::new(x, y)).iter().any(|c| matches!(c, ViewportCommand::BeginResize(_))), "{x},{y}");
    }
}

fn title_rect(shape: &egui::Shape) -> Option<Rect> {
    match shape {
        egui::Shape::Text(t) if t.galley.text().starts_with("ced — ") => Some(t.galley.rect.translate(t.pos.to_vec2())),
        egui::Shape::Vec(v) => v.iter().find_map(title_rect),
        _ => None,
    }
}

#[test]
fn title_never_overlaps_the_buttons_at_minimum_width() {
    for (width, shows) in [(640.0, true), (1366.0, true), (400.0, false)] {
        let mut rig = Rig::new(width);
        rig.app.root = Some(format!("/tmp/{}", "nome-bem-comprido-".repeat(12)));
        rig.frame(vec![]);
        rig.frame(vec![]);
        let title = rig.shapes.iter().find_map(|s| title_rect(&s.shape));
        assert_eq!(title.is_some(), shows, "largura {width}");
        let Some(title) = title else { continue };
        let free = rig.rect("titlebar-free");
        assert!(free.left() <= title.left() && title.right() <= free.right(), "{width}: {title:?} fora de {free:?}");
        assert!(title.right() < rig.rect("window-minimize").left());
        assert!(rig.rect("window-close").right() <= width);
    }
}

#[test]
fn f11_enters_and_leaves_full_screen_even_from_the_terminal() {
    let mut rig = Rig::new(900.0);
    assert!(rig.app.root.is_none(), "vale sem pasta aberta");
    assert_eq!(rig.key(Key::F11), vec![ViewportCommand::Fullscreen(true)]);
    rig.fullscreen = true;
    assert_eq!(rig.key(Key::F11), vec![ViewportCommand::Fullscreen(false)]);
    rig.app.focus = Focus::Term;
    assert_eq!(rig.key(Key::F11), vec![ViewportCommand::Fullscreen(false)]);
}

#[test]
fn full_screen_bar_does_not_drag_and_leaves_full_screen() {
    let mut rig = Rig::new(900.0);
    rig.fullscreen = true;
    rig.frame(vec![]);
    for id in ["titlebar-free", "titlebar-brand"] {
        let at = rig.rect(id).center();
        assert!(rig.drag(at).is_empty(), "{id}");
    }
    let at = rig.rect("window-maximize").center();
    assert_eq!(rig.click(at), vec![ViewportCommand::Fullscreen(false)]);
    // espera passar o intervalo, para o clique no botão não contar no duplo clique
    rig.time += 1.0;
    let at = rig.rect("titlebar-free").center();
    let mut out = rig.click(at);
    out.extend(rig.click(at));
    assert_eq!(out, vec![ViewportCommand::Fullscreen(false)]);
}
