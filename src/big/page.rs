//! Uma página: lê o trecho, separa em fileiras e colore, sempre fora da interface.
use super::{index::Point, rows::row_len, MAX_ROW, STEP};
use crate::encoding::{self, Kind};
use crate::highlight::{Highlighter, Runs};
use crate::theme::Theme;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// Fileiras anteriores lidas pela gramática para acertar o estado (texto ou comentário já aberto).
const WARM: usize = 256;
/// As cores chegam à tela de tantas em tantas fileiras.
const BATCH: usize = 64;

pub struct Row {
    pub text: String,
    /// Número da linha (base 0) nas fileiras que a começam.
    pub line: Option<u64>,
    /// Vazio enquanto as cores não chegam.
    pub runs: Runs,
}

/// `Colors`: a partir de qual fileira da página.
pub enum Part { Rows(Vec<Row>), Colors(usize, Vec<Runs>), Failed(String) }

/// Página sendo preparada. Soltar cancela.
pub struct Job { pub rx: Receiver<Part>, pub theme: u64, cancel: Arc<AtomicBool> }

impl Drop for Job { fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); } }

/// O que uma thread precisa saber para montar uma página.
pub struct Order { pub path: String, pub kind: Kind, pub start: Point, pub end: Option<u64>, pub before: Option<Point>, pub theme: &'static Theme }

/// Codificação pelo começo do arquivo. `None` = UTF-16, em que o byte do `\n` não separa linhas.
pub fn sniff(head: &[u8], whole: bool) -> Option<Kind> {
    let cut = if whole { head.len() } else { match std::str::from_utf8(head) { Err(e) if e.error_len().is_none() => e.valid_up_to(), _ => head.len() } };
    match encoding::decode(head[..cut].to_vec()).1.kind { Kind::Utf16Le | Kind::Utf16Be => None, k => Some(k) }
}

fn decode(b: &[u8], kind: Kind) -> String {
    let b = b.strip_suffix(b"\n").unwrap_or(b);
    let b = b.strip_suffix(b"\r").unwrap_or(b);
    match kind {
        Kind::Legacy(e) => e.decode_without_bom_handling(b).0.into_owned(),
        Kind::Bytes => b.iter().map(|b| *b as char).collect(),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// Fileiras entre `start` e `end` (ou até `STEP` delas).
pub fn read(path: &str, kind: Kind, start: Point, end: Option<u64>) -> std::io::Result<Vec<Row>> {
    let most = (STEP * MAX_ROW + 1) as u64;
    let bytes = crate::fsops::read_range(path, start.offset, end.map_or(most, |e| e.saturating_sub(start.offset).min(most)))?;
    let (mut rows, mut at, mut line, mut inside) = (Vec::with_capacity(STEP), 0, start.line, start.inside);
    while rows.len() < STEP {
        let Some(len) = row_len(&bytes[at..], true) else { break };
        let part = &bytes[at..at + len];
        rows.push(Row { text: decode(part, kind), line: (!inside).then_some(line), runs: Runs::new() });
        inside = part[len - 1] != b'\n';
        line += u64::from(!inside);
        at += len;
    }
    if start.offset == 0 { if let Some(r) = rows.first_mut() { if r.text.starts_with('\u{feff}') { r.text.remove(0); } } }
    // a linha vazia depois do último \n
    if end.is_none() && at == bytes.len() && !inside && rows.len() < STEP { rows.push(Row { text: String::new(), line: Some(line), runs: Runs::new() }); }
    Ok(rows)
}

/// `None` = sem gramática, ou cancelado.
fn colors(hl: &Highlighter, o: &Order, rows: &[String], stop: &dyn Fn() -> bool, send: &dyn Fn(usize, Vec<Runs>)) -> Option<()> {
    let mut st = hl.colorer(&o.path, o.theme)?;
    let cx = hl.context(o.theme);
    let mut paint = |text: &str| { let mut out = Runs::new(); st.line(&cx, &format!("{text}\n"), 0, &mut out, stop).then_some(out) };
    if let Some(b) = o.before {
        let warm = read(&o.path, o.kind, b, Some(o.start.offset)).unwrap_or_default();
        for r in &warm[warm.len().saturating_sub(WARM)..] { paint(&r.text)?; }
    }
    for (i, some) in rows.chunks(BATCH).enumerate() { send(i * BATCH, some.iter().map(|r| paint(r)).collect::<Option<_>>()?); }
    Some(())
}

impl Job {
    /// Entrega primeiro as fileiras e depois as cores.
    pub fn start(hl: &Highlighter, order: Order, wake: impl Fn() + Send + 'static) -> Job {
        let ((tx, rx), cancel) = (channel(), Arc::new(AtomicBool::new(false)));
        let (hl, stop, theme) = (hl.clone(), cancel.clone(), order.theme.key());
        std::thread::spawn(move || {
            let rows = match read(&order.path, order.kind, order.start, order.end) { Ok(r) => r, Err(e) => { let _ = tx.send(Part::Failed(e.to_string())); return wake(); } };
            let texts: Vec<String> = rows.iter().map(|r| r.text.clone()).collect();
            if tx.send(Part::Rows(rows)).is_err() { return; }
            wake();
            colors(&hl, &order, &texts, &|| stop.load(Ordering::Relaxed), &|at, c| { let _ = tx.send(Part::Colors(at, c)); wake(); });
            // avisa que acabou, mesmo sem cores
            drop(tx);
            wake();
        });
        Job { rx, theme, cancel }
    }
}
