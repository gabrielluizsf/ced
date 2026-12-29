//! Operações de arquivo. Toda a E/S de arquivos do editor passa pelo crate `rfs_br` 1.2
//! (https://crates.io/crates/rfs_br), com escrita atômica ao salvar; só o rename — que o crate não oferece — usa `std::fs`.
use rfs_br::file_system::{FileSystem, LocalFileSystem};
use crate::encoding::{self, TextEnc};
use std::fs;
use std::io;
use std::path::Path;

fn s(p: &Path) -> String { p.to_string_lossy().into_owned() }

/// Escrita normal (padrão do rfs_br): grava direto no arquivo.
fn plain() -> LocalFileSystem { LocalFileSystem::new() }

/// Escrita atômica (rfs_br >= 1.1; no 1.2 preserva permissões e arquivos novos seguem o umask): grava num temporário `.rfs-tmp-*` ao lado e troca por `rename`.
fn atomic() -> LocalFileSystem { LocalFileSystem::new().with_atomic(true) }

/// Prefixo dos temporários do rfs_br no modo atômico.
pub const TEMP_PREFIX: &str = ".rfs-tmp-";

/// É um temporário do salvar atômico? (para não tratar como mudança do projeto)
pub fn is_temp_path(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(TEMP_PREFIX))
}

fn exists_err(p: &Path) -> io::Result<()> {
    if fs::symlink_metadata(p).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, crate::i18n::tr_args("'{path}' already exists", &[("path", &p.display())])));
    }
    Ok(())
}

/// Cria as pastas que faltarem (não falha se já existirem).
pub fn ensure_dir(path: &Path) -> io::Result<()> { plain().create_dir(&s(path)) }

/// Cria um arquivo vazio (e as pastas que faltarem). Falha se já existir.
pub fn create_file(path: &Path) -> io::Result<()> {
    exists_err(path)?;
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() { ensure_dir(dir)?; }
    }
    plain().create_file(&s(path), b"")
}

pub fn create_dir(path: &Path) -> io::Result<()> {
    exists_err(path)?;
    plain().create_dir(&s(path))
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    exists_err(to)?;
    fs::rename(from, to)
}

/// Apaga arquivo ou pasta (recursivo). Links simbólicos para pastas são removidos sem seguir o destino.
pub fn remove_all(path: &Path) -> io::Result<()> {
    let md = fs::symlink_metadata(path)?;
    if md.is_dir() { plain().delete_dir(&s(path)) } else { plain().delete_file(&s(path)) }
}

/// Lê um arquivo em qualquer codificação.
pub fn read_any(path: &Path) -> io::Result<(String, TextEnc)> { fs::read(path).map(encoding::decode) }

/// Abre para ler em pedaços, a partir de `offset`.
pub fn reader_from(path: &str, offset: u64) -> io::Result<fs::File> {
    use io::Seek;
    let mut f = fs::File::open(path)?;
    f.seek(io::SeekFrom::Start(offset))?;
    Ok(f)
}

/// Lê só um trecho: no máximo `len` bytes a partir de `offset` (menos, se o arquivo acabar antes).
pub fn read_range(path: &str, offset: u64, len: u64) -> io::Result<Vec<u8>> {
    use io::Read;
    let mut out = Vec::new();
    reader_from(path, offset)?.take(len).read_to_end(&mut out)?;
    Ok(out)
}

/// Lê um arquivo de texto UTF-8.
pub fn read_text(path: &Path) -> io::Result<String> { plain().read_file(&s(path)) }

/// Grava (substituindo o conteúdo).
///
/// * Arquivo que já existe: **escrita atômica** — um salvar interrompido ou com erro nunca trunca nem corrompe o arquivo.
///   Links simbólicos são resolvidos antes (o `rename` por cima de um link trocaria o link, não o destino) e
///   arquivos somente leitura são recusados (o `rename` os sobrescreveria mesmo assim).
/// * Arquivo novo: escrita normal, para manter as permissões padrão (o modo atômico cria com 0600).
///
/// Obs.: o `write_file` do rfs_br *acrescenta*; por isso aqui se usa `create_file`, que substitui.
pub fn write_text(path: &Path, text: &str) -> io::Result<()> { write_bytes(path, text.as_bytes(), false) }

pub fn is_readonly(path: &Path) -> bool { fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().readonly()) }

/// O rfs_br recusa arquivo somente leitura (e no Windows o `rename` também): libera para o dono, grava e volta a proteger.
fn replace_readonly(real: &Path, data: &[u8]) -> io::Result<()> {
    let old = fs::metadata(real)?.permissions();
    let mut free = old.clone();
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; free.set_mode(old.mode() | 0o200); }
    #[cfg(not(unix))]
    free.set_readonly(false);
    fs::set_permissions(real, free)?;
    let r = atomic().create_file(&s(real), data);
    fs::set_permissions(real, old).and(r)
}

