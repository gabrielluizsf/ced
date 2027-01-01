//! A janela desenhada pelo processador. Faz o papel do eframe: eventos, quadros e cópia para a tela.
use super::{damage, raster::Raster};
use eframe::{egui, App};
use egui_winit::{winit, ActionRequested};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

type Res<T> = Result<T, Box<dyn std::error::Error>>;
type Make = Box<dyn FnOnce(&egui::Context) -> Box<dyn App>>;

/// Alguém pediu um quadro para este momento.
struct Wake(Instant);

struct Live {
    app: Box<dyn App>,
    frame: eframe::Frame,
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    state: egui_winit::State,
    info: egui::ViewportInfo,
    raster: Raster,
    last: Vec<egui::ClippedPrimitive>,
    /// a tela como foi mostrada: só o que muda é desenhado por cima
    canvas: Vec<u32>,
    back: egui::Color32,
    scale: f32,
    size: (u32, u32),
    shown: bool,
}

struct Runner { ctx: egui::Context, view: egui::ViewportBuilder, make: Option<Make>, live: Option<Live>, next: Option<Instant>, threads: usize, error: Option<Box<dyn std::error::Error>> }

pub fn run(view: egui::ViewportBuilder, make: Make) -> Res<()> {
    let events = EventLoop::<Wake>::with_user_event().build()?;
    let ctx = egui::Context::default();
    let proxy = std::sync::Mutex::new(events.create_proxy());
    ctx.set_request_repaint_callback(move |r| {
        let Some(at) = Instant::now().checked_add(r.delay) else { return };
        if let Ok(p) = proxy.lock() { let _ = p.send_event(Wake(at)); }
    });
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
    let mut r = Runner { ctx, view, make: Some(make), live: None, next: None, threads, error: None };
    events.run_app(&mut r)?;
    if let Some(mut l) = r.live.take() { l.app.on_exit(None); }
    r.error.map_or(Ok(()), Err)
}

impl Runner {
    fn open(&mut self, el: &ActiveEventLoop) -> Res<()> {
        let window = Rc::new(egui_winit::create_window(&self.ctx, el, &self.view.clone().with_visible(false))?);
        #[cfg(windows)]
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let RawWindowHandle::Win32(h) = window.window_handle()?.as_raw() { crate::bare_window::fit(h.hwnd.get() as _); }
        }
        let surface = softbuffer::Surface::new(&softbuffer::Context::new(window.clone())?, window.clone())?;
        let state = egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), window.theme(), Some(8192));
        let mut info = egui::ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &self.ctx, &window, true);
        let Some(make) = self.make.take() else { return Ok(()) };
        let app = make(&self.ctx);
        self.live = Some(Live { app, frame: eframe::Frame::_new_kittest(), window, surface, state, info, raster: Raster::default(), last: Vec::new(), canvas: Vec::new(), back: egui::Color32::BLACK, scale: 0.0, size: (0, 0), shown: false });
        self.next = Some(Instant::now());
        Ok(())
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: Box<dyn std::error::Error>) { self.error = Some(e); el.exit(); }

    fn draw(&mut self, el: &ActiveEventLoop) {
        self.next = None;
        let Some(l) = &mut self.live else { return };
        match l.draw(&self.ctx, self.threads) {
            Ok(true) => el.exit(),
            Ok(false) => {}
            Err(e) => self.fail(el, e),
        }
    }
}

impl Live {
    /// Um quadro. Devolve se é para fechar.
    fn draw(&mut self, ctx: &egui::Context, threads: usize) -> Res<bool> {
        egui_winit::update_viewport_info(&mut self.info, ctx, &self.window, false);
        let mut input = self.state.take_egui_input(&self.window);
        input.viewports = std::iter::once((egui::ViewportId::ROOT, self.info.clone())).collect();
        let closing = self.info.close_requested();
        self.app.raw_input_hook(ctx, &mut input);
        let back = self.app.clear_color(&ctx.style().visuals);
        let out = ctx.run(input, |ctx| self.app.update(ctx, &mut self.frame));
        self.info.events.clear();
        self.state.handle_platform_output(&self.window, out.platform_output);
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let [r, g, b, _] = back.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        // o quadro de letras só ganha letras novas; as que já estavam na tela não mudam
        let touched: Vec<_> = out.textures_delta.set.iter().filter(|(id, d)| *id != egui::TextureId::default() || d.is_whole()).map(|x| x.0).collect();
        self.raster.update(&out.textures_delta);
        self.paint(prims, &touched, out.pixels_per_point, egui::Color32::from_rgb(r, g, b), threads)?;
        self.raster.free(&out.textures_delta);

        let commands: Vec<_> = out.viewport_output.into_values().flat_map(|v| v.commands).collect();
        let stay = commands.contains(&egui::ViewportCommand::CancelClose);
        if closing && !stay { return Ok(true); }
        let mut asked = egui::ahash::HashSet::<ActionRequested>::default();
        egui_winit::process_viewport_commands(ctx, &mut self.info, commands, &self.window, &mut asked);
        for a in asked { self.answer(a); }
        if self.info.close_requested() { ctx.request_repaint(); }
        Ok(false)
    }

