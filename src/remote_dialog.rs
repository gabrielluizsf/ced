//! As perguntas do Ced vistas por um agente. Ler, sempre; responder, só se o usuário liberou nos Ajustes.
//! As permissões de uma extensão nova são sempre do usuário.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::remote::arg;
use serde_json::{json, Value};

impl App {
    /// A pergunta na tela e as respostas possíveis.
    pub(crate) fn remote_dialog(&self) -> Option<(String, Vec<&'static str>)> {
        const YES_NO: [&str; 2] = ["confirm", "cancel"];
        if self.ext.review.is_some() { return Some((tr("Permissions of a new extension").into(), vec![])); }
        if let Some((_, e)) = &self.ext.confirm { return Some((e.confirm.clone().unwrap_or_default(), YES_NO.to_vec())); }
        Some(match self.modal.as_ref()? {
            Modal::Confirm { msg, .. } => (msg.clone(), YES_NO.to_vec()),
            Modal::Prompt { title, .. } => (title.clone(), YES_NO.to_vec()),
            Modal::Restart => (tr("Ced was updated").into(), YES_NO.to_vec()),
            Modal::HtmlRun(p) => (tr_args("How should {name} be opened?", &[("name", &crate::platform::file_name(p))]), vec!["browser", "server", "cancel"]),
            Modal::Error(m) => (m.clone(), vec!["cancel"]),
            Modal::Targets(_) => (tr("Definitions").into(), vec!["cancel"]),
            Modal::Pick(s) => (if s.files { tr("Open file") } else { tr("Open folder") }.into(), vec!["cancel"]),
            Modal::Settings => (tr("Settings").into(), vec!["cancel"]),
            Modal::Ext(k) => (k.clone(), vec!["cancel"]),
        })
    }

    pub(crate) fn remote_answer(&mut self, a: &Value) -> Result<Value, String> {
        if !self.s.ai_answers { return Err(tr("the user answers Ced's questions; they can allow agents to do it in Settings").into()); }
        let (asked, choices) = self.remote_dialog().ok_or_else(|| tr("there is no question on the screen").to_string())?;
        // a pergunta pode ter mudado desde que o agente leu
        if arg(a, "question")? != asked { return Err(tr("the question on the screen is another one: read it again").into()); }
        let choice = arg(a, "choice")?;
        if !choices.contains(&choice) { return Err(tr("only the user can answer this, or this answer does not exist").into()); }
        let yes = choice != "cancel";
        if let Some((key, ev)) = self.ext.confirm.take() {
            if yes { self.ext_confirmed(&key, &ev); }
            return Ok(json!("done"));
        }
        // sem o texto, a janela de nome continua aberta
        let name = if yes && matches!(self.modal, Some(Modal::Prompt { .. })) { arg(a, "text")?.to_string() } else { String::new() };
        match self.modal.take() {
            Some(Modal::Confirm { action, .. }) if yes => self.confirm_ok(action),
            Some(Modal::Prompt { kind, .. }) if yes => {
                if matches!(kind, PromptKind::Rename(_)) && name.contains(['/', '\\']) { return Err(tr("The name cannot contain / or \\").into()); }
                self.finish_prompt(kind, name);
            }
            Some(Modal::Restart) if yes => self.restart_now(),
            Some(Modal::HtmlRun(p)) if yes => self.html_run(&p, choice == "server"),
            Some(Modal::Ext(_)) => { self.ext.host.close_panel(); self.ext_pump(); }
            _ => {}
        }
        Ok(json!("done"))
    }
}
