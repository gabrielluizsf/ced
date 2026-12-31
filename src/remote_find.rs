//! Agentes na busca do projeto e no servidor de linguagem. As respostas chegam depois: um pedido começa, outro lê.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::md::{plain, Block};
use crate::remote::arg;
use eframe::egui::Pos2;
use serde_json::{json, Value};

const MAX_ITEMS: usize = 100;

fn words(blocks: &[Block], out: &mut String) {
    for b in blocks {
        match b {
            Block::Heading { spans, .. } | Block::Para(spans) => out.push_str(&plain(spans)),
            Block::Code { text, .. } => out.push_str(text),
            Block::Quote(b) => words(b, out),
            Block::List { items, .. } => for i in items { out.push_str("- "); words(&i.blocks, out); },
            Block::Rule => {}
            Block::Table { head, rows } => for r in std::iter::once(head).chain(rows) { out.push_str(&r.iter().map(|c| plain(c)).collect::<Vec<_>>().join(" | ")); out.push('\n'); },
        }
        out.push('\n');
    }
}

impl App {
    pub(crate) fn remote_found(&self) -> Value {
        let hits: Vec<Value> = self.search.hits.iter().map(|h| json!({ "path": h.path, "line": h.line, "column": h.col + 1, "text": h.snippet, "file_name_match": h.by_name })).collect();
        json!({ "text": self.search.last_query, "searching": self.search.running, "hits": hits })
    }

    pub(crate) fn remote_symbol(&mut self, a: &Value) -> Result<Value, String> {
        let what = arg(a, "what")?;
        if !matches!(what, "definition" | "docs" | "complete") { return Err(tr_args("unknown operation: {name}", &[("name", &what)])); }
        if self.modal.is_some() { return Err(tr("the user has a dialog open").into()); }
        self.remote_cursor(a)?;
        (self.comp, self.popup) = (None, None);
        self.status.clear();
        match what {
            "definition" => self.definition_at_cursor(),
            "docs" => { let at = self.cursor_at(); self.docs_at(at, self.last_cursor_pos.unwrap_or(Pos2::new(300.0, 200.0)), false); }
            _ => self.do_complete(),
        }
        Ok(Value::String("asked the language server: read the answer with editor_symbol_read".into()))
    }

    pub(crate) fn remote_symbol_read(&self) -> Value {
        let docs = self.popup.as_ref().map(|p| {
            let mut s = String::new();
            words(&p.md, &mut s);
            if let Some((title, text)) = &p.text { s += &format!("{title}\n{text}"); }
            json!({ "problems": p.diags.iter().map(|d| &d.1).collect::<Vec<_>>(), "text": s.trim() })
        });
        let options = self.comp.as_ref().map(|c| c.items.iter().take(MAX_ITEMS).map(|i| json!({ "label": i.label, "detail": i.detail })).collect::<Vec<_>>());
        let places = if let Some(Modal::Targets(l)) = &self.modal { Some(l.iter().map(|t| json!({ "path": t.path, "line": t.line + 1 })).collect::<Vec<_>>()) } else { None };
        let at = self.docs.get(self.active).map(|d| json!({ "path": d.path, "line": d.cursor.0 + 1, "column": d.cursor.1 + 1 }));
        json!({ "cursor": at, "docs": docs, "completions": options, "definitions": places, "status": self.status })
    }

    /// Aceita uma sugestão ou vai a uma das definições, pelo número na lista (a partir de 0).
    pub(crate) fn remote_symbol_pick(&mut self, a: &Value) -> Result<Value, String> {
        let n = a.get("index").and_then(Value::as_u64).ok_or_else(|| tr_args("missing: {name}", &[("name", &"index")]))? as usize;
        let none = || tr("there is nothing with this number: read the list again").to_string();
        if let Some(Modal::Targets(l)) = &self.modal {
            let t = l.get(n).cloned().ok_or_else(none)?;
            self.modal = None;
            let from = self.docs.get(self.active).map(|d| d.path.clone()).unwrap_or_default();
            self.jump_to(&from, &t);
            return Ok(Value::String(format!("open: {}", t.path)));
        }
        if self.comp.as_ref().is_none_or(|c| n >= c.items.len()) || self.active >= self.docs.len() { return Err(none()); }
        let ctx = self.ctx.clone();
        self.accept_completion(&ctx, self.active, n);
        Ok(Value::String("inserted".into()))
    }
}
