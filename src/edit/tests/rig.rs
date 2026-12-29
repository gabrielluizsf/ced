//! Os dois campos lado a lado, cada um na sua tela, recebendo os mesmos eventos.
use super::{old, reference::{self, Old}};
use crate::doc::Doc;
use crate::edit::{view::{self, Look, Shown}, At, Sel};
use crate::highlight::Highlighter;
use crate::theme::theme_find;
use eframe::egui::{self, Event, FontId, Id, Key, Modifiers, PointerButton, Pos2, Rect};

pub const ID: &str = "campo";

pub struct Screen { pub ctx: egui::Context, pub out: egui::FullOutput }

pub struct Rig { pub old: Old, pub new: Doc, pub a: Screen, pub b: Screen, pub hl: Highlighter, pub shown: Shown, pub time: f64, pub size: egui::Vec2, pub font: f32, pub ppp: f32 }

pub fn key(k: Key, m: Modifiers) -> Event { Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m } }
pub fn text(s: &str) -> Event { Event::Text(s.into()) }
pub fn button(pos: Pos2, pressed: bool, m: Modifiers) -> Event { Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: m } }

pub const SHIFT: Modifiers = Modifiers::SHIFT;
pub const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

impl Rig {
    pub fn new(body: &str) -> Rig { Rig::with(body, "a.rs", 1.0, 13.0) }

    pub fn with(body: &str, name: &str, ppp: f32, font: f32) -> Rig {
        let screen = || { let ctx = egui::Context::default(); ctx.set_os(egui::os::OperatingSystem::Nix); theme_find("ice").apply(&ctx); Screen { ctx, out: Default::default() } };
        let mut new = Doc::open_text(name, body);
        new.use_tabs = false;
        let mut r = Rig { old: Old { text: body.into(), path: name.into(), unit: "    ", diags: vec![], colors: None }, new, a: screen(), b: screen(), hl: Highlighter::new(), shown: Shown::default(), time: 0.0, size: egui::vec2(640.0, 320.0) / ppp, font, ppp };
        for s in [&r.a, &r.b] { s.ctx.memory_mut(|m| m.request_focus(Id::new(ID))); }
        r.frame(vec![]);
        // o antigo abria com o cursor no fim do texto
        r.put((0, 0), (0, 0));
        r
    }

    pub fn frame(&mut self, events: Vec<Event>) { self.frame_with(events, Modifiers::NONE) }

    pub fn frame_with(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 0.05;
        let input = |ppp: f32| {
            let mut i = egui::RawInput { time: Some(self.time), events: events.clone(), modifiers, focused: true, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), ..Default::default() };
            i.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
            i
        };
        let (t, font, id) = (theme_find("ice"), FontId::monospace(self.font), Id::new(ID));
        let (d, hl) = (&mut self.old, &self.hl);
        self.a.out = self.a.ctx.run(input(self.ppp), |ctx| { egui::CentralPanel::default().show(ctx, |ui| reference::show(ui, d, id, t, hl, &font)); });
        let (d, shown) = (&mut self.new, &mut self.shown);
        self.b.out = self.b.ctx.run(input(self.ppp), |ctx| { egui::CentralPanel::default().show(ctx, |ui| *shown = view::show(ui, d, id, &Look { theme: t, hl, font: font.clone(), center: false })); });
    }

    pub fn press(&mut self, k: Key, m: Modifiers) { self.frame_with(vec![key(k, m)], m) }
    pub fn put(&mut self, tail: At, head: At) {
        self.new.field.place(Sel { tail, head });
        let i = |at: At| old::char_idx(&self.old.text, at.0, at.1);
        reference::select(&self.a.ctx, Id::new(ID), i(tail), i(head));
        self.frame(vec![]);
    }
    /// Onde a última tecla deixou o campo antigo.
    pub fn old_sel(&self) -> Sel {
        let (tail, head) = reference::selection(&self.a.ctx, Id::new(ID));
        Sel { tail: old::line_col(&self.old.text, tail), head: old::line_col(&self.old.text, head) }
    }
    pub fn same(&self, what: &str) {
        assert!(*self.new.text == self.old.text, "{what}\nnovo  {:?}\nantigo {:?}", &*self.new.text, self.old.text);
        assert_eq!(self.new.field.sel, self.old_sel(), "{what}\n{:?}", self.old.text);
    }
    /// Texto copiado neste quadro.
    pub fn copied(o: &egui::FullOutput) -> Option<String> {
        o.platform_output.commands.iter().find_map(|c| match c { egui::OutputCommand::CopyText(s) => Some(s.clone()), _ => None })
    }
}

/// Sorteio repetível.
pub struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % n as u64) as usize }
    pub fn pick<T: Copy>(&mut self, v: &[T]) -> T { v[self.roll(v.len())] }
}

/// Só o campo novo, para medir.
pub struct Solo { ctx: egui::Context, doc: Doc, hl: Highlighter, time: f64 }
impl Solo {
    pub fn new(body: &str) -> Solo {
        let mut s = Solo { ctx: egui::Context::default(), doc: Doc::open_text("a.rs", body), hl: Highlighter::new(), time: 0.0 };
        s.ctx.memory_mut(|m| m.request_focus(Id::new(ID)));
        s.frame(vec![]);
        s
    }
    pub fn busy(&self) -> bool { self.doc.colors.busy() }
    pub fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput { time: Some(self.time), events, focused: true, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 700.0))), ..Default::default() };
        let (d, look) = (&mut self.doc, Look { theme: theme_find("ice"), hl: &self.hl, font: FontId::monospace(13.0), center: false });
        let o = self.ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { view::show(ui, d, Id::new(ID), &look); }); });
        std::hint::black_box(self.ctx.tessellate(o.shapes, 1.0));
    }
}
