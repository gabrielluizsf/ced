//! Decide qual executável roda o servidor de uma linguagem e com que ambiente.
use crate::lang::{self, Lang, LangId};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Launch { pub program: PathBuf, pub args: Vec<String>, pub env: Vec<(&'static str, OsString)>, pub options: serde_json::Value }

#[derive(Debug, PartialEq)]
pub enum Miss { NotFound, OldJava { found: u32, need: u32 } }

/// `bad`: executáveis que já morreram sem iniciar (ex.: o atalho do rustup sem o componente).
pub fn resolve(l: &Lang, dirs: Vec<PathBuf>, bad: &HashSet<PathBuf>) -> Result<Launch, Miss> {
    let program = crate::toolpath::candidates(lang::lsp_program(l), &dirs).into_iter().find(|p| !bad.contains(p)).ok_or(Miss::NotFound)?;
    let args = l.lsp_cmd.split_whitespace().skip(1).map(str::to_string).collect();
    let mut path = dirs.clone();
    let mut env = Vec::new();
    let options = match l.id {
        // permite abrir as classes do JDK e de bibliotecas (URIs jdt://)
        LangId::Java => serde_json::json!({"extendedClientCapabilities": {"classFileContentsSupport": true}}),
        LangId::Ts | LangId::Js | LangId::Jsx => crate::lsp_typescript::options(&program, &dirs),
        _ => serde_json::Value::Null,
    };
    if l.id == LangId::Java {
        // o jdtls mais novo pede um Java mais novo que o mínimo histórico
        let need = crate::lsp_java::required(&program);
        if let Some(jdk) = crate::lsp_java::pick(&crate::lsp_java::homes(&dirs), need).map_err(|found| Miss::OldJava { found, need })? {
            path.insert(0, jdk.join("bin"));
            env.push(("JAVA_HOME", jdk.into_os_string()));
        }
    }
    // o servidor é muitas vezes um script (node, python) ou chama outras ferramentas (go, cargo)
    if let Ok(p) = std::env::join_paths(path) { env.push(("PATH", p)); }
    Ok(Launch { program, args, env, options })
}
