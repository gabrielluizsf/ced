//! Desfazer e refazer guardando só os trechos trocados.
use super::{buffer::Buffer, Sel};

/// Uma pausa maior que esta (s) começa outro passo.
const PAUSE: f64 = 1.0;
/// Digitação sem pausa também vira passos deste tamanho (s).
const LONGEST: f64 = 30.0;
/// Texto guardado, no máximo. O passo mais recente fica sempre.
const MAX_BYTES: usize = 64 << 20;

struct Edit { at: usize, old: String, new: String }

struct Group { edits: Vec<Edit>, before: Sel, after: Sel, began: f64, last: f64, open: bool }

impl Group { fn bytes(&self) -> usize { self.edits.iter().map(|e| e.old.len() + e.new.len()).sum() } }

#[derive(Default)]
pub struct History { undo: Vec<Group>, redo: Vec<Group>, bytes: usize }

impl History {
    /// `joins`: digitação comum, que se junta à anterior num passo só.
    pub fn record(&mut self, at: usize, old: String, new: &str, before: Sel, after: Sel, now: f64, joins: bool) {
        self.redo.clear();
        self.bytes += old.len() + new.len();
        match self.undo.last_mut().filter(|g| joins && g.open && g.after == before && now - g.last < PAUSE && now - g.began < LONGEST) {
            Some(g) => {
                (g.after, g.last) = (after, now);
                match g.edits.last_mut() {
                    Some(e) if old.is_empty() && e.at + e.new.len() == at => e.new.push_str(new),
                    _ => g.edits.push(Edit { at, old, new: new.into() }),
                }
            }
            None => self.undo.push(Group { edits: vec![Edit { at, old, new: new.into() }], before, after, began: now, last: now, open: joins }),
        }
        let mut drop = 0;
        while self.bytes > MAX_BYTES && drop + 1 < self.undo.len() { self.bytes -= self.undo[drop].bytes(); drop += 1; }
        self.undo.drain(..drop);
    }

    pub fn undo(&mut self, buf: &mut Buffer) -> Option<Sel> {
        let mut g = self.undo.pop()?;
        for e in g.edits.iter().rev() { buf.replace(e.at..e.at + e.new.len(), &e.old); }
        self.bytes -= g.bytes();
        g.open = false;
        let s = g.before;
        self.redo.push(g);
        Some(s)
    }

    pub fn redo(&mut self, buf: &mut Buffer) -> Option<Sel> {
        let g = self.redo.pop()?;
        for e in &g.edits { buf.replace(e.at..e.at + e.old.len(), &e.new); }
        self.bytes += g.bytes();
        let s = g.after;
        self.undo.push(g);
        Some(s)
    }
}
