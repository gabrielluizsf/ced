//! Agentes na árvore de arquivos. Só dentro do projeto aberto; mover e apagar perguntam ao usuário, como na árvore.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::platform::{dir_name, file_name, is_within};
use crate::remote::arg;
use serde_json::Value;
use std::path::Path;

impl App {
    /// Um item de dentro do projeto (nunca a própria pasta do projeto).
    fn project_path(&self, p: &str) -> Result<String, String> {
        let root = self.root.as_deref().ok_or_else(|| tr("Open a folder first").to_string())?;
        let path = self.full_path(p);
        // um atalho dentro do projeto pode levar para fora: vale a pasta de verdade
        let real = |p: &str| std::fs::canonicalize(p).ok();
        let inside = matches!((real(&dir_name(&path)), real(root)), (Some(d), Some(r)) if d.starts_with(&r));
        if path == root || !is_within(&path, root) || !inside { return Err(tr("only what is inside the open folder can be changed").into()); }
        Ok(path)
    }

    pub(crate) fn remote_file(&mut self, a: &Value) -> Result<Value, String> {
        let path = self.project_path(arg(a, "path")?)?;
        let done = |s: String| Ok(Value::String(s));
        let action = arg(a, "action")?;
        if !matches!(action, "create" | "create_folder") && Path::new(&path).symlink_metadata().is_err() { return Err(tr_args("File not found: {file}", &[("file", &path)])); }
        if matches!(action, "move" | "delete") && self.modal.is_some() { return Err(tr("the user has a dialog open").into()); }
        match action {
            "create" | "create_folder" => {
                let (p, dir) = (Path::new(&path), dir_name(&path));
                if action == "create" { crate::fsops::create_file(p) } else { crate::fsops::create_dir(p) }.map_err(|e| e.to_string())?;
                self.refresh_tree();
                self.expanded.insert(dir);
                if action == "create" { self.open_doc(&path); }
                done(format!("created: {path}"))
            }
            "rename" => {
                let name = arg(a, "to")?.trim();
                if name.contains(['/', '\\']) || matches!(name, "." | "..") { return Err(tr("The name cannot contain / or \\").into()); }
                let to = Path::new(&dir_name(&path)).join(name).to_string_lossy().into_owned();
                crate::fsops::rename(Path::new(&path), Path::new(&to)).map_err(|e| e.to_string())?;
                self.path_moved(&path, &to);
                done(format!("renamed: {to}"))
            }
            "move" => {
                let to = self.full_path(arg(a, "to")?);
                if !Path::new(&to).is_dir() || (Some(&to) != self.root.as_ref() && self.project_path(&format!("{to}/x")).is_err()) { return Err(tr("move to a folder that exists inside the open folder").into()); }
                self.ask_move(vec![path], to, false);
                if self.modal.is_none() { return Err(tr("it is already there, or the folder is inside it").into()); }
                done("Ced is asking the user to confirm".into())
            }
            "delete" => {
                self.modal = Some(Modal::Confirm { msg: tr_args("Delete '{name}' permanently?", &[("name", &file_name(&path))]), ok: tr("Delete").into(), danger: true, action: ConfirmAction::Delete(path) });
                done("Ced is asking the user to confirm".into())
            }
            "show" => {
                let root = self.root.clone().unwrap_or_default();
                let mut dir = dir_name(&path);
                while is_within(&dir, &root) { self.expanded.insert(dir.clone()); if dir == root { break; } dir = dir_name(&dir); }
                self.tree_sel = Some(path.clone());
                done(format!("shown in the tree: {path}"))
            }
            _ => Err(tr_args("unknown operation: {name}", &[("name", &action)])),
        }
    }
}
