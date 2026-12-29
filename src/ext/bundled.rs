//! Extensões que já vêm dentro do Ced (código em `extensions/<id>/`, embutido no binário).
//! Elas também têm permissões declaradas e verificadas, como as instaladas pelo usuário.

pub struct Bundled { pub id: &'static str, pub manifest: &'static str, pub code: &'static str, pub icon: &'static str }

/// A que gerencia as outras: não pode ser desligada, e a tela dela é desenhada pelo próprio Ced.
/// Assim nenhuma extensão ganha o poder de instalar ou remover outras.
pub const MANAGER: &str = "extensions";

pub static EXTENSIONS: &[Bundled] = &[
    Bundled { id: "git", manifest: include_str!("../../extensions/git/extension.json"), code: include_str!("../../extensions/git/index.ts"), icon: include_str!("../../extensions/git/icon.svg") },
    Bundled { id: "docker", manifest: include_str!("../../extensions/docker/extension.json"), code: include_str!("../../extensions/docker/index.ts"), icon: include_str!("../../extensions/docker/icon.svg") },
    Bundled { id: "agents", manifest: include_str!("../../extensions/agents/extension.json"), code: include_str!("../../extensions/agents/index.ts"), icon: include_str!("../../extensions/agents/icon.svg") },
    Bundled { id: MANAGER, manifest: include_str!("../../extensions/extensions/extension.json"), code: include_str!("../../extensions/extensions/index.ts"), icon: include_str!("../../extensions/extensions/icon.svg") },
];

/// Tipos da API, para o autor de extensões (`ced --write-types`).
pub const TYPES: &str = include_str!("../../extensions/ced.d.ts");
