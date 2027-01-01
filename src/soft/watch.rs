//! Confere, ao abrir, se a placa de vídeo desenhou mesmo. Se não desenhou, o Ced abre de novo com o processador.
use super::choose::{self, Past};
use crate::app::App;
use eframe::{egui, glow};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// A placa já mostrou uma tela certa nesta abertura.
static SEEN: AtomicBool = AtomicBool::new(false);
/// Mais do que um computador lento leva para o primeiro quadro.
const PATIENCE: Duration = Duration::from_secs(20);

/// Quadros à espera de o Windows mostrar o que foi desenhado.
#[cfg(windows)]
const LOOKS: u32 = 60;

/// A janela aparece depois disto de qualquer jeito, mesmo sem a conferência terminar.
#[cfg(windows)]
const HIDDEN: Duration = Duration::from_secs(8);
/// Quadros para o sistema receber a imagem já no lugar.
#[cfg(windows)]
const SETTLE: u32 = 3;

/// Marca nossa no pedido de foto, para não confundir com as do agente.
struct Mark;

pub struct Watched {
    pub app: App,
    frames: u32,
    args: Vec<String>,
    /// O que a placa desenhou, até saber se apareceu no lugar certo, e por quantos quadros ainda procurar.
    #[cfg(windows)]
    drawn: Option<(std::sync::Arc<egui::ColorImage>, u32)>,
    /// Quadros que faltam para mostrar a janela.
    #[cfg(windows)]
    hidden: Option<u32>,
}

impl Watched { pub fn new(app: App, args: Vec<String>) -> Self { Watched { app, frames: 0, args, #[cfg(windows)] drawn: None, #[cfg(windows)] hidden: None } } }

fn args_soft(args: &[String]) -> Vec<String> { std::iter::once(choose::FLAG.to_string()).chain(args.iter().cloned()).collect() }

fn give_up() { choose::remember(&Past::Bad(env!("CARGO_PKG_VERSION").into())); }

/// Uma tela do Ced tem barras, letras e fundo de cores diferentes. Quando a placa não aceita as imagens,
/// sobra uma cor só, com um risco ou outro na beirada.
pub fn blank(img: &egui::ColorImage) -> bool {
    // a cor mais comum aparece em quase qualquer pedaço: basta contar as de alguns pontos,
    // desencontrados para não caírem todos na mesma coluna
    let n = img.pixels.len();
    if n == 0 { return true; }
    let most = (0..16).filter_map(|i| img.pixels.get(n * (2 * i + 1) / 32 + 37 * i + 11)).map(|c| img.pixels.iter().filter(|p| *p == c).count()).max().unwrap_or(0);
    most * 100 >= n * 99
}

#[allow(unsafe_code)]
fn renderer(gl: &glow::Context) -> String {
    use glow::HasContext;
    // SAFETY: o eframe deixa o contexto ativo durante o update; a chamada só lê um texto fixo.
    unsafe { gl.get_parameter_string(glow::RENDERER) }
}

impl Watched {
    fn swap(&mut self, ctx: &egui::Context) {
        SEEN.store(true, Ordering::Relaxed); // o vigia não precisa mais agir
        give_up();
        if let Ok(exe) = std::env::current_exe() { crate::update::restart::ask(&exe, args_soft(&self.args)); }
        self.app.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn check(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        self.frames += 1;
        match self.frames {
            1 if frame.gl().is_some_and(|gl| choose::imitation(&renderer(gl))) => { self.frames = u32::MAX; return self.swap(ctx); }
            2 => ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(Mark))),
            _ => {}
        }
        let photo = ctx.input(|i| i.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, user_data, .. } if user_data.data.as_ref().is_some_and(|d| d.is::<Mark>()) => Some(image.clone()),
            _ => None,
        }));
        match photo.map(|p| (blank(&p), p)) {
            Some((true, _)) => { self.frames = u32::MAX; self.swap(ctx); }
            Some((false, _photo)) => {
                self.frames = u32::MAX;
                SEEN.store(true, Ordering::Relaxed);
                choose::remember(&Past::Fine);
                #[cfg(windows)]
                { self.drawn = Some((_photo, LOOKS)); }
            }
            None => ctx.request_repaint(),
        }
    }

    #[cfg(windows)]
    fn handle(frame: &eframe::Frame) -> Option<*mut std::ffi::c_void> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match frame.window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut std::ffi::c_void), _ => None }
    }

    /// O eframe só mostra a janela depois do primeiro quadro: dá tempo de escondê-la antes.
    #[cfg(windows)]
    fn hide(frame: &eframe::Frame) {
        let Some(h) = Self::handle(frame) else { return };
        crate::bare_window::curtain(h, true);
        let h = h as isize;
        std::thread::spawn(move || { std::thread::sleep(HIDDEN); crate::bare_window::curtain(h as _, false); });
    }

    /// Compara o que foi desenhado com o que o Windows mostra. Fora do lugar, os cliques errariam os botões.
    #[cfg(windows)]
    fn in_place(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(h) = Self::handle(frame) else { return };
        match self.hidden.take() {
            Some(0) => crate::bare_window::curtain(h, false),
            Some(n) => { self.hidden = Some(n - 1); ctx.request_repaint(); }
            None => {}
        }
        let Some((drawn, looks)) = self.drawn.take() else { return };
        let seen = crate::bare_window::shown(h).and_then(|s| super::shifted::shifted(&drawn, &s, crate::bare_window::frame_of(h)));
        match seen {
            Some(true) => { crate::bare_window::strip(h); self.hidden = Some(SETTLE); }
            Some(false) => self.hidden = Some(0),
            // o sistema ainda pode estar mostrando o quadro anterior
            None if looks > 0 => self.drawn = Some((drawn, looks - 1)),
            None => self.hidden = Some(0),
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Watched {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if self.frames == 0 { Self::hide(frame); }
        if self.frames != u32::MAX { self.check(ctx, frame); }
        #[cfg(windows)]
        self.in_place(ctx, frame);
        self.app.update(ctx, frame);
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) { self.app.raw_input_hook(ctx, raw); }
    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] { self.app.clear_color(v) }
}