/// Como `write_text`, para bytes. `force`: grava também em arquivo somente leitura (que continua somente leitura).
pub fn write_bytes(path: &Path, data: &[u8], force: bool) -> io::Result<()> {
    match fs::metadata(path) {
        Ok(md) => {
            if md.is_dir() { return Err(io::Error::other(crate::i18n::tr_args("'{path}' is a folder", &[("path", &path.display())]))); }
            if md.permissions().readonly() {
                if force { return replace_readonly(&fs::canonicalize(path)?, data); }
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, crate::i18n::tr_args("'{path}' is read-only", &[("path", &path.display())])));
            }
            let real = fs::canonicalize(path)?;
            atomic().create_file(&s(&real), data)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => plain().create_file(&s(path), data),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ced-fsops-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn force_writes_readonly_and_keeps_it_readonly() {
        let d = tmp("force");
        let f = d.join("ro.txt");
        fs::write(&f, "antigo").unwrap();
        let mut p = fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&f, p).unwrap();
        assert!(is_readonly(&f) && write_bytes(&f, b"x", false).is_err());
        write_bytes(&f, b"novo", true).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"novo");
        assert!(is_readonly(&f));
        #[cfg(windows)]
        { let mut p = fs::metadata(&f).unwrap().permissions(); p.set_readonly(false); fs::set_permissions(&f, p).unwrap(); }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn create_file_and_dir() {
        let d = tmp("create");
        let f = d.join("a/b/novo.txt");
        create_file(&f).unwrap();
        assert!(f.is_file());
        assert_eq!(fs::read(&f).unwrap().len(), 0);
        assert!(create_file(&f).is_err(), "não sobrescreve");
        let sub = d.join("x/y");
        create_dir(&sub).unwrap();
        assert!(sub.is_dir());
        assert!(create_dir(&sub).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn rename_refuses_existing() {
        let d = tmp("rename");
        create_file(&d.join("a")).unwrap();
        create_file(&d.join("b")).unwrap();
        assert!(rename(&d.join("a"), &d.join("b")).is_err());
        rename(&d.join("a"), &d.join("c")).unwrap();
        assert!(d.join("c").exists() && !d.join("a").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn remove_all_tree_and_symlink() {
        let d = tmp("rm");
        create_file(&d.join("t/u/v.txt")).unwrap();
        let alvo = tmp("rm-alvo");
        create_file(&alvo.join("keep.txt")).unwrap();
        std::os::unix::fs::symlink(&alvo, d.join("t/link")).unwrap();
        remove_all(&d.join("t")).unwrap();
        assert!(!d.join("t").exists());
        assert!(alvo.join("keep.txt").exists(), "não segue o link");
        assert!(remove_all(&d.join("t")).is_err());
        fs::remove_dir_all(&d).unwrap();
        fs::remove_dir_all(&alvo).unwrap();
    }

    fn temps_in(d: &Path) -> usize {
        fs::read_dir(d).unwrap().flatten().filter(|e| is_temp_path(&e.path())).count()
    }

    #[test]
    fn save_is_atomic_and_leaves_no_temp_files() {
        let d = tmp("atomic");
        let f = d.join("a.txt");
        write_text(&f, "v1").unwrap();
        for i in 2..=20 { write_text(&f, &format!("versão {i}")).unwrap(); }
        assert_eq!(read_text(&f).unwrap(), "versão 20");
        assert_eq!(temps_in(&d), 0, "nenhum .rfs-tmp-* sobra");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn failed_save_keeps_the_original_and_leaves_no_temp() {
        let d = tmp("fail");
        let f = d.join("a.txt");
        write_text(&f, "original").unwrap();
        // destino é uma pasta: o salvar tem de falhar sem tocar em nada
        let sub = d.join("pasta");
        fs::create_dir_all(&sub).unwrap();
        assert!(write_text(&sub, "x").is_err());
        // pasta pai inexistente
        assert!(write_text(&d.join("nao/existe/b.txt"), "x").is_err());
        assert_eq!(read_text(&f).unwrap(), "original");
        assert_eq!(temps_in(&d), 0);
        fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn existing_permissions_are_kept_and_new_files_are_not_0600() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("perm");
        let f = d.join("run.sh");
        fs::write(&f, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
        write_text(&f, "#!/bin/sh\necho oi\n").unwrap();
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o755, "continua executável");
        let novo = d.join("novo.txt");
        write_text(&novo, "x").unwrap();
        let mode = fs::metadata(&novo).unwrap().permissions().mode() & 0o777;
        assert_ne!(mode, 0o600, "arquivo novo usa a permissão padrão (umask), não 0600");
        let vazio = d.join("vazio.txt");
        create_file(&vazio).unwrap();
        assert_ne!(fs::metadata(&vazio).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_followed_not_replaced() {
        let d = tmp("symlink");
        let real = d.join("real.txt");
        fs::write(&real, "antigo").unwrap();
        let link = d.join("link.txt");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_text(&link, "novo").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "o link continua sendo link");
        assert_eq!(fs::read_to_string(&real).unwrap(), "novo", "o destino foi atualizado");
        assert_eq!(temps_in(&d), 0);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn readonly_files_are_refused() {
        let d = tmp("ro");
        let f = d.join("ro.txt");
        fs::write(&f, "intocável").unwrap();
        let mut perm = fs::metadata(&f).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&f, perm.clone()).unwrap();
        let e = write_text(&f, "x").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read_to_string(&f).unwrap(), "intocável");
        #[allow(clippy::permissions_set_readonly_false)]
        { perm.set_readonly(false); }
        fs::set_permissions(&f, perm).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn temp_names_are_recognized() {
        assert!(is_temp_path(Path::new("/p/.rfs-tmp-0a1b2c")));
        assert!(!is_temp_path(Path::new("/p/main.rs")));
    }

    #[test]
    fn write_replaces_not_appends() {
        let d = tmp("write");
        let f = d.join("x.txt");
        write_text(&f, "primeiro conteúdo longo").unwrap();
        write_text(&f, "curto").unwrap();
        assert_eq!(read_text(&f).unwrap(), "curto");
        fs::remove_dir_all(&d).unwrap();
    }
}
