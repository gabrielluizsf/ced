//! Terminal embutido: PTY + emulador (alacritty_terminal, Rust puro) desenhado direto no egui.
use crate::term_cells::{cell_size, fits_cell};
use crate::theme::{col, mix, Theme};
use alacritty_terminal::event::{Event as TEvent, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{self, Config, Term, TermMode};
use alacritty_terminal::tty::{self, Options};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Cores do terminal derivadas do tema do Ced.
#[derive(Clone)]
pub struct Palette { pub fg: Color32, pub bg: Color32, pub cursor: Color32, pub ansi: [Color32; 16] }

impl Palette {
    pub fn from_theme(t: &Theme) -> Palette {
        let black = if t.is_light() { col(t.fg) } else { col(&mix(t.bg, t.fg, 0.18)) };
        let mag = col(&mix(t.err, t.accent2, 0.5));
        let c = |h: &str| col(h);
        Palette {
            fg: c(t.fg), bg: c(t.bg), cursor: c(t.accent),
            ansi: [black, c(t.err), c(t.accent), c(t.warn), c(t.accent2), mag, c(t.accent2), c(t.fg),
                   c(t.dim), c(t.err), c(t.accent), c(t.warn), c(t.accent2), mag, c(t.accent2), c(t.fg)],
        }
    }

    pub fn indexed(&self, i: u8) -> Color32 {
        match i {
            0..=15 => self.ansi[i as usize],
            16..=231 => {
                let n = i - 16;
                let lv = |x: u8| if x == 0 { 0 } else { 55 + 40 * x };
                Color32::from_rgb(lv(n / 36), lv((n / 6) % 6), lv(n % 6))
            }
            _ => { let g = 8 + 10 * (i - 232); Color32::from_rgb(g, g, g) }
        }
    }

    pub fn resolve(&self, c: Color, term_colors: &term::color::Colors, bold: bool) -> Color32 {
        match c {
            Color::Spec(Rgb { r, g, b }) => Color32::from_rgb(r, g, b),
            Color::Indexed(i) => {
                if let Some(Rgb { r, g, b }) = term_colors[i as usize] { return Color32::from_rgb(r, g, b); }
                let i = if bold && i < 8 { i + 8 } else { i };
                self.indexed(i)
            }
            Color::Named(n) => {
                let idx = n as usize;
                if let Some(Rgb { r, g, b }) = term_colors[idx] { return Color32::from_rgb(r, g, b); }
                match idx {
                    0..=7 => self.ansi[if bold { idx + 8 } else { idx }],
                    8..=15 => self.ansi[idx],
                    256 | 267 => self.fg,
                    257 => self.bg,
                    258 => self.cursor,
                    259..=266 => dim(self.ansi[idx - 259], self.bg),
                    268 => dim(self.fg, self.bg),
                    _ => self.fg,
                }
            }
        }
    }
}

fn dim(c: Color32, bg: Color32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 * 0.66 + b as f32 * 0.34) as u8;
    Color32::from_rgb(m(c.r(), bg.r()), m(c.g(), bg.g()), m(c.b(), bg.b()))
}

#[derive(Clone)]
struct Proxy { tx: Sender<TEvent>, wake: Wake }
impl EventListener for Proxy {
    fn send_event(&self, e: TEvent) { let _ = self.tx.send(e); (self.wake)(); }
}

struct Size { cols: usize, rows: usize }
impl Dimensions for Size {
    fn total_lines(&self) -> usize { self.rows }
    fn screen_lines(&self) -> usize { self.rows }
    fn columns(&self) -> usize { self.cols }
}

fn wsize(cols: usize, rows: usize, cw: f32, ch: f32) -> WindowSize {
    WindowSize { num_lines: rows as u16, num_cols: cols as u16, cell_width: cw as u16, cell_height: ch as u16 }
}

/// Por onde o que é digitado vai para o programa.
enum Keyboard { Shell(EventLoopSender), #[cfg(test)] Paper(Sender<Vec<u8>>) }

impl Keyboard {
    fn send(&self, m: Msg) {
        match self {
            Keyboard::Shell(tx) => { let _ = tx.send(m); }
            #[cfg(test)]
            Keyboard::Paper(tx) => if let Msg::Input(b) = m { let _ = tx.send(b.into_owned()); },
        }
    }
}

struct Live {
    term: Arc<FairMutex<Term<Proxy>>>,
    tx: Keyboard,
    rx: Receiver<TEvent>,
    pid: u32,
    cols: usize,
    rows: usize,
    cw: f32,
    ch: f32,
}

/// `text` seguido de Enter, como o shell espera. No Windows o Enter é `\r`: com `\n` o cmd.exe só escreve o
/// comando na tela e não o executa.
pub fn typed(windows: bool, text: &str) -> Vec<u8> {
    let line = format!("{text}\n");
    if windows { line.replace("\r\n", "\n").replace('\n', "\r") } else { line }.into_bytes()
}

#[cfg(test)]
impl Pane {
    /// Um terminal sem programa: a tela recebe os bytes direto, e o que for digitado volta por aqui.
    pub fn paper(bytes: &[u8]) -> (Pane, Receiver<Vec<u8>>) {
        let ((tx, rx), (typed, got)) = (channel(), channel());
        let (cols, rows) = (100, 24);
        let term = Term::new(Config::default(), &Size { cols, rows }, Proxy { tx, wake: Arc::new(|| {}) });
        let mut p = Pane::new(90);
        p.live = Some(Live { term: Arc::new(FairMutex::new(term)), tx: Keyboard::Paper(typed), rx, pid: 0, cols, rows, cw: 8.0, ch: 16.0 });
        p.print(bytes);
        (p, got)
    }

