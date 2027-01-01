//! Janela sem nenhum estilo de moldura, só no Windows. O winit tira a moldura da conta, mas deixa os estilos dela na
//! janela (`WS_CAPTION`, `WS_THICKFRAME`). Há placas que desenham pelos estilos, e a imagem sai fora do lugar.
//! Sem eles o sistema não redimensiona mais pelas beiradas: isso passa a ser feito aqui.
#![cfg(windows)]
use eframe::egui::{Color32, ColorImage};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

type Hwnd = *mut c_void;
type Proc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Point { x: i32, y: i32 }
#[repr(C)]
#[derive(Default)]
struct Monitor { size: u32, all: Rect, work: Rect, flags: u32 }
#[repr(C)]
struct Styles { old: u32, new: u32 }
#[repr(C)]
#[derive(Default)]
struct MinMax { reserved: Point, max_size: Point, max_pos: Point, min_track: Point, max_track: Point }
#[repr(C)]
#[derive(Default)]
struct BitmapInfo { size: u32, width: i32, height: i32, planes: u16, bits: u16, compression: u32, image: u32, xppm: i32, yppm: i32, used: u32, important: u32, colors: [u32; 1] }

#[link(name = "user32")]
extern "system" {
    fn GetWindowLongPtrW(h: Hwnd, i: i32) -> isize;
    fn SetWindowLongPtrW(h: Hwnd, i: i32, v: isize) -> isize;
    fn CallWindowProcW(p: Proc, h: Hwnd, m: u32, w: usize, l: isize) -> isize;
    fn SetWindowPos(h: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, ht: i32, flags: u32) -> i32;
    fn GetWindowRect(h: Hwnd, r: *mut Rect) -> i32;
    fn AdjustWindowRectEx(r: *mut Rect, style: u32, menu: i32, ex: u32) -> i32;
    fn ClientToScreen(h: Hwnd, p: *mut Point) -> i32;
    fn SetCapture(h: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    fn PrintWindow(h: Hwnd, dc: *mut c_void, flags: u32) -> i32;
    fn GetDC(h: Hwnd) -> *mut c_void;
    fn MonitorFromWindow(h: Hwnd, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(m: *mut c_void, i: *mut Monitor) -> i32;
    fn ReleaseDC(h: Hwnd, dc: *mut c_void) -> i32;
}
#[link(name = "dwmapi")]
extern "system" { fn DwmSetWindowAttribute(h: Hwnd, what: u32, v: *const i32, size: u32) -> i32; }
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(dc: *mut c_void, info: *const BitmapInfo, usage: u32, bits: *mut *mut c_void, section: *mut c_void, offset: u32) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
    fn DeleteObject(o: *mut c_void) -> i32;
    fn DeleteDC(dc: *mut c_void) -> i32;
    fn GdiFlush() -> i32;
}

const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const GWLP_WNDPROC: i32 = -4;
const FRAME: u32 = 0x00C0_0000 | 0x0004_0000; // WS_CAPTION | WS_THICKFRAME
const KEEP: u32 = 0x0001 | 0x0002 | 0x0004 | 0x0010; // SWP_NOSIZE | NOMOVE | NOZORDER | NOACTIVATE
const SWP_FRAMECHANGED: u32 = 0x0020;
const SWP_NOZORDER_NOACTIVATE: u32 = 0x0004 | 0x0010;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_ENTERSIZEMOVE: u32 = 0x0231;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const PW_RENDERFULLCONTENT: u32 = 2;

/// Quem tratava as mensagens da janela antes (o winit).
static BEFORE: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy)]
struct Pull { side: usize, from: Point, rect: Rect, min: Point }
thread_local! {
    static PULL: RefCell<Option<Pull>> = const { RefCell::new(None) };
    /// Onde o botão foi apertado, na tela.
    static PRESS: Cell<Point> = const { Cell::new(Point { x: 0, y: 0 }) };
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// O novo retângulo da janela puxada por um lado ou canto (`HTLEFT`..`HTBOTTOMRIGHT`): o lado oposto não sai do lugar.
fn pulled(r: Rect, side: usize, dx: i32, dy: i32, min: (i32, i32)) -> Rect {
    let mut out = r;
    if matches!(side, 10 | 13 | 16) { out.l = (r.l + dx).min(r.r - min.0); }
    if matches!(side, 11 | 14 | 17) { out.r = (r.r + dx).max(r.l + min.0); }
    if matches!(side, 12..=14) { out.t = (r.t + dy).min(r.b - min.1); }
    if matches!(side, 15..=17) { out.b = (r.b + dy).max(r.t + min.1); }
    out
}

fn on_screen(h: Hwnd, l: isize) -> Point {
    let mut p = Point { x: (l & 0xFFFF) as i16 as i32, y: ((l >> 16) & 0xFFFF) as i16 as i32 };
    // SAFETY: `p` vale durante a chamada.
    unsafe { ClientToScreen(h, &mut p) };
    p
}

/// O monitor desta janela.
fn monitor(h: Hwnd) -> Option<Monitor> {
    let mut i = Monitor { size: std::mem::size_of::<Monitor>() as u32, ..Default::default() };
    // SAFETY: `i` declara o próprio tamanho e vale durante a chamada.
    (unsafe { GetMonitorInfoW(MonitorFromWindow(h, 2), &mut i) } != 0).then_some(i)
}

/// Sem moldura, o sistema maximizaria por cima da barra de tarefas.
fn leave_taskbar(h: Hwnd, out: &mut MinMax) {
    let Some(i) = monitor(h) else { return };
    out.max_pos = Point { x: i.work.l - i.all.l, y: i.work.t - i.all.t };
    out.max_size = Point { x: i.work.r - i.work.l, y: i.work.b - i.work.t };
}

/// O retângulo dentro da área livre da tela: diminui se não couber e só anda o necessário.
fn fitted(r: Rect, work: Rect) -> Rect {
    let along = |a: i32, b: i32, lo: i32, hi: i32| { let n = (b - a).min(hi - lo); let a = a.min(hi - n).max(lo); (a, a + n) };
    let ((l, r_), (t, b)) = (along(r.l, r.r, work.l, work.r), along(r.t, r.b, work.t, work.b));
    Rect { l, t, r: r_, b }
}

/// Numa tela pequena a janela abriria com os botões do lado de fora. Chame antes de mostrá-la.
pub fn fit(h: Hwnd) {
    let (Some(i), mut r) = (monitor(h), Rect::default()) else { return };
    // SAFETY: `h` é a janela viva do Ced; `r` vale durante a chamada.
    unsafe {
        if GetWindowRect(h, &mut r) == 0 { return; }
        let f = fitted(r, i.work);
        if f != r { SetWindowPos(h, std::ptr::null_mut(), f.l, f.t, f.r - f.l, f.b - f.t, SWP_NOZORDER_NOACTIVATE); }
    }
}

fn before(h: Hwnd, m: u32, w: usize, l: isize) -> isize {
    // SAFETY: o valor veio do GWLP_WNDPROC desta janela, trocado uma vez só em `strip`.
    unsafe { CallWindowProcW(std::mem::transmute::<isize, Proc>(BEFORE.load(Ordering::Relaxed)), h, m, w, l) }
}

unsafe extern "system" fn messages(h: Hwnd, m: u32, w: usize, l: isize) -> isize {
    match m {
        // o winit devolve os estilos da moldura sempre que a janela muda de estado
        WM_STYLECHANGING if w as i32 == GWL_STYLE && l != 0 => (*(l as *mut Styles)).new &= !FRAME,
        WM_GETMINMAXINFO if l != 0 => {
            let out = before(h, m, w, l);
            leave_taskbar(h, &mut *(l as *mut MinMax));
            return out;
        }
        WM_LBUTTONDOWN => { PRESS.set(on_screen(h, l)); HELD.set(true); }
        // clique rápido: o botão já foi solto quando o Ced pediu para redimensionar, e a janela grudaria no mouse
        WM_NCLBUTTONDOWN if (10..=17).contains(&w) && !HELD.get() => return before(h, WM_EXITSIZEMOVE, 0, l),
        WM_NCLBUTTONDOWN if (10..=17).contains(&w) => {
            let (mut rect, mut info) = (Rect::default(), MinMax::default());
            GetWindowRect(h, &mut rect);
            before(h, WM_GETMINMAXINFO, 0, &mut info as *mut MinMax as isize);
            PULL.set(Some(Pull { side: w, from: PRESS.get(), rect, min: info.min_track }));
            before(h, WM_ENTERSIZEMOVE, 0, 0);
            SetCapture(h);
            return 0;
        }
        WM_MOUSEMOVE => if let Some(p) = PULL.with_borrow(|p| *p) {
            let at = on_screen(h, l);
            let r = pulled(p.rect, p.side, at.x - p.from.x, at.y - p.from.y, (p.min.x.max(1), p.min.y.max(1)));
            SetWindowPos(h, std::ptr::null_mut(), r.l, r.t, r.r - r.l, r.b - r.t, SWP_NOZORDER_NOACTIVATE);
            return 0;
        },
        // o winit, ao saber que acabou, avisa o egui que o botão foi solto
        WM_LBUTTONUP | WM_CAPTURECHANGED if { if m == WM_LBUTTONUP { HELD.set(false); } PULL.take().is_some() } => {
            if m == WM_LBUTTONUP { ReleaseCapture(); }
            return before(h, WM_EXITSIZEMOVE, 0, l);
        }
        _ => {}
    }
    before(h, m, w, l)
}


/// Tira os estilos da moldura e não deixa que voltem. Chame na linha de execução da janela.
pub fn strip(h: Hwnd) {
    if BEFORE.load(Ordering::Relaxed) != 0 { return; }
    // SAFETY: `h` é a janela viva do Ced; `messages` tem a assinatura que o sistema espera e repassa o resto ao dono anterior,
    // que é guardado antes de a troca valer.
    unsafe {
        BEFORE.store(GetWindowLongPtrW(h, GWLP_WNDPROC), Ordering::Relaxed);
        SetWindowLongPtrW(h, GWLP_WNDPROC, messages as *const () as isize);
        SetWindowLongPtrW(h, GWL_STYLE, GetWindowLongPtrW(h, GWL_STYLE) & !(FRAME as isize));
        SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, KEEP | SWP_FRAMECHANGED);
    }
}

