//! O typescript-language-server precisa de um `tsserver.js`, que o TypeScript 7 (port nativo) não traz mais.
//! Procura um TypeScript 5 para servir de reserva; o do projeto, se houver, continua valendo.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// `tsserver.js` de um prefixo do npm (`<prefixo>/lib/node_modules/typescript`), se for utilizável.
fn in_prefix(prefix: &Path) -> Option<PathBuf> {
    ["lib/node_modules", "node_modules"].iter().map(|m| prefix.join(m).join("typescript/lib/tsserver.js")).find(|p| p.is_file())
}

/// `initializationOptions` do typescript-language-server.
pub fn options(server: &Path, dirs: &[PathBuf]) -> Value {
    // com o servidor "só de sintaxe" o primeiro Ctrl+clique, antes de o projeto carregar, parava na linha do import
    let mut ts = json!({"useSyntaxServer": "never"});
    if let Some(p) = tsserver(server, dirs) { ts["fallbackPath"] = json!(p); }
    json!({"tsserver": ts})
}

/// Olha primeiro o prefixo onde o próprio servidor foi instalado, depois os das pastas de busca.
pub fn tsserver(server: &Path, dirs: &[PathBuf]) -> Option<PathBuf> {
    let home = crate::platform::home_dir();
    // o real fica em <prefixo>/lib/node_modules/typescript-language-server/lib/cli.mjs
    let own = server.canonicalize().ok().and_then(|p| p.ancestors().find(|a| a.join("lib/node_modules/typescript-language-server").is_dir() || a.join("node_modules/typescript-language-server").is_dir()).map(Path::to_path_buf));
    own.into_iter()
        .chain([home.join(".local/share/ced/lsp/typescript")])
        .chain(dirs.iter().filter_map(|d| d.parent().map(Path::to_path_buf)))
        .find_map(|p| in_prefix(&p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_typescript_without_tsserver() {
        let d = std::env::temp_dir().join(format!("ced-ts-{}", std::process::id()));
        let file = |p: PathBuf| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, "").unwrap(); p };
        // prefixo do servidor com TypeScript 7 (só tsc.js); outro prefixo com o 5
        file(d.join("a/lib/node_modules/typescript/lib/tsc.js"));
        let server = file(d.join("a/lib/node_modules/typescript-language-server/lib/cli.mjs"));
        let five = file(d.join("b/lib/node_modules/typescript/lib/tsserver.js"));
        let found = tsserver(&server, &[d.join("a/bin"), d.join("b/bin")]).unwrap();
        // um TypeScript instalado pelo Ced no usuário também serve
        assert!(found == five || found.starts_with(crate::platform::home_dir()), "{found:?}");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
