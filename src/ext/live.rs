//! Extensões ao vivo: o que mudou nos arquivos delas e o que pode entrar sem perguntar de novo.
//! Quem instalou de uma pasta deste computador edita lá: a cópia instalada acompanha, **desde que as
//! permissões sejam as mesmas que o usuário aceitou**. Se mudarem, ele decide outra vez.

use super::install::{commit, package_from_dir, Package};
use super::registry::Registry;
use super::ts;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 1024 * 1024;

/// Conteúdo resumido de cada arquivo que faz parte de uma extensão.
pub type Print = BTreeMap<PathBuf, u64>;

#[derive(Default)]
pub struct Synced {
    /// Pediu permissões diferentes: só com o aceite do usuário.
    pub ask: Vec<Package>,
    /// (extensão, erro): continua valendo a versão que funcionava.
    pub errors: Vec<(String, String)>,
}

/// Pasta deste computador de onde a extensão foi instalada.
fn local_source(reg: &Registry, id: &str) -> Option<PathBuf> { reg.get(id).map(|g| PathBuf::from(&g.source)).filter(|p| p.is_absolute()) }

fn dirs_in(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

fn id_of(dir: &Path) -> String { dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

fn dev_dirs(dev: Option<&Path>) -> Vec<PathBuf> { dev.map(|d| super::bundled::EXTENSIONS.iter().map(|b| d.join(b.id)).filter(|p| p.is_dir()).collect()).unwrap_or_default() }

/// Pastas para vigiar: as instaladas, as de origem e as das embutidas em desenvolvimento.
pub fn watched(ext_dir: &Path, reg: &Registry, dev: Option<&Path>) -> Vec<PathBuf> {
    let mut v = vec![ext_dir.to_path_buf()];
    for d in dirs_in(ext_dir) { v.extend(local_source(reg, &id_of(&d))); v.push(d); }
    v.extend(dev_dirs(dev));
    v.retain(|p| p.is_dir());
    v
}

/// O que está em uso agora: as instaladas e as embutidas em desenvolvimento.
pub fn print(ext_dir: &Path, dev: Option<&Path>) -> Print {
    let mut out = Print::new();
    for f in dirs_in(ext_dir).into_iter().chain(dev_dirs(dev)).flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()) {
        let p = f.path();
        if !p.extension().is_some_and(|e| ["ts", "js", "json", "svg"].iter().any(|k| e == *k)) || !f.file_type().is_ok_and(|t| t.is_file()) { continue; }
        let mut buf = Vec::new();
        if std::fs::File::open(&p).and_then(|f| f.take(MAX_FILE).read_to_end(&mut buf)).is_err() { continue; }
        let mut h = DefaultHasher::new();
        buf.hash(&mut h);
        out.insert(p, h.finish());
    }
    out
}

/// Erro de escrita no código do que mudou: quem está no meio de uma edição não perde a extensão aberta.
pub fn broken(old: &Print, new: &Print) -> Option<(String, String)> {
    new.iter().filter(|(p, h)| old.get(*p) != Some(h)).find_map(|(p, _)| {
        let name = p.file_name()?.to_string_lossy().into_owned();
        let e = if name == "extension.json" { super::manifest::parse(&std::fs::read_to_string(p).ok()?).err()? }
            else if name.ends_with(".ts") || name.ends_with(".js") { ts::transpile(&std::fs::read_to_string(p).ok()?, &name).err()? }
            else { return None };
        Some((id_of(p.parent()?), e))
    })
}

/// Data do arquivo mais novo entre `names`.
fn newest(dir: &Path, names: &[(String, String)]) -> i64 { names.iter().filter_map(|(n, _)| crate::agents::files::regular(&dir.join(n))).map(|(_, at)| at).max().unwrap_or(0) }

/// Leva as mudanças das pastas de origem para as cópias instaladas.
pub fn sync(ext_dir: &Path, reg: &mut Registry) -> Synced {
    let mut out = Synced::default();
    for dir in dirs_in(ext_dir) {
        let id = id_of(&dir);
        let Some(source) = local_source(reg, &id).filter(|s| s.is_dir()) else { continue };
        let pkg = match package_from_dir(&source) { Ok(p) if p.manifest.id == id => p, Ok(_) => continue, Err(e) => { out.errors.push((id, e)); continue } };
        if pkg.files.iter().all(|(n, text)| std::fs::read_to_string(dir.join(n)).is_ok_and(|t| t == *text)) { continue; }
        // a cópia instalada foi editada depois da origem: não apagar o trabalho de ninguém
        if newest(&source, &pkg.files) < newest(&dir, &pkg.files) { continue; }
        let code = pkg.files.iter().find(|(n, _)| *n == pkg.manifest.main).map_or("", |f| f.1.as_str());
        if let Err(e) = ts::transpile(code, &pkg.manifest.main) { out.errors.push((id, e)); continue; }
        if reg.get(&id).is_none_or(|g| g.perms != pkg.manifest.permissions.key()) { out.ask.push(pkg); continue; }
        if let Err(e) = commit(&pkg, reg, ext_dir) { out.errors.push((id, e.to_string())); }
    }
    out
}