/// Esconde a janela sem parar o desenho dela, ou a mostra. Serve para ninguém ver os primeiros quadros, ainda fora do lugar.
pub fn curtain(h: Hwnd, closed: bool) {
    let v = i32::from(closed);
    // SAFETY: 13 é DWMWA_CLOAK, que lê um BOOL; `v` vale durante a chamada.
    unsafe { DwmSetWindowAttribute(h, 13, &v, 4) };
}

/// O tamanho da moldura que os estilos desta janela pediriam, à esquerda e em cima.
pub fn frame_of(h: Hwnd) -> [usize; 2] {
    let mut r = Rect::default();
    // SAFETY: `r` vale durante a chamada.
    unsafe { AdjustWindowRectEx(&mut r, GetWindowLongPtrW(h, GWL_STYLE) as u32, 0, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) };
    [r.l.min(0).unsigned_abs() as usize, r.t.min(0).unsigned_abs() as usize]
}

/// A janela como o sistema a mostra, mesmo atrás de outras.
pub fn shown(h: Hwnd) -> Option<ColorImage> {
    let mut r = Rect::default();
    // SAFETY: cada objeto criado é solto aqui mesmo; `bits` tem `w * h` pontos de 32 bits enquanto o bitmap existe.
    unsafe {
        if GetWindowRect(h, &mut r) == 0 { return None; }
        let (w, ht) = (r.r - r.l, r.b - r.t);
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&ht) { return None; }
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        // altura negativa: a primeira linha é a de cima
        let info = BitmapInfo { size: 40, width: w, height: -ht, planes: 1, bits: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
        let mut out = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            if PrintWindow(h, dc, PW_RENDERFULLCONTENT) != 0 {
                GdiFlush();
                let px = std::slice::from_raw_parts(bits as *const u32, w as usize * ht as usize);
                out = Some(ColorImage { size: [w as usize, ht as usize], pixels: px.iter().map(|p| Color32::from_rgb((p >> 16) as u8, (p >> 8) as u8, *p as u8)).collect() });
            }
            SelectObject(dc, old);
        }
        if !bmp.is_null() { DeleteObject(bmp); }
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_bigger_than_the_screen_opens_inside_it() {
        let work = Rect { l: 0, t: 0, r: 1024, b: 728 };
        let go = |l, t, r, b| { let o = fitted(Rect { l, t, r, b }, work); (o.l, o.t, o.r, o.b) };
        assert_eq!(go(26, 26, 1306, 826), (0, 0, 1024, 728));
        assert_eq!(go(500, 100, 1300, 500), (224, 100, 1024, 500), "só anda");
        assert_eq!(go(-50, 10, 750, 600), (0, 10, 800, 600));
        assert_eq!(go(10, 20, 810, 620), (10, 20, 810, 620), "a que cabe não muda");
    }

    #[test]
    fn the_opposite_side_stays_and_the_minimum_is_kept() {
        let r = Rect { l: 100, t: 100, r: 900, b: 700 };
        let go = |side, dx, dy| { let o = pulled(r, side, dx, dy, (640, 400)); (o.l, o.t, o.r, o.b) };
        assert_eq!(go(10, -50, 99), (50, 100, 900, 700), "esquerda");
        assert_eq!(go(11, 50, 99), (100, 100, 950, 700), "direita");
        assert_eq!(go(12, 99, -30), (100, 70, 900, 700), "cima");
        assert_eq!(go(15, 99, 30), (100, 100, 900, 730), "baixo");
        assert_eq!(go(13, -10, -20), (90, 80, 900, 700));
        assert_eq!(go(14, 10, -20), (100, 80, 910, 700));
        assert_eq!(go(16, -10, 20), (90, 100, 900, 720));
        assert_eq!(go(17, 10, 20), (100, 100, 910, 720));
        assert_eq!(go(13, 5000, 5000), (260, 300, 900, 700), "não passa do menor tamanho nem anda");
        assert_eq!(go(17, -5000, -5000), (100, 100, 740, 500));
    }
}