/// Abre com a placa, vigiando: travou, deu erro ou caiu antes da primeira tela, abre com o processador.
pub fn run(args: Vec<String>, open: impl FnOnce() -> eframe::Result) -> eframe::Result {
    choose::remember(&Past::Trying(std::process::id()));
    let again = args_soft(&args);
    let timer = again.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PATIENCE);
        if SEEN.load(Ordering::Relaxed) { return; }
        eprintln!("ced: the graphics card did not answer, drawing without it");
        give_up();
        if let Ok(exe) = std::env::current_exe() { let _ = std::process::Command::new(exe).args(timer).spawn(); }
        std::process::exit(0);
    });
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(open));
    if SEEN.load(Ordering::Relaxed) { return done.unwrap_or_else(|p| std::panic::resume_unwind(p)); }
    match done {
        // o usuário fechou antes de dar tempo de conferir: não é defeito da placa
        Ok(Ok(())) => { choose::remember(&Past::Fine); return Ok(()); }
        Ok(Err(e)) => eprintln!("ced: {e}; drawing without the graphics card"),
        Err(_) => eprintln!("ced: drawing without the graphics card"),
    }
    SEEN.store(true, Ordering::Relaxed);
    give_up();
    if let Ok(exe) = std::env::current_exe() { crate::update::restart::ask(&exe, again); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_black_screen_is_noticed() {
        let mut img = egui::ColorImage::new([400, 300], egui::Color32::BLACK);
        assert!(blank(&img) && blank(&egui::ColorImage::new([0, 0], egui::Color32::BLACK)));
        // a tela preta de uma placa antiga: dois riscos quase pretos na beirada
        let mut old = egui::ColorImage::new([1280, 800], egui::Color32::BLACK);
        for (i, p) in old.pixels.iter_mut().enumerate() { if i < 1280 { *p = egui::Color32::from_rgb(1, 2, 1); } else if i % 1280 == 0 { *p = egui::Color32::from_rgb(0, 1, 1); } }
        assert!(blank(&old));
        // a tela de início: quase tudo é o fundo, mas não tudo
        for p in &mut img.pixels[..6000] { *p = egui::Color32::from_gray(9); }
        assert!(!blank(&img));
    }

    #[test]
    fn opens_again_with_the_same_folder() { assert_eq!(args_soft(&["pasta".into()]), ["--software", "pasta"]); }
}
