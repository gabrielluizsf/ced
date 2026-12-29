//! A extensão de idiomas não vem no Ced: estes testes a leem da pasta em `CED_IDIOMAS_DIR`.

use super::*;

pub const WHY: &str = "defina CED_IDIOMAS_DIR com a pasta da extensão de idiomas e rode com --ignored";

/// Carrega a extensão como o Ced carrega uma instalada pelo usuário.
pub fn idiomas_host() -> ExtHost {
    let dir = PathBuf::from(std::env::var_os("CED_IDIOMAS_DIR").expect(WHY));
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
    let mut h = ExtHost::new();
    h.add(manifest::parse(&read("extension.json")).unwrap(), &read("index.ts"), HashMap::new(), false, None, None);
    assert_eq!(h.infos()[0].state, State::Active, "{:?}", h.infos()[0].state);
    h
}

#[test]
#[ignore = "precisa de CED_IDIOMAS_DIR (a extensão de idiomas fica fora do Ced)"]
fn extension_installs_and_switches_to_portuguese() {
    let dir = PathBuf::from(std::env::var_os("CED_IDIOMAS_DIR").expect(WHY));
    let files: Vec<(PathBuf, u64)> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| (e.path(), e.metadata().unwrap().len())).collect();
    assert!(files.iter().all(|(p, len)| p.is_file() && *len <= 1 << 20) && files.iter().map(|f| f.1).sum::<u64>() <= 5 << 20, "{files:?}");
    let mut h = idiomas_host();
    h.set_language("pt");
    assert_eq!((h.langs.borrow().current(), crate::i18n::tr("Open folder"), h.panels()[0].title.as_str()), ("pt", "Abrir pasta", "Idioma"));
    assert!(h.langs.borrow().words().entries.len() >= 400);
    h.clear();
    assert_eq!((h.langs.borrow().current(), crate::i18n::tr("Open folder")), ("en", "Open folder"), "sem a extensão volta o inglês");
}
