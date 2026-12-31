//! Agentes no texto dos arquivos abertos: ler (com o que ainda não foi salvo), editar, selecionar e salvar.
//! Cada edição entra no desfazer do usuário, como se fosse digitada.
use crate::app::*;
use crate::edit::Sel;
use crate::i18n::{tr, tr_args};
use crate::remote::arg;
use serde_json::{json, Value};

const MAX_TEXT: usize = 200_000;

fn number(a: &Value, k: &str) -> Option<usize> { a.get(k).and_then(Value::as_u64).map(|n| n.clamp(1, 100_000_000) as usize - 1) }

impl App {
    /// O arquivo pedido, ou o que está na frente. `open`: abre se for preciso.
    fn remote_doc(&mut self, a: &Value, open: bool) -> Result<usize, String> {
        let i = match a.get("path").and_then(Value::as_str) {
            None => Some(self.active).filter(|i| *i < self.docs.len()).ok_or_else(|| tr("No file open").to_string())?,
            Some(p) => {
                let path = self.full_path(p);
                if self.find_doc(&path).is_none() && open { self.asked("open", &json!({ "path": path }))?; }
                self.find_doc(&path).ok_or_else(|| tr_args("File not open: {file}", &[("file", &path)]))?
            }
        };
        if self.docs[i].is_picture() || self.docs[i].huge.is_some() { return Err(tr("this file has no text that can be edited in Ced").into()); }
        Ok(i)
    }

    /// Leva o cursor até lá e mostra a linha. Usado também por definição, documentação e sugestões.
    pub(crate) fn remote_cursor(&mut self, a: &Value) -> Result<usize, String> {
        let i = self.remote_doc(a, true)?;
        let d = &mut self.docs[i];
        if let Some(line) = number(a, "line") {
            let at = d.text.clamp((line, number(a, "column").unwrap_or(0)));
            d.field.put_cursor(&d.text, at);
            (d.cursor, d.goto) = (at, Some(at));
        }
        self.active = i;
        self.ext.front = None;
        Ok(i)
    }

    pub(crate) fn remote_text(&mut self, op: &str, a: &Value) -> Result<Value, String> {
        match op {
            "read" => {
                let i = self.remote_doc(a, false)?;
                let d = &self.docs[i];
                let (first, count) = (number(a, "line").unwrap_or(0), a.get("lines").and_then(Value::as_u64).unwrap_or(2000).clamp(1, 100_000) as usize);
                let last = first.saturating_add(count).min(d.text.line_count());
                let text: String = if first < last { d.text[d.text.span(first).start..d.text.span(last - 1).end].chars().take(MAX_TEXT).collect() } else { String::new() };
                Ok(json!({ "path": d.path, "line": first + 1, "total_lines": d.text.line_count(), "unsaved": d.dirty, "text": text }))
            }
            "edit" => {
                let new = a.get("new_text").and_then(Value::as_str).ok_or_else(|| tr_args("missing: {name}", &[("name", &"new_text")]))?;
                let old = arg_raw(a, "old_text")?;
                let i = self.remote_doc(a, true)?;
                let now = self.ctx.input(|i| i.time);
                let d = &mut self.docs[i];
                let at = if old.is_empty() {
                    // sem trecho para trocar, só dá para escrever num arquivo vazio
                    if !d.text.is_empty() { return Err(tr("old_text is empty and the file is not: pass the text to replace").into()); }
                    0
                } else {
                    let mut found = d.text.match_indices(old).map(|m| m.0);
                    let at = found.next().ok_or_else(|| tr("old_text is not in the file: read it again").to_string())?;
                    if found.next().is_some() { return Err(tr("old_text is in more than one place: pass more text around it").into()); }
                    at
                };
                let (lo, hi) = (d.text.at(at), d.text.at(at + old.len()));
                d.field.replace(&mut d.text, lo, hi, new, now, false);
                d.touch();
                d.md_cache = None;
                (d.cursor, d.goto) = (d.field.sel.head, Some(d.field.sel.head));
                (self.comp, self.popup) = (None, None);
                Ok(json!({ "path": self.docs[i].path, "line": lo.0 + 1, "note": "The user can undo it. Ced saves by itself; editor_save saves now." }))
            }
            "undo" => {
                let i = self.remote_doc(a, false)?;
                let d = &mut self.docs[i];
                if !d.field.step(&mut d.text, a.get("redo").and_then(Value::as_bool) == Some(true)) { return Err(tr("nothing to undo or redo").into()); }
                d.touch();
                d.md_cache = None;
                (d.cursor, d.goto) = (d.field.sel.head, Some(d.field.sel.head));
                Ok(Value::String("done".into()))
            }
            "select" => {
                let i = self.remote_cursor(a)?;
                let d = &mut self.docs[i];
                let tail = d.cursor;
                let head = number(a, "end_line").map_or(tail, |l| d.text.clamp((l, number(a, "end_column").unwrap_or(0))));
                d.field.sel = Sel { tail, head };
                (d.cursor, d.goto, d.pick) = (head, Some(head), Some(Sel { tail, head }));
                let (a, b) = d.field.sel.sorted();
                Ok(json!({ "selected": d.text.slice(a, b).chars().take(MAX_TEXT).collect::<String>() }))
            }
            _ => {
                let i = self.remote_doc(a, false)?;
                if self.save_doc(i) { return Ok(Value::String(format!("saved: {}", self.docs[i].path))); }
                Err(if self.modal.is_some() { tr("Ced is asking the user about this file").to_string() } else { self.status.clone() })
            }
        }
    }
}

/// Como `arg`, mas aceita vazio e só espaços: aqui eles são o próprio texto.
fn arg_raw<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> { a.get(k).and_then(Value::as_str).ok_or_else(|| arg(a, k).err().unwrap_or_default()) }