    pub fn print(&self, bytes: &[u8]) {
        let mut read = alacritty_terminal::vte::ansi::Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
        if let Some(l) = &self.live { let mut t = l.term.lock(); for b in bytes { read.advance(&mut *t, *b); } }
    }
}

struct Ending { until: Instant, again: Instant }

/// Comando do F5/Run esperando o prompt (o tty descarta entrada pendente quando o shell recém-aberto ainda não lê).
/// `blank`: ainda espera o shell escrever algo. O Windows avisa que a tela mudou antes disso, e o que se digita ali se perde.
/// `ending`: espera o programa interrompido terminar, porque o que se digita antes disso pode se perder.
struct Pending { cmd: String, quiet_at: Option<Instant>, max_at: Instant, blank: bool, ending: Option<Ending> }

pub struct Pane {
    pub id: i32,
    live: Option<Live>,
    pub title: String,
    /// Nome fixo (ex.: "Rust" numa suíte de testes); vazio = usa o título do shell.
    pub label: String,
    pub exited: bool,
    pending: Option<Pending>,
    pub want_focus: bool,
    clipboard: Option<String>,
    dragging: bool,
    /// O que está rodando veio de um botão do Ced e ninguém digitou nada depois: o botão pode recomeçar aqui.
    pub ours: bool,
}

impl Pane {
    pub fn new(id: i32) -> Pane {
        Pane { id, live: None, title: String::new(), label: String::new(), exited: false, pending: None, want_focus: false, clipboard: None, dragging: false, ours: false }
    }

    pub fn started(&self) -> bool { self.live.is_some() && !self.exited }
    pub fn pid(&self) -> Option<u32> { self.live.as_ref().filter(|_| !self.exited).map(|l| l.pid) }

    /// Inicia o shell no diretório `cwd`. Sem efeito se já estiver rodando.
    pub fn start(&mut self, cwd: &str, wake: Wake) -> Result<(), String> {
        if self.started() { return Ok(()); }
        let (tx, rx) = channel();
        let proxy = Proxy { tx, wake };
        let (cols, rows) = (100usize, 24usize);
        let term = Term::new(Config { scrolling_history: 10_000, ..Config::default() }, &Size { cols, rows }, proxy.clone());
        let term = Arc::new(FairMutex::new(term));
        let mut env = HashMap::new();
        env.insert("TERM".to_string(), "xterm-256color".to_string());
        env.insert("COLORTERM".to_string(), "truecolor".to_string());
        #[cfg(windows)]
        if let Some(p) = std::env::var_os("PATH").and_then(|p| crate::toolpath::terminal_path(&p, &crate::platform::home_dir())) { env.insert("PATH".to_string(), p); }
        let shell = crate::platform::terminal_shell().map(|(p, a)| tty::Shell::new(p, a));
        let opts = Options { shell, working_directory: Some(cwd.into()), hold: false, env };
        #[cfg(windows)]
        crate::winproc::hear_ctrl_c();
        let pty = tty::new(&opts, wsize(cols, rows, 8.0, 16.0), 0).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        let pid = pty.child().id();
        #[cfg(windows)]
        let pid = pty.child_watcher().pid().map(|p| p.get()).unwrap_or(0);
        let el = EventLoop::new(term.clone(), proxy, pty, false, false).map_err(|e| e.to_string())?;
        let tx = Keyboard::Shell(el.channel());
        let _ = el.spawn();
        self.live = Some(Live { term, tx, rx, pid, cols, rows, cw: 8.0, ch: 16.0 });
        self.exited = false;
        Ok(())
    }

    pub fn write(&self, bytes: impl Into<std::borrow::Cow<'static, [u8]>>) {
        if let Some(l) = &self.live { l.tx.send(Msg::Input(bytes.into())); }
    }

