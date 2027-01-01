//! O `ced.exe` de verdade, numa janela de verdade: o que aparece está no lugar e os botões desenhados funcionam.
#![cfg(windows)]
use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

type Hwnd = *mut c_void;
#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq)]
struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)]
#[derive(Default)]
struct Info { size: u32, width: i32, height: i32, planes: u16, bits: u16, rest: [u32; 7] }

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(f: unsafe extern "system" fn(Hwnd, isize) -> i32, l: isize) -> i32;
    fn GetWindowThreadProcessId(h: Hwnd, pid: *mut u32) -> u32;
    fn IsWindowVisible(h: Hwnd) -> i32;
    fn IsZoomed(h: Hwnd) -> i32;
    fn IsIconic(h: Hwnd) -> i32;
    fn ShowWindow(h: Hwnd, how: i32) -> i32;
    fn GetWindowRect(h: Hwnd, r: *mut Rect) -> i32;
    fn GetWindowLongPtrW(h: Hwnd, i: i32) -> isize;
    fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
    fn SendNotifyMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
    fn PrintWindow(h: Hwnd, dc: *mut c_void, flags: u32) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn SetWindowPos(h: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, ht: i32, f: u32) -> i32;
    fn mouse_event(f: u32, x: i32, y: i32, d: u32, e: usize);
    fn SystemParametersInfoW(a: u32, n: u32, p: *mut c_void, f: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" { fn SetThreadExecutionState(f: u32) -> u32; }
#[link(name = "ntdll")]
extern "system" {
    fn NtSuspendProcess(p: *mut c_void) -> i32;
    fn NtResumeProcess(p: *mut c_void) -> i32;
}
#[link(name = "dwmapi")]
extern "system" { fn DwmGetWindowAttribute(h: Hwnd, what: u32, v: *mut u32, size: u32) -> i32; }
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(dc: *mut c_void, i: *const Info, u: u32, bits: *mut *mut c_void, s: *mut c_void, o: u32) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
    fn DeleteObject(o: *mut c_void) -> i32;
    fn DeleteDC(dc: *mut c_void) -> i32;
}

struct Ced { child: Child, h: Hwnd, home: PathBuf }