    fn answer(&mut self, a: ActionRequested) {
        let event = match a {
            ActionRequested::Cut => Some(egui::Event::Cut),
            ActionRequested::Copy => Some(egui::Event::Copy),
            ActionRequested::Paste => self.state.clipboard_text().map(|t| t.replace("\r\n", "\n")).filter(|t| !t.is_empty()).map(egui::Event::Paste),
            ActionRequested::Screenshot(user_data) => self.picture().map(|image| egui::Event::Screenshot { viewport_id: egui::ViewportId::ROOT, user_data, image: image.into() }),
        };
        if let Some(e) = event { self.state.egui_input_mut().events.push(e); self.window.request_redraw(); }
    }

    /// O Windows só guarda o que se desenha dentro da tela: o pedaço que estava para fora volta vazio.
    #[cfg(windows)]
    fn show_again(&mut self) -> Res<()> {
        let s = self.window.inner_size();
        if !self.shown || self.size != (s.width, s.height) || s.width == 0 || s.height == 0 { return Ok(()); }
        let mut buf = self.surface.buffer_mut()?;
        if buf.age() != 1 { buf.copy_from_slice(&self.canvas); }
        Ok(buf.present()?)
    }

    /// A tela como está agora, para as fotos que o agente pede.
    fn picture(&self) -> Option<egui::ColorImage> {
        let size = [self.size.0 as usize, self.size.1 as usize];
        (size[0] * size[1] > 0 && self.canvas.len() == size[0] * size[1]).then(|| egui::ColorImage { size, pixels: self.canvas.iter().map(|p| egui::Color32::from_rgb((p >> 16) as u8, (p >> 8) as u8, *p as u8)).collect() })
    }

    fn paint(&mut self, prims: Vec<egui::ClippedPrimitive>, touched: &[egui::TextureId], scale: f32, back: egui::Color32, threads: usize) -> Res<()> {
        let s = self.window.inner_size();
        let (Some(nw), Some(nh)) = (NonZeroU32::new(s.width), NonZeroU32::new(s.height)) else { return Ok(()) };
        let (w, h) = (s.width as usize, s.height as usize);
        let all = self.size != (s.width, s.height) || self.scale != scale || self.back != back;
        let areas = if all { vec![[0, 0, w, h]] } else { damage::changed(&self.last, &prims, touched, w, h, scale) };
        self.last = prims;
        if areas.is_empty() { return Ok(()); }
        if all { self.surface.resize(nw, nh)?; self.canvas.resize(w * h, 0); (self.size, self.scale, self.back) = ((s.width, s.height), scale, back); }
        self.raster.paint(&mut self.canvas, w, h, scale, back, &self.last, threads, &areas);
        let mut buf = self.surface.buffer_mut()?;
        // a cópia anterior ainda está lá? então basta levar os pedaços novos
        if !all && buf.age() == 1 { for [x0, y0, x1, y1] in &areas { for y in *y0..*y1 { let r = y * w + x0..y * w + x1; buf[r.clone()].copy_from_slice(&self.canvas[r]); } } } else { buf.copy_from_slice(&self.canvas); }
        self.window.pre_present_notify();
        let some = |v: usize| NonZeroU32::new(v as u32);
        let rects: Vec<_> = areas.iter().filter_map(|[x0, y0, x1, y1]| Some(softbuffer::Rect { x: *x0 as u32, y: *y0 as u32, width: some(x1 - x0)?, height: some(y1 - y0)? })).collect();
        buf.present_with_damage(&rects)?;
        // só aparece com o primeiro quadro pronto, sem piscar em branco
        if !self.shown { self.shown = true; self.window.set_visible(true); self.window.request_redraw(); self.size = (0, 0); }
        Ok(())
    }
}

impl ApplicationHandler<Wake> for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_none() { if let Err(e) = self.open(el) { self.fail(el, e); } }
        // a janela ainda escondida não recebe pedidos de desenho
        if self.error.is_none() { self.draw(el); }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, _: StartCause) {
        if self.next.is_some_and(|t| t <= Instant::now()) { self.next = None; if let Some(l) = &self.live { l.window.request_redraw(); } }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, Wake(at): Wake) { self.next = Some(self.next.map_or(at, |n| n.min(at))); }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match &event {
            WindowEvent::RedrawRequested => return self.draw(el),
            WindowEvent::CloseRequested => if let Some(l) = &mut self.live { l.info.events.push(egui::ViewportEvent::Close); l.window.request_redraw(); },
            #[cfg(windows)]
            WindowEvent::Moved(_) => if let Some(Err(e)) = self.live.as_mut().map(Live::show_again) { return self.fail(el, e); },
            // outra janela pode ter coberto esta
            WindowEvent::Occluded(false) | WindowEvent::Resized(_) => if let Some(l) = &mut self.live { l.size = (0, 0); },
            _ => {}
        }
        if let Some(l) = &mut self.live { if l.state.on_window_event(&l.window, &event).repaint { l.window.request_redraw(); } }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        match self.next {
            Some(t) if t <= now => { self.next = None; if let Some(l) = &self.live { l.window.request_redraw(); } el.set_control_flow(ControlFlow::Wait); }
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t.min(now + Duration::from_secs(3600)))),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}