    /// Envia `cmd` + Enter quando o terminal parar de produzir saída (ou após um limite máximo).
    /// Inicia o shell se preciso. A ordem importa: Ctrl+C só vai para um shell que já estava rodando —
    /// num shell recém-aberto ele ainda não instalou o tratador de SIGINT e morreria com o sinal.
    pub fn exec(&mut self, cmd: &str, cwd: &str, wake: Wake) -> Result<(), String> {
        self.ours = false;
        // o comando anterior ainda nem foi digitado: basta trocar
        if let Some(p) = self.pending.as_mut().filter(|p| p.ending.is_none()) { p.cmd = cmd.to_string(); return Ok(()); }
        let fresh = !self.started();
        let ending = (!fresh).then(|| Ending { until: Instant::now() + Duration::from_secs(10), again: Instant::now() + Duration::from_secs(1) });
        if fresh { self.start(cwd, wake)?; } else { self.write(&b"\x03"[..]); } // interrompe o que estiver rodando
        let blank = fresh && cfg!(windows);
        let wait = if blank { 10_000 } else if fresh { 3000 } else { 800 };
        self.pending = Some(Pending { cmd: cmd.to_string(), quiet_at: None, max_at: Instant::now() + Duration::from_millis(wait), blank, ending });
        Ok(())
    }

    pub fn has_pending(&self) -> bool { self.pending.is_some() }

    /// Processa eventos do emulador e o comando pendente. Devolve texto para a área de transferência, se houver.
    pub fn poll(&mut self, palette: &Palette) -> Option<String> {
        let mut woke = false;
        if let Some(l) = &self.live {
            while let Ok(ev) = l.rx.try_recv() {
                match ev {
                    TEvent::Title(t) => self.title = t,
                    TEvent::ResetTitle => self.title.clear(),
                    TEvent::PtyWrite(s) => { l.tx.send(Msg::Input(s.into_bytes().into())); }
                    TEvent::Wakeup => woke = true,
                    TEvent::Exit | TEvent::ChildExit(_) => self.exited = true,
                    TEvent::ClipboardStore(_, s) => self.clipboard = Some(s),
                    TEvent::ColorRequest(i, f) => {
                        let c = match i { 256 => palette.fg, 257 => palette.bg, 258 => palette.cursor, i if i < 16 => palette.ansi[i], i => palette.indexed(i.min(255) as u8) };
                        l.tx.send(Msg::Input(f(Rgb { r: c.r(), g: c.g(), b: c.b() }).into_bytes().into()));
                    }
                    TEvent::TextAreaSizeRequest(f) => { l.tx.send(Msg::Input(f(wsize(l.cols, l.rows, l.cw, l.ch)).into_bytes().into())); }
                    _ => {}
                }
            }
        }
        let wrote = woke && self.pending.as_ref().is_some_and(|p| p.blank) && !self.text(1).is_empty();
        let due = self.pending.as_ref().is_some_and(|p| p.ending.is_some() && p.quiet_at.unwrap_or(p.max_at).min(p.max_at) <= Instant::now());
        let running = due && !self.jobs().is_empty();
        let mut interrupt = false;
        if let Some(p) = &mut self.pending {
            if due {
                let now = Instant::now();
                if let Some(e) = p.ending.as_mut().filter(|e| running && now < e.until) {
                    // o programa podia ainda estar abrindo quando foi interrompido, e não ter recebido
                    interrupt = now >= e.again;
                    if interrupt { e.again = now + Duration::from_secs(1); }
                    p.quiet_at = Some(now + Duration::from_millis(50));
                }
                // terminou agora: mais um instante para o shell voltar
                else { p.ending = None; p.quiet_at = Some(Instant::now() + Duration::from_millis(200)); }
                p.max_at = Instant::now() + Duration::from_secs(1);
            }
            p.blank &= !wrote;
            if woke && !p.blank { p.quiet_at = Some(Instant::now() + Duration::from_millis(200)); }
            let now = Instant::now();
            if p.quiet_at.is_some_and(|q| now >= q) || now >= p.max_at {
                let line = typed(cfg!(windows), &p.cmd);
                self.pending = None;
                self.write(line);
            }
        }
        if interrupt { self.write(&b"\x03"[..]); }
        self.clipboard.take()
    }

    /// Diretório atual do shell (via /proc no Linux; sem suporte no Windows/macOS).
    pub fn cwd(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            let pid = self.pid()?;
            return std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|p| p.to_string_lossy().into_owned());
        }
        #[allow(unreachable_code)]
        None
    }

    /// As últimas `lines` linhas com texto, incluindo o que já rolou para cima.
    pub fn text(&self, lines: usize) -> String {
        use alacritty_terminal::index::{Column, Line, Point};
        let Some(l) = &self.live else { return String::new() };
        let t = l.term.lock();
        let (top, bottom, last) = (t.topmost_line(), t.bottommost_line(), t.last_column());
        // o fim da tela costuma estar vazio: conta a partir da última linha escrita
        let mut end = bottom;
        while end > top && t.bounds_to_string(Point::new(end, Column(0)), Point::new(end, last)).trim().is_empty() { end -= 1; }
        let start = Line((end.0 - (lines.min(100_000) as i32 - 1)).max(top.0));
        t.bounds_to_string(Point::new(start, Column(0)), Point::new(end, last)).trim_end().to_string()
    }

    /// Processos rodando sob o shell deste painel.
    pub fn jobs(&self) -> Vec<String> { self.pid().map(jobs_of).unwrap_or_default() }

    pub fn shutdown(&mut self) {
        if let Some(l) = self.live.take() { l.tx.send(Msg::Shutdown); }
        self.exited = true;
    }
}

