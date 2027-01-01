//! Extensões que já vêm dentro do Ced (código em `extensions/<id>/`, embutido no binário).
//! Elas também têm permissões declaradas e verificadas, como as instaladas pelo usuário.

use std::collections::HashMap;

pub struct Bundled { pub id: &'static str, pub manifest: &'static str, pub code: &'static str, pub icon: &'static str, /** Outros desenhos que o `extension.json` cita. */ pub files: &'static [(&'static str, &'static str)] }

impl Bundled {
    /// A versão da pasta de desenvolvimento, só se pedir as mesmas permissões da que veio no Ced (`own`).
    pub fn from_dir(&self, dir: &std::path::Path, own: &super::manifest::Manifest) -> Option<(super::manifest::Manifest, String, HashMap<String, String>)> {
        let p = super::install::package_from_dir(&dir.join(self.id)).ok()?;
        if p.manifest.id != own.id || p.manifest.permissions.key() != own.permissions.key() { return None; }
        let read = |name: &str| p.files.iter().find(|f| f.0 == name).map(|f| f.1.clone());
        // só temas ou ícones: não há código
        let code = if p.manifest.main.is_empty() { String::new() } else { read(&p.manifest.main)? };
        let mut assets = self.assets();
        assets.extend(p.files.iter().filter(|f| f.0.ends_with(".svg")).cloned());
        Some((p.manifest, code, assets))
    }

    /// Os desenhos que vieram no Ced.
    pub fn assets(&self) -> HashMap<String, String> {
        self.files.iter().chain([&("icon.svg", self.icon)]).map(|(n, s)| (n.to_string(), s.to_string())).collect()
    }
}

/// A que gerencia as outras: não pode ser desligada, e a tela dela é desenhada pelo próprio Ced.
/// Assim nenhuma extensão ganha o poder de instalar ou remover outras.
pub const MANAGER: &str = "extensions";

/// Fazem parte do editor: não têm botão de desligar.
pub fn always_on(id: &str) -> bool { id == MANAGER || id == "icons" }

pub static EXTENSIONS: &[Bundled] = &[
    Bundled { id: "git", manifest: include_str!("../../extensions/git/extension.json"), code: concat!(include_str!("../../extensions/git/diff.ts"), "\n", include_str!("../../extensions/git/index.ts")), icon: include_str!("../../extensions/git/icon.svg"), files: &[] },
    Bundled { id: "docker", manifest: include_str!("../../extensions/docker/extension.json"), code: include_str!("../../extensions/docker/index.ts"), icon: include_str!("../../extensions/docker/icon.svg"), files: &[] },
    Bundled { id: "agents", manifest: include_str!("../../extensions/agents/extension.json"), code: include_str!("../../extensions/agents/index.ts"), icon: include_str!("../../extensions/agents/icon.svg"), files: &[] },
    Bundled { id: "machine", manifest: include_str!("../../extensions/machine/extension.json"), code: include_str!("../../extensions/machine/index.ts"), icon: include_str!("../../extensions/machine/icon.svg"), files: &[] },
    Bundled { id: "carbon", manifest: include_str!("../../extensions/carbon/extension.json"), code: "", icon: include_str!("../../extensions/carbon/icon.svg"), files: &[] },
    Bundled { id: "icons", manifest: include_str!("../../extensions/icons/extension.json"), code: "", icon: include_str!("../../extensions/icons/icon.svg"), files: &[
        ("c.svg", include_str!("../../extensions/icons/c.svg")),
        ("cpp.svg", include_str!("../../extensions/icons/cpp.svg")),
        ("rust.svg", include_str!("../../extensions/icons/rust.svg")),
        ("zig.svg", include_str!("../../extensions/icons/zig.svg")),
        ("python.svg", include_str!("../../extensions/icons/python.svg")),
        ("java.svg", include_str!("../../extensions/icons/java.svg")),
        ("go.svg", include_str!("../../extensions/icons/go.svg")),
        ("typescript.svg", include_str!("../../extensions/icons/typescript.svg")),
        ("javascript.svg", include_str!("../../extensions/icons/javascript.svg")),
        ("react.svg", include_str!("../../extensions/icons/react.svg")),
        ("html.svg", include_str!("../../extensions/icons/html.svg")),
        ("css.svg", include_str!("../../extensions/icons/css.svg")),
    ] },
    Bundled { id: MANAGER, manifest: include_str!("../../extensions/extensions/extension.json"), code: include_str!("../../extensions/extensions/index.ts"), icon: include_str!("../../extensions/extensions/icon.svg"), files: &[] },
];

/// Tipos da API, para o autor de extensões (`ced --write-types`).
pub const TYPES: &str = include_str!("../../extensions/ced.d.ts");
