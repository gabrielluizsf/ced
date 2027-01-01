use super::*;
use crate::app::{ConfirmAction, Modal};
use eframe::egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape};

struct Rig { app: App, time: f64 }

impl Rig {
    fn frame(&mut self, events: Vec<Event>) -> Vec<(Pos2, String)> {
        self.time += 0.1;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 720.0))), time: Some(self.time), focused: true, events, ..Default::default() };
        let ctx = self.app.ctx.clone();
        let out = ctx.run(raw, |ctx| eframe::App::update(&mut self.app, ctx, &mut eframe::Frame::_new_kittest()));
        fn add(s: &Shape, v: &mut Vec<(Pos2, String)>) {
            match s { Shape::Text(t) => v.push((t.pos + t.galley.size() / 2.0, t.galley.text().into())), Shape::Vec(x) => x.iter().for_each(|s| add(s, v)), _ => {} }
        }
        let mut v = vec![];
        for s in &out.shapes { add(&s.shape, &mut v); }
        v
    }
    fn click(&mut self, text: &str) {
        for _ in 0..3 { self.frame(vec![]); }
        // o último desenhado é o de cima
        let pos = self.frame(vec![]).into_iter().rfind(|(_, s)| s == text).unwrap_or_else(|| panic!("{text} não está na tela")).0;
        let b = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        for e in [Event::PointerMoved(pos), b(true), b(false)] { self.frame(vec![e]); }
    }
}

#[test]
fn the_installer_is_shown_whole_over_the_question_and_installs_nothing() {
    let d = std::env::temp_dir().join(format!("ced-lsp-script-{}", std::process::id()));
    let mut r = Rig { app: App::new(egui::Context::default(), crate::settings::Settings::load(&d.join("settings.ini"))), time: 0.0 };
    for l in lang::LANGS {
        r.app.modal = Some(Modal::Confirm { msg: "?".into(), ok: "Install".into(), danger: false, action: ConfirmAction::InstallLsp(l) });
        r.click("View code");
        let code = lang::lsp_install_script(l).unwrap();
        let shown = r.app.lsp_script.as_ref().unwrap_or_else(|| panic!("{}", l.name));
        assert_eq!((shown.text.as_str(), shown.job.text.as_str()), (code.trim_start_matches('\u{feff}'), code.trim_start_matches('\u{feff}')), "o mesmo que vai rodar");
        assert!(shown.job.sections.len() > 5, "colorido");
        for _ in 0..3 { r.frame(vec![]); }
        assert!(r.frame(vec![]).iter().any(|(_, s)| *s == shown_text(&r)), "na tela");
        if l.id == lang::LANGS[0].id { r.click("Close"); } else { r.frame(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]); }
        assert!(r.app.lsp_script.is_none());
        assert!(matches!(r.app.modal, Some(Modal::Confirm { .. })), "fechar o código volta para a pergunta");
    }
    assert!(r.app.panes.values().all(|p| !p.started()));
}

fn shown_text(r: &Rig) -> String { r.app.lsp_script.as_ref().unwrap().text.clone() }