impl Drop for Pane { fn drop(&mut self) { self.shutdown(); } }

/// Filhos diretos (não zumbis) de `pid`, com a linha de comando. No macOS devolve vazio.
#[cfg(windows)]
pub fn jobs_of(pid: u32) -> Vec<String> {
    crate::winproc::children(pid).into_iter().map(|c| if c.chars().count() > 70 { format!("{}…", c.chars().take(70).collect::<String>()) } else { c }).collect()
}
#[cfg(not(any(target_os = "linux", windows)))]
pub fn jobs_of(_pid: u32) -> Vec<String> { Vec::new() }

#[cfg(target_os = "linux")]
pub fn jobs_of(pid: u32) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.as_bytes().first().is_some_and(u8::is_ascii_digit) { continue; }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{name}/stat")) else { continue };
        // "pid (comm) estado ppid ..." — comm pode ter espaços e parênteses
        let Some(rp) = stat.rfind(')') else { continue };
        let mut it = stat[rp + 1..].split_whitespace();
        let (Some(state), Some(ppid)) = (it.next(), it.next().and_then(|p| p.parse::<u32>().ok())) else { continue };
        if state == "Z" || ppid != pid { continue; }
        let cmd = std::fs::read(format!("/proc/{name}/cmdline")).ok()
            .map(|b| String::from_utf8_lossy(&b).replace('\0', " ").trim().to_string())
            .filter(|s| !s.is_empty()).unwrap_or_else(|| format!("(pid {name})"));
        let cmd = if cmd.chars().count() > 70 { format!("{}…", cmd.chars().take(70).collect::<String>()) } else { cmd };
        out.push(cmd);
    }
    out
}

