//! Extensões que já vêm dentro do Ced (código em `extensions/<id>/`, embutido no binário).
//! Elas também têm permissões declaradas e verificadas, como as instaladas pelo usuário.

pub struct Bundled { pub id: &'static str, pub manifest: &'static str, pub code: &'static str, pub icon: &'static str }

pub static EXTENSIONS: &[Bundled] = &[
    Bundled { id: "git", manifest: include_str!("../../extensions/git/extension.json"), code: include_str!("../../extensions/git/index.ts"), icon: include_str!("../../extensions/git/icon.svg") },
    Bundled { id: "docker", manifest: include_str!("../../extensions/docker/extension.json"), code: include_str!("../../extensions/docker/index.ts"), icon: include_str!("../../extensions/docker/icon.svg") },
    Bundled { id: "agents", manifest: include_str!("../../extensions/agents/extension.json"), code: include_str!("../../extensions/agents/index.ts"), icon: include_str!("../../extensions/agents/icon.svg") },
];

/// Tipos da API, para o autor de extensões (`ced --write-types`).
pub const TYPES: &str = include_str!("../../extensions/ced.d.ts");
