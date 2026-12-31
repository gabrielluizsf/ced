//! Agentes nos Ajustes, nas extensões, na janela, nos terminais lado a lado e na atualização do Ced.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::keymap::{self, SetResult};
use crate::remote::arg;
use crate::term_layout::SplitDir;
use crate::update::Step;
use eframe::egui::ViewportCommand;
use serde_json::{json, Value};

impl App {
    pub(crate) fn remote_settings(&self) -> Value {
        let keys: serde_json::Map<String, Value> = keymap::CMDS.iter().filter(|c| !c.fixed).map(|c| (c.id.to_string(), self.keys.accel(c.id).into())).collect();
        let langs = self.ext.host.langs.borrow();
        let update = match &self.update { Step::Idle => json!(null), Step::Found(r) => json!({ "version": r.tag, "notes": r.notes, "state": "available" }), Step::Working(r) => json!({ "version": r.tag, "state": "installing" }), Step::Ready(v) => json!({ "version": v, "state": "restart to use it" }) };
        let exts: Vec<Value> = self.ext.host.infos().iter().map(|i| json!({ "id": i.manifest.id, "name": i.manifest.name, "on": !self.ext.reg.is_off(&i.manifest.id), "built_in": i.bundled })).collect();
        json!({ "version": env!("CARGO_PKG_VERSION"), "theme": self.theme.id, "themes": crate::theme_list::all().iter().map(|t| t.id).collect::<Vec<_>>(),
            "language": langs.current(), "languages": langs.list().iter().map(|l| l.0).collect::<Vec<_>>(), "shortcuts": keys, "top_bar": self.bar_order(), "look_for_updates": !self.s.no_updates, "draw_without_graphics_card": self.s.software,
            "agents_may_answer": self.s.ai_answers, "update": update, "extensions": exts })
    }

    pub(crate) fn remote_set(&mut self, a: &Value) -> Result<Value, String> {
        let o = a.as_object().filter(|o| !o.is_empty()).ok_or_else(|| tr("nothing to change").to_string())?;
        // quem libera isto é só o usuário, nos Ajustes
        if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "shortcuts" | "top_bar" | "look_for_updates" | "draw_without_graphics_card" | "language")) { return Err(tr_args("«{name}» cannot be changed here", &[("name", k)])); }
        let mut keys = self.keys.clone();
        for (id, v) in a.get("shortcuts").and_then(Value::as_object).into_iter().flatten() {
            match v.as_str() {
                None if v.is_null() && keymap::cmd(id).is_some() => keys.reset(id),
                Some(k) if keys.set(id, k) == SetResult::Ok => {}
                _ => return Err(tr_args("the shortcut for «{name}» is invalid or already used", &[("name", id)])),
            }
        }
        if let Some(l) = a.get("language").and_then(Value::as_str) {
            if !self.ext.host.langs.borrow().list().iter().any(|x| x.0 == l) { return Err(tr("language: unknown language").into()); }
            self.s.language = l.into();
            self.ext.host.set_language(l);
        }
        self.keys = keys;
        if let Some(b) = a.get("top_bar").and_then(Value::as_array) {
            let known = self.bar_order();
            self.s.bar = b.iter().filter_map(Value::as_str).filter(|x| known.iter().any(|k| k == x)).map(str::to_string).collect();
        }
        if let Some(on) = a.get("look_for_updates").and_then(Value::as_bool) { self.set_updates(on); }
        if let Some(on) = a.get("draw_without_graphics_card").and_then(Value::as_bool) { self.set_software(on); }
        self.save_settings();
        Ok(self.remote_settings())
    }

    pub(crate) fn remote_extension(&mut self, a: &Value) -> Result<Value, String> {
        let id = arg(a, "id")?.to_string();
        let info = self.ext.host.infos().into_iter().find(|i| i.manifest.id == id).map(|i| i.bundled).ok_or_else(|| tr_args("there is no extension «{id}»", &[("id", &id)]))?;
        let action = arg(a, "action")?;
        if crate::ext::bundled::always_on(&id) { return Err(tr("this extension is part of Ced and stays on").into()); }
        match action {
            "on" | "off" => { self.ext_turn(&id, action == "on"); if self.ext.bad { return Err(self.ext.msg.clone()); } Ok(Value::String(format!("{action}: {id}"))) }
            "remove" if info => Err(tr("a built-in extension can only be turned off").into()),
            "remove" => {
                if self.modal.is_some() { return Err(tr("the user has a dialog open").into()); }
                self.modal = Some(Modal::Confirm { msg: tr_args("Remove the extension «{id}»?", &[("id", &id)]), ok: tr("Remove").into(), danger: true, action: ConfirmAction::RemoveExt(id) });
                Ok(Value::String("Ced is asking the user to confirm".into()))
            }
            _ => Err(tr_args("unknown operation: {name}", &[("name", &action)])),
        }
    }

    pub(crate) fn remote_window(&mut self, a: &Value) -> Result<Value, String> {
        let action = arg(a, "action")?;
        match action {
            "minimize" => self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            "maximize" => self.ctx.send_viewport_cmd(ViewportCommand::Maximized(true)),
            "restore" => { crate::fullscreen::set(&self.ctx, false); self.ctx.send_viewport_cmd(ViewportCommand::Minimized(false)); self.ctx.send_viewport_cmd(ViewportCommand::Maximized(false)); }
            "fullscreen" => crate::fullscreen::set(&self.ctx, true),
            _ if self.modal.is_some() => return Err(tr("the user has a dialog open").into()),
            "settings" => self.modal = Some(Modal::Settings),
            "update" => { if !matches!(self.update, Step::Found(_)) { return Err(tr("there is no update to install").into()); } self.update_now(); }
            "restart" => { if !matches!(self.update, Step::Ready(_)) { return Err(tr("there is no update to install").into()); } self.modal = Some(Modal::Restart); }
            _ => return Err(tr_args("unknown operation: {name}", &[("name", &action)])),
        }
        Ok(Value::String(format!("done: {action}")))
    }

    /// Põe um terminal ao lado de outro.
    pub(crate) fn remote_term_move(&mut self, a: &Value) -> Result<Value, String> {
        let n = |k: &str| a.get(k).and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok()).ok_or_else(|| tr_args("missing: {name}", &[("name", &k)]));
        let (id, other) = (n("id")?, n("next_to")?);
        let (dir, before) = match arg(a, "side")? { "left" => (SplitDir::Right, true), "right" => (SplitDir::Right, false), "above" => (SplitDir::Down, true), "below" => (SplitDir::Down, false), s => return Err(tr_args("unknown operation: {name}", &[("name", &s)])) };
        if !self.layout.move_pane(id, other, dir, before) { return Err(tr_args("there is no terminal {id}", &[("id", &format!("{id} / {other}"))])); }
        Ok(self.remote_terminals())
    }
}