unsafe extern "system" fn of_process(h: Hwnd, l: isize) -> i32 {
    let want = &mut *(l as *mut (u32, Hwnd));
    let (mut pid, mut r) = (0, Rect::default());
    GetWindowThreadProcessId(h, &mut pid);
    GetWindowRect(h, &mut r);
    if pid != want.0 || IsWindowVisible(h) == 0 || r.r - r.l < 600 { return 1; }
    want.1 = h;
    0
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !ok() {
        assert!(Instant::now() < end, "não aconteceu: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Os computadores do GitHub não têm placa de vídeo: lá o Ced desenha com o processador.
fn no_card() -> bool { std::env::var_os("CI").is_some() }

impl Ced {
    fn open() -> Ced {
        unsafe { SetProcessDPIAware() };
        // com o monitor dormindo o Windows não atualiza as janelas: um movimento de zero pontos o acorda
        unsafe { SetThreadExecutionState(0x8000_0003); mouse_event(1, 0, 0, 0, 0) };
        std::thread::sleep(Duration::from_secs(4));
        // pastas só do teste: nada do usuário é lido nem gravado
        let home = std::env::temp_dir().join(format!("ced-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("proj")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_ced")).args(no_card().then_some("--software")).arg(home.join("proj"))
            .env("APPDATA", home.join("roaming")).env("LOCALAPPDATA", home.join("local")).env("USERPROFILE", &home).spawn().unwrap();
        let mut ced = Ced { child, h: std::ptr::null_mut(), home };
        until("a janela abrir", || {
            let mut want = (ced.child.id(), std::ptr::null_mut());
            unsafe { EnumWindows(of_process, &mut want as *mut _ as isize) };
            ced.h = want.1;
            !ced.h.is_null()
        });
        ced
    }

    fn rect(&self) -> Rect { let mut r = Rect::default(); unsafe { GetWindowRect(self.h, &mut r) }; r }
    fn size(&self) -> (i32, i32) { let r = self.rect(); (r.r - r.l, r.b - r.t) }

    /// A janela como o Windows a mostra.
    fn picture(&self) -> Vec<u32> {
        let (w, h) = self.size();
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let info = Info { size: 40, width: w, height: -h, planes: 1, bits: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            assert!(!bmp.is_null());
            let old = SelectObject(dc, bmp);
            PrintWindow(self.h, dc, 2);
            let v = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize).iter().map(|p| p & 0xFF_FFFF).collect();
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            v
        }
    }

    /// O Ced desenha uma linha em volta da janela: se ela aparece nos quatro lados, a imagem está inteira e no lugar.
    fn framed(&self) -> bool {
        let ((w, h), p) = (self.size(), self.picture());
        if p.len() != (w * h) as usize { return false; }
        let at = |x: i32, y: i32| p[(y * w + x) as usize];
        let line = at(w / 2, 0);
        let same = |n: i32, f: &dyn Fn(i32) -> u32| (0..n).filter(|i| f(*i) == line).count() as i32 * 100 >= n * 95;
        line != 0 && same(w, &|x| at(x, 0)) && same(w, &|x| at(x, h - 1)) && same(h, &|y| at(0, y)) && same(h, &|y| at(w - 1, y)) && at(w / 2, h / 2) != line
    }

    /// O mouse de verdade não está ali, e o Windows avisa que ele saiu logo depois de cada movimento. Mensagens enviadas
    /// passam na frente desse aviso; com o Ced parado enquanto são enviadas, ele as recebe todas juntas.
    fn mouse(&self, all: &[(u32, usize)], x: i32, y: i32) {
        let ced = self.child.as_raw_handle();
        unsafe {
            NtSuspendProcess(ced);
            for (m, held) in all { SendNotifyMessageW(self.h, *m, *held, ((y << 16) | (x & 0xFFFF)) as isize); }
            NtResumeProcess(ced);
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    /// O aviso de que o mouse saiu pode anular o clique: aí se clica de novo, noutro ponto do botão, porque um movimento
    /// para o mesmo lugar é ignorado.
    fn click(&self, what: &str, from_right: i32, mut done: impl FnMut() -> bool) {
        for i in 0..6 {
            self.mouse(&CLICK, self.size().0 - from_right + i, BAR);
            let end = Instant::now() + Duration::from_secs(8);
            while Instant::now() < end { if done() { return; } std::thread::sleep(Duration::from_millis(20)); }
        }
        panic!("o botão não funcionou: {what}");
    }
}

impl Drop for Ced { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let _ = std::fs::remove_dir_all(&self.home); } }

const PRESS: [(u32, usize); 2] = [(0x200, 0), (0x201, 1)];
/// Aperto e soltura juntos, mais rápidos do que o Ced reage.
const CLICK: [(u32, usize); 3] = [PRESS[0], PRESS[1], (0x202, 0)];
const CLOSE: i32 = 27;
const MAXIMIZE: i32 = 61;
const MINIMIZE: i32 = 95;
const BAR: i32 = 20;

#[test]
fn what_is_drawn_is_in_place_and_the_window_buttons_work() {
    let mut ced = Ced::open();
    // nada de fundo preto ao abrir: quando a janela aparece, a imagem já está pronta
    until("a janela aparecer", || { let mut hidden = 0; unsafe { DwmGetWindowAttribute(ced.h, 14, &mut hidden, 4) }; hidden == 0 });
    if no_card() { until("o primeiro desenho", || ced.framed()); }
    assert!(ced.framed(), "apareceu antes de a imagem estar no lugar");
    let first = ced.rect();
    let mut work = Rect::default();
    unsafe { SystemParametersInfoW(0x30, 0, &mut work as *mut Rect as *mut c_void, 0) };
    if no_card() { assert!(first.l >= work.l && first.t >= work.t && first.r <= work.r && first.b <= work.b, "abriu para fora da tela: {first:?} em {work:?}"); }
    for _ in 0..3 {
        ced.click("maximizar", MAXIMIZE, || unsafe { IsZoomed(ced.h) } != 0);
        // maximizada não há linha em volta; a barra de tarefas continua livre
        until("ocupar a área de trabalho", || { let r = ced.rect(); r.b - 9 <= work.b && r.r + 1 >= work.r });
        std::thread::sleep(Duration::from_millis(500));
        ced.click("restaurar", MAXIMIZE, || unsafe { IsZoomed(ced.h) } == 0);
        until("a imagem no lugar depois de restaurar", || ced.framed());
        assert_eq!(ced.rect(), first);
    }
    // redesenhado com um pedaço para fora da tela e trazido de volta: nada fica sem desenho
    if no_card() {
        let go = |x, y| unsafe { SetWindowPos(ced.h, std::ptr::null_mut(), x, y, 0, 0, 0x15) };
        for (x, y) in [(work.r - 300, first.t), (first.l, work.b - 200), (work.l - 200, first.t)] {
            go(x, y);
            for how in [3, 9] { unsafe { ShowWindow(ced.h, how) }; std::thread::sleep(Duration::from_millis(700)); }
            go(first.l, first.t);
            until("a imagem inteira depois de voltar para a tela", || ced.framed());
        }
    }
    ced.click("minimizar", MINIMIZE, || unsafe { IsIconic(ced.h) } != 0);
    unsafe { ShowWindow(ced.h, 9) };
    until("voltar", || unsafe { IsIconic(ced.h) } == 0 && ced.framed());

    // onde o Ced redimensiona por conta própria (sem a moldura do sistema) dá para puxar o canto sem o mouse de verdade
    if unsafe { GetWindowLongPtrW(ced.h, -16) } & 0x4_0000 == 0 {
        let (w, h) = ced.size();
        // o Ced só aceita isto com o foco, que o Windows nem sempre dá a uma janela aberta por um teste
        unsafe { PostMessageW(ced.h, 0x86, 1, 0); PostMessageW(ced.h, 0x07, 0, 0) };
        std::thread::sleep(Duration::from_millis(300));
        // um clique rápido na beirada não deixa a janela grudada no mouse
        for i in 0..5 { ced.mouse(&CLICK, w - 2 - i % 2, h - 2); std::thread::sleep(Duration::from_millis(300)); }
        for i in 1..=20 { ced.mouse(&[(0x200, 0)], w - 2 - i, h - 2 - i); std::thread::sleep(Duration::from_millis(100)); }
        assert_eq!(ced.size(), (w, h), "ficou grudada no mouse");
        // o Ced pode demorar a reagir ao aperto: o mouse segue puxando até a janela acompanhar
        let pulled = (0..6).any(|_| {
            ced.mouse(&PRESS, w - 2, h - 2);
            (0..50).any(|_| { ced.mouse(&[(0x200, 1)], w - 2 + 60, h - 2 - 50); ced.size() == (w + 60, h - 50) })
        });
        assert!(pulled, "não redimensionou pelo canto");
        ced.mouse(&CLICK[2..], w - 2 + 60, h - 2 - 50);
        until("a imagem acompanhar o tamanho", || ced.framed());
    }
    let end = Instant::now() + Duration::from_secs(40);
    let mut tries = 0;
    while ced.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "o botão não funcionou: fechar");
        tries += 1;
        ced.mouse(&CLICK, ced.size().0 - CLOSE + tries % 5, BAR);
        std::thread::sleep(Duration::from_secs(2));
    }
}
