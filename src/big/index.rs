//! Índice das fileiras, montado numa thread enquanto o arquivo já está na tela.
use super::{rows::row_len, MAX_ROW, STEP};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const CHUNK: usize = 1 << 20;

/// Começo de uma página: onde está, em que linha, e se ela já vinha da página anterior.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point { pub offset: u64, pub line: u64, pub inside: bool }

#[derive(Default)]
pub struct Table {
    pub points: Vec<Point>,
    pub rows: u64,
    pub lines: u64,
    /// Bytes já percorridos.
    pub read: u64,
    pub done: bool,
    pub error: Option<String>,
}

pub struct Index { table: Arc<Mutex<Table>>, cancel: Arc<AtomicBool> }

impl Drop for Index { fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); } }

fn lock(t: &Mutex<Table>) -> MutexGuard<'_, Table> { t.lock().unwrap_or_else(|e| e.into_inner()) }

/// Percorre `src`, que começa em `from`, acrescentando à tabela.
fn scan(mut src: impl Read, from: Point, table: &Mutex<Table>, cancel: &AtomicBool, wake: &dyn Fn()) -> std::io::Result<()> {
    let (mut buf, mut have) = (vec![0u8; CHUNK + MAX_ROW + 1], 0);
    let (mut at, mut rows, mut last_wake) = (from, lock(table).rows, Instant::now());
    let mut fresh = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) { return Ok(()); }
        let n = match src.read(&mut buf[have..]) { Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue, r => r? };
        have += n;
        let mut used = 0;
        while let Some(len) = row_len(&buf[used..have], n == 0) {
            if rows % STEP as u64 == 0 { fresh.push(at); }
            used += len;
            let ends = buf[used - 1] == b'\n';
            at = Point { offset: at.offset + len as u64, line: at.line + u64::from(ends), inside: !ends };
            rows += 1;
        }
        buf.copy_within(used..have, 0);
        have -= used;
        // depois do último \n há uma linha vazia, como no editor
        if n == 0 && !at.inside { if rows % STEP as u64 == 0 { fresh.push(at); } rows += 1; }
        let mut t = lock(table);
        t.points.append(&mut fresh);
        (t.rows, t.lines, t.read, t.done) = (rows, at.line + 1, at.offset, n == 0);
        drop(t);
        if n == 0 { return Ok(()); }
        if last_wake.elapsed() > Duration::from_millis(100) { wake(); last_wake = Instant::now(); }
    }
}

impl Index {
    /// `before`: índice anterior do mesmo arquivo, que só cresceu; continua do começo da última página.
    pub fn start(path: &str, before: Option<&Index>, wake: impl Fn() + Send + 'static) -> Index {
        let (mut old, mut from) = (Table::default(), Point::default());
        if let Some(b) = before {
            old.points = lock(&b.table).points.clone();
            from = old.points.pop().unwrap_or_default();
            old.rows = (old.points.len() * STEP) as u64;
        }
        let (table, cancel) = (Arc::new(Mutex::new(old)), Arc::new(AtomicBool::new(false)));
        let (t, c, path) = (table.clone(), cancel.clone(), path.to_string());
        std::thread::spawn(move || {
            let r = crate::fsops::reader_from(&path, from.offset).and_then(|f| scan(f, from, &t, &c, &wake));
            if let Err(e) = r { let mut t = lock(&t); t.error = Some(e.to_string()); t.done = true; }
            wake();
        });
        Index { table, cancel }
    }

    pub fn table(&self) -> MutexGuard<'_, Table> { lock(&self.table) }

    /// Começo da página `n` e onde ela termina, quando já se sabe.
    pub fn page(&self, n: usize) -> Option<(Point, Option<u64>)> {
        let t = self.table();
        Some((*t.points.get(n)?, t.points.get(n + 1).map(|p| p.offset)))
    }
}