fn key_bytes(key: Key, m: &egui::Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let csi = |c: &str| format!("\x1b[{c}").into_bytes();
    let arrow = |c: char| if m.shift || m.ctrl || m.alt {
        let n = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
        format!("\x1b[1;{n}{c}").into_bytes()
    } else if app_cursor { format!("\x1bO{c}").into_bytes() } else { format!("\x1b[{c}").into_bytes() };
    Some(match key {
        // Shift+Enter e Alt+Enter: ESC CR, que o Claude Code (e o zsh) entende como quebra de linha sem enviar
        Key::Enter => if m.shift || m.alt { b"\x1b\r".to_vec() } else { b"\r".to_vec() },
        Key::Backspace => if m.alt { b"\x1b\x7f".to_vec() } else if m.ctrl { vec![0x08] } else { vec![0x7f] },
        Key::Tab => if m.shift { csi("Z") } else { b"\t".to_vec() },
        Key::Escape => vec![0x1b],
        Key::ArrowUp => arrow('A'), Key::ArrowDown => arrow('B'), Key::ArrowRight => arrow('C'), Key::ArrowLeft => arrow('D'),
        Key::Home => if app_cursor { b"\x1bOH".to_vec() } else { csi("H") },
        Key::End => if app_cursor { b"\x1bOF".to_vec() } else { csi("F") },
        Key::PageUp => csi("5~"), Key::PageDown => csi("6~"), Key::Delete => csi("3~"), Key::Insert => csi("2~"),
        Key::F1 => b"\x1bOP".to_vec(), Key::F2 => b"\x1bOQ".to_vec(), Key::F3 => b"\x1bOR".to_vec(), Key::F4 => b"\x1bOS".to_vec(),
        Key::F5 => csi("15~"), Key::F6 => csi("17~"), Key::F7 => csi("18~"), Key::F8 => csi("19~"),
        Key::F9 => csi("20~"), Key::F10 => csi("21~"), Key::F11 => csi("23~"), Key::F12 => csi("24~"),
        Key::Space if m.ctrl => vec![0],
        k if m.ctrl && !m.shift => {
            // Ctrl+letra -> byte de controle
            let n = k.name();
            let c = n.chars().next().filter(|_| n.len() == 1)?.to_ascii_lowercase();
            match c { 'a'..='z' => vec![c as u8 - b'a' + 1], '[' => vec![0x1b], '\\' => vec![0x1c], ']' => vec![0x1d], _ => return None }
        }
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
enum KeyInput { Send(Vec<u8>), CopySelection, Ignore }

/// O que um evento de teclado faz no terminal. O egui-winit troca Ctrl+C/X/V (com ou sem Shift) por
/// `Copy`/`Cut`/`Paste` e não manda a tecla: aqui eles voltam a ser o que um terminal espera.
fn key_input(ev: egui::Event, mods: egui::Modifiers, app_cursor: bool, bracketed: bool) -> KeyInput {
    let shift = mods.shift;
    match ev {
        // Alt+letra é ESC + letra (pular palavras, atalhos do programa)
        egui::Event::Text(t) if mods.alt && !mods.ctrl => KeyInput::Send(format!("\x1b{t}").into_bytes()),
        // `Commit`: acentos e textos montados pelo método de entrada do sistema
        egui::Event::Text(t) | egui::Event::Ime(egui::ImeEvent::Commit(t)) => KeyInput::Send(t.into_bytes()),
        egui::Event::Copy if shift => KeyInput::CopySelection,
        egui::Event::Copy => KeyInput::Send(vec![0x03]),
        egui::Event::Cut => KeyInput::Send(vec![0x18]),
        // Ctrl+V sozinho: cola no Windows, como nos terminais de lá; no Unix é o Ctrl+V do programa
        egui::Event::Paste(_) if !shift && !cfg!(windows) => KeyInput::Send(vec![0x16]),
        egui::Event::Paste(t) => {
            // sem ESC: o texto colado não pode encerrar o modo de colagem e se passar por digitação
            let t = t.replace("\r\n", "\r").replace('\n', "\r").replace('\x1b', "");
            KeyInput::Send(if bracketed { format!("\x1b[200~{t}\x1b[201~") } else { t }.into_bytes())
        }
        egui::Event::Key { key: Key::C, pressed: true, modifiers, .. } if modifiers.ctrl && modifiers.shift => KeyInput::CopySelection,
        egui::Event::Key { key, pressed: true, modifiers, .. } => key_bytes(key, &modifiers, app_cursor).map_or(KeyInput::Ignore, KeyInput::Send),
        _ => KeyInput::Ignore,
    }
}

pub struct PaneUi { pub focused: bool, pub clicked: bool }

impl Pane {
    /// Desenha o terminal em todo o espaço disponível e trata o teclado/mouse.
    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette, font_size: f32) -> PaneUi {
        let font = FontId::monospace(font_size);
        let (cw, ch) = cell_size(ui.ctx(), &font);
        let avail = ui.available_size();
        let (rect, _) = ui.allocate_exact_size(avail, Sense::hover());
        let id = ui.make_persistent_id(("term-pane", self.id));
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, palette.bg);

        if self.want_focus { ui.memory_mut(|m| m.request_focus(id)); self.want_focus = false; }
        if resp.clicked() || resp.drag_started() { resp.request_focus(); }
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
        }

        let Some(l) = self.live.as_mut() else {
            painter.text(rect.center(), Align2::CENTER_CENTER, crate::i18n::tr("shell exited — Ctrl+' reopens it"), FontId::proportional(13.0), palette.ansi[8]);
            return PaneUi { focused, clicked: resp.clicked() };
        };
        let pad = 4.0;
        let inner = rect.shrink(pad);
        let cols = ((inner.width() / cw).floor() as usize).max(2);
        let rows = ((inner.height() / ch).floor() as usize).max(1);
        if (cols, rows) != (l.cols, l.rows) || (cw, ch) != (l.cw, l.ch) {
            l.cols = cols; l.rows = rows; l.cw = cw; l.ch = ch;
            l.term.lock().resize(Size { cols, rows });
            l.tx.send(Msg::Resize(wsize(cols, rows, cw, ch)));
        }

        let to_point = |p: Pos2, display_offset: usize| -> (Point, Side) {
            let x = (p.x - inner.left()).max(0.0);
            let y = (p.y - inner.top()).max(0.0);
            let colm = ((x / cw) as usize).min(cols - 1);
            let line = ((y / ch) as usize).min(rows - 1);
            let side = if (x / cw).fract() < 0.5 { Side::Left } else { Side::Right };
            (term::viewport_to_point(display_offset, Point::new(line, Column(colm))), side)
        };

        // mouse: seleção e rolagem
        {
            let mut t = l.term.lock();
            let off = t.grid().display_offset();
            if let Some(p) = resp.interact_pointer_pos() {
                if resp.drag_started() {
                    let (pt, side) = to_point(p, off);
                    t.selection = Some(Selection::new(SelectionType::Simple, pt, side));
                    self.dragging = true;
                } else if resp.dragged() && self.dragging {
                    let (pt, side) = to_point(p, off);
                    if let Some(s) = t.selection.as_mut() { s.update(pt, side); }
                }
            }
            if resp.clicked() { t.selection = None; }
            if !resp.dragged() { self.dragging = false; }
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.5 {
                    let lines = (scroll / ch).round() as i32;
                    if t.mode().contains(TermMode::ALT_SCREEN) && t.mode().contains(TermMode::ALTERNATE_SCROLL) {
                        let app = t.mode().contains(TermMode::APP_CURSOR);
                        let seq: &[u8] = match (lines > 0, app) { (true, true) => b"\x1bOA", (true, false) => b"\x1b[A", (false, true) => b"\x1bOB", (false, false) => b"\x1b[B" };
                        for _ in 0..lines.unsigned_abs().min(10) { l.tx.send(Msg::Input(seq.to_vec().into())); }
                    } else if lines != 0 {
                        t.scroll_display(Scroll::Delta(lines));
                    }
                }
            }
        }

        // teclado
        if focused {
            let (events, app_cursor) = (ui.input(|i| i.events.clone()), l.term.lock().mode().contains(TermMode::APP_CURSOR));
            let bracketed = l.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
            let mods = ui.input(|i| i.modifiers);
            for ev in events {
                match key_input(ev, mods, app_cursor, bracketed) {
                    KeyInput::Send(b) => {
                        self.ours = false;
                        l.term.lock().scroll_display(Scroll::Bottom);
                        l.tx.send(Msg::Input(b.into()));
                    }
                    KeyInput::CopySelection => if let Some(s) = l.term.lock().selection_to_string() { ui.ctx().copy_text(s); },
                    KeyInput::Ignore => {}
                }
            }
            // consome para os widgets do egui não reagirem (Tab/setas já travam o foco no terminal)
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Key { .. } | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut)));
        }

        // desenho
        let t = l.term.lock();
        let content = t.renderable_content();
        let tcolors = content.colors;
        let sel = content.selection;
        let cursor = content.cursor;
        let off = content.display_offset;
        let sel_bg = Color32::from_rgba_unmultiplied(palette.cursor.r(), palette.cursor.g(), palette.cursor.b(), 90);
        let mut lines: Vec<Vec<(usize, char, Color32, Color32, Flags)>> = vec![Vec::new(); rows];
        for ic in content.display_iter {
            let Some(vp) = term::point_to_viewport(off, ic.point) else { continue };
            if vp.line >= rows || vp.column.0 >= cols { continue; }
            let cell = &*ic;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) { continue; }
            let bold = cell.flags.contains(Flags::BOLD);
            let mut fg = palette.resolve(cell.fg, tcolors, bold);
            let mut bg = palette.resolve(cell.bg, tcolors, false);
            if cell.flags.contains(Flags::INVERSE) { std::mem::swap(&mut fg, &mut bg); }
            if cell.flags.contains(Flags::DIM) { fg = dim(fg, bg); }
            lines[vp.line].push((vp.column.0, cell.c, fg, bg, cell.flags));
        }
        let fits = |c: char| c.is_ascii() || ui.fonts(|f| fits_cell(f, &font, c));
        for (r, cells) in lines.iter().enumerate() {
            let y = inner.top() + r as f32 * ch;
            // fundos: agrupa por cor
            let mut i = 0;
            while i < cells.len() {
                let (c0, _, _, bg, fl) = cells[i];
                let w = if fl.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
                let mut j = i + 1;
                let mut end = c0 + w;
                while j < cells.len() && cells[j].3 == bg && cells[j].0 == end { end += if cells[j].4.contains(Flags::WIDE_CHAR) { 2 } else { 1 }; j += 1; }
                if bg != palette.bg {
                    painter.rect_filled(Rect::from_min_size(Pos2::new(inner.left() + c0 as f32 * cw, y), Vec2::new((end - c0) as f32 * cw, ch)), 0.0, bg);
                }
                i = j;
            }
            // texto: agrupa trechos de mesma cor
            let mut i = 0;
            while i < cells.len() {
                let (c0, c, fg, _, fl) = cells[i];
                if (c == ' ' || c == '\0') && !fl.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT) { i += 1; continue; }
                let mut s = String::new();
                s.push(if c == '\0' { ' ' } else { c });
                let mut j = i + 1;
                let mut next = c0 + if fl.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
                let alone = !fits(c);
                while !alone && j < cells.len() && fits(cells[j].1) && cells[j].2 == fg && cells[j].0 == next && cells[j].4 & (Flags::ALL_UNDERLINES | Flags::STRIKEOUT) == fl & (Flags::ALL_UNDERLINES | Flags::STRIKEOUT) {
                    s.push(if cells[j].1 == '\0' { ' ' } else { cells[j].1 });
                    next += if cells[j].4.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
                    j += 1;
                }
                let x = inner.left() + c0 as f32 * cw;
                if !fl.contains(Flags::HIDDEN) { painter.text(Pos2::new(x, y), Align2::LEFT_TOP, &s, font.clone(), fg); }
                let wpx = (next - c0) as f32 * cw;
                if fl.intersects(Flags::ALL_UNDERLINES) { painter.hline(x..=x + wpx, y + ch - 1.5, Stroke::new(1.0_f32, fg)); }
                if fl.contains(Flags::STRIKEOUT) { painter.hline(x..=x + wpx, y + ch * 0.5, Stroke::new(1.0_f32, fg)); }
                i = j;
            }
            // seleção
            if let Some(sr) = &sel {
                let line = Line(r as i32 - off as i32);
                for c in 0..cols {
                    if sr.contains(Point::new(line, Column(c))) {
                        painter.rect_filled(Rect::from_min_size(Pos2::new(inner.left() + c as f32 * cw, y), Vec2::new(cw, ch)), 0.0, sel_bg);
                    }
                }
            }
        }
        // cursor
        if cursor.shape != alacritty_terminal::vte::ansi::CursorShape::Hidden && off == 0 {
            if let Some(vp) = term::point_to_viewport(off, cursor.point) {
                if vp.line < rows && vp.column.0 < cols {
                    let r = Rect::from_min_size(Pos2::new(inner.left() + vp.column.0 as f32 * cw, inner.top() + vp.line as f32 * ch), Vec2::new(cw, ch));
                    if focused {
                        painter.rect_filled(r, 0.0, palette.cursor.gamma_multiply(0.85));
                        // a letra sob o cursor continua legível, na cor do fundo
                        if let Some(&(_, c, _, _, fl)) = lines[vp.line].iter().find(|cell| cell.0 == vp.column.0) {
                            if !matches!(c, ' ' | '\0' | '\u{a0}') && !fl.contains(Flags::HIDDEN) { painter.text(r.min, Align2::LEFT_TOP, c, font.clone(), palette.bg); }
                        }
                    }
                    else { painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, palette.cursor), egui::epaint::StrokeKind::Inside); }
                }
            }
        }
        let _ = NamedColor::Foreground;
        PaneUi { focused, clicked: resp.clicked() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::theme_find;

    /// Num computador lento, o comando chegava antes de o shell abrir e sumia.
    #[test]
    fn the_command_waits_for_the_shell_to_write_something() {
        let (mut p, typed) = Pane::paper(b"");
        let (wake, rx) = channel();
        p.live.as_mut().unwrap().rx = rx;
        let pal = Palette::from_theme(theme_find("phosphor"));
        p.pending = Some(Pending { cmd: "dir".into(), quiet_at: None, max_at: Instant::now() + Duration::from_secs(60), blank: true, ending: None });
        let go = |p: &mut Pane| { wake.send(TEvent::Wakeup).unwrap(); p.poll(&pal); std::thread::sleep(Duration::from_millis(250)); p.poll(&pal); };
        go(&mut p);
        assert!(typed.try_recv().is_err(), "a tela ainda está vazia");
        p.print(b"C:\\>");
        go(&mut p);
        assert!(typed.try_recv().unwrap().starts_with(b"dir"));
    }

    #[test]
    fn palette_follows_theme() {
        let t = theme_find("phosphor");
        let p = Palette::from_theme(t);
        assert_eq!(p.bg, col(t.bg));
        assert_eq!(p.ansi[1], col(t.err));
        assert_eq!(p.ansi[2], col(t.accent));
        let light = Palette::from_theme(theme_find("paper"));
        assert_eq!(light.ansi[0], col("#1d2733"), "tema claro: 'preto' é escuro");
    }

    #[test]
    fn indexed_colors() {
        let p = Palette::from_theme(theme_find("ice"));
        assert_eq!(p.indexed(3), p.ansi[3]);
        assert_eq!(p.indexed(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(p.indexed(21), Color32::from_rgb(0, 0, 255));
        assert_eq!(p.indexed(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(p.indexed(232), Color32::from_rgb(8, 8, 8));
        assert_eq!(p.indexed(255), Color32::from_rgb(238, 238, 238));
    }

    #[test]
    fn key_encoding() {
        let none = egui::Modifiers::default();
        let ctrl = egui::Modifiers { ctrl: true, ..Default::default() };
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        assert_eq!(key_bytes(Key::Enter, &none, false).unwrap(), b"\r");
        assert_eq!(key_bytes(Key::C, &ctrl, false).unwrap(), vec![3]);
        assert_eq!(key_bytes(Key::D, &ctrl, false).unwrap(), vec![4]);
        assert_eq!(key_bytes(Key::ArrowUp, &none, false).unwrap(), b"\x1b[A");
        assert_eq!(key_bytes(Key::ArrowUp, &none, true).unwrap(), b"\x1bOA");
        assert_eq!(key_bytes(Key::ArrowRight, &ctrl, false).unwrap(), b"\x1b[1;5C");
        assert_eq!(key_bytes(Key::Tab, &shift, false).unwrap(), b"\x1b[Z");
        assert_eq!(key_bytes(Key::F5, &none, false).unwrap(), b"\x1b[15~");
        assert_eq!(key_bytes(Key::Space, &ctrl, false).unwrap(), vec![0]);
        assert!(key_bytes(Key::A, &none, false).is_none(), "letras vêm como Text");
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn jobs_lists_children_only() {
        const RUN: &[&str] = if cfg!(windows) { &["ping", "-n", "31", "127.0.0.1"] } else { &["sleep", "30"] };
        let it = RUN[..if cfg!(windows) { 3 } else { 2 }].join(" ");
        let mut child = std::process::Command::new(RUN[0]).args(&RUN[1..]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let has = |j: &[String]| j.iter().any(|c| c.replace('"', "").contains(&it));
        std::thread::sleep(Duration::from_millis(100));
        let me = std::process::id();
        let j = jobs_of(me);
        assert!(has(&j), "achou o filho: {j:?}");
        assert!(jobs_of(1_999_999).is_empty());
        child.kill().unwrap();
        let _ = child.wait();
        assert!(!has(&jobs_of(me)), "zumbi/encerrado não conta");
    }

    #[test]
    fn a_command_ends_with_the_enter_of_each_system() {
        assert_eq!(typed(false, "make"), b"make\n");
        assert_eq!(typed(true, "make"), b"make\r");
        assert_eq!(typed(true, "cd x\nmake"), b"cd x\rmake\r");
        assert_eq!(typed(true, "cd x\r\nmake"), b"cd x\rmake\r", "um Enter por linha");
    }

    #[test]
    fn real_shell_runs_a_command() {
        let (wake, hits) = { let c = Arc::new(std::sync::atomic::AtomicUsize::new(0)); let c2 = c.clone(); (Arc::new(move || { c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }) as Wake, c) };
        let mut p = Pane::new(1);
        let pal = Palette::from_theme(theme_find("phosphor"));
        let cwd = std::env::temp_dir();
        p.exec(if cfg!(windows) { "echo ced-42-ok" } else { "echo ced-$((20+22))-ok" }, cwd.to_str().unwrap(), wake).expect("abre o pty");
        assert!(p.started() && p.pid().is_some() && p.has_pending());
        let mut found = false;
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            p.poll(&pal);
            let text = {
                let l = p.live.as_ref().unwrap();
                let t = l.term.lock();
                let g = t.grid();
                let mut s = String::new();
                for line in 0..g.screen_lines() {
                    for c in 0..g.columns() { s.push(g[Line(line as i32)][Column(c)].c); }
                    s.push('\n');
                }
                s
            };
            if text.lines().any(|l| l.trim_start().starts_with("ced-42-ok")) { found = true; break; }
        }
        assert!(found, "o shell executou o comando e a saída chegou ao emulador");
        assert!(hits.load(std::sync::atomic::Ordering::SeqCst) > 0, "a UI foi acordada");
        #[cfg(target_os = "linux")]
        assert_eq!(p.cwd().map(std::path::PathBuf::from).and_then(|p| p.canonicalize().ok()), cwd.canonicalize().ok());
        p.shutdown();
        assert!(!p.started());
    }

    #[test]
    fn copy_cut_and_paste_events_become_terminal_input() {
        use egui::Event::{Copy, Cut, Paste};
        let send = |b: &[u8]| KeyInput::Send(b.to_vec());
        assert_eq!(key_input(Copy, egui::Modifiers::NONE, false, false), send(b"\x03"), "Ctrl+C interrompe");
        assert_eq!(key_input(Copy, egui::Modifiers::SHIFT, false, false), KeyInput::CopySelection, "Ctrl+Shift+C copia");
        assert_eq!(key_input(Cut, egui::Modifiers::NONE, false, false), send(b"\x18"));
        assert_eq!(key_input(Paste("a\nb".into()), egui::Modifiers::SHIFT, false, false), send(b"a\rb"));
        assert_eq!(key_input(Paste("a\x1b[201~b".into()), egui::Modifiers::SHIFT, false, true), send(b"\x1b[200~a[201~b\x1b[201~"), "o texto colado não encerra a colagem");
        if !cfg!(windows) { assert_eq!(key_input(Paste("a".into()), egui::Modifiers::NONE, false, false), send(b"\x16")); }
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn ctrl_c_kills_the_running_program() {
        let mut p = Pane::new(7);
        let pal = Palette::from_theme(theme_find("phosphor"));
        let (cmd, it) = if cfg!(windows) { ("ping -n 97 127.0.0.1", "-n 97") } else { ("sleep 97", "sleep 97") };
        p.exec(cmd, std::env::temp_dir().to_str().unwrap(), Arc::new(|| {})).unwrap();
        let wait = |p: &mut Pane, running: bool| (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            p.poll(&pal);
            p.jobs().iter().any(|j| j.contains(it)) == running
        });
        assert!(wait(&mut p, true), "o programa começou");
        let ctx = egui::Context::default();
        p.want_focus = true;
        for events in [vec![], vec![], vec![egui::Event::Copy]] {
            let _ = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { p.ui(ui, &pal, 13.0); }); });
        }
        assert!(wait(&mut p, false), "Ctrl+C encerrou o programa");
        assert!(p.started(), "o shell continua aberto");
    }
}
