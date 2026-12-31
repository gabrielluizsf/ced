//! Mover para outro disco (pendrive, outra partição): ali o sistema não troca só o nome, é preciso copiar.
//! A cópia é feita numa pasta temporária nova ao lado do destino; o original só é apagado com ela completa.
use crate::fsops::{remove_all, rename, TEMP_PREFIX};
use std::fs;
use std::io;
use std::path::Path;

pub fn move_across(from: &Path, to: &Path) -> io::Result<()> {
    let (Some(dir), Some(name)) = (to.parent(), to.file_name()) else { return Err(io::ErrorKind::InvalidInput.into()) };
    let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let tmp = dir.join(format!("{TEMP_PREFIX}move-{}-{id}", std::process::id()));
    // falha se já existir: nunca escreve dentro de algo que outro programa preparou
    private_dir(&tmp)?;
    let done = copy_tree(from, &tmp.join(name)).and_then(|()| rename(&tmp.join(name), to));
    let _ = remove_all(&tmp);
    done?;
    remove_all(from).map_err(|e| io::Error::new(e.kind(), crate::i18n::tr_args("'{path}' was copied, but the original could not be deleted: {e}", &[("path", &from.display()), ("e", &e)])))
}

/// Só o dono entra: uma pasta privada não fica à vista de outras contas enquanto é copiada.
fn private_dir(p: &Path) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut b = fs::DirBuilder::new();
    #[cfg(unix)]
    { use std::os::unix::fs::DirBuilderExt; b.mode(0o700); }
    b.create(p)
}

/// Links são recriados, não seguidos. O que não é arquivo, pasta nem link (ex.: um soquete) interrompe a cópia.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let md = fs::symlink_metadata(from)?;
    if md.is_symlink() { return copy_link(from, to); }
    if md.is_dir() {
        fs::create_dir(to)?;
        for e in fs::read_dir(from)? { let e = e?; copy_tree(&e.path(), &to.join(e.file_name()))?; }
        return fs::set_permissions(to, md.permissions());
    }
    if !md.is_file() { return Err(io::Error::new(io::ErrorKind::Unsupported, crate::i18n::tr_args("'{path}' is not a file or a folder", &[("path", &from.display())]))); }
    fs::copy(from, to)?;
    // no disco de verdade antes de apagar o original
    if let Ok(f) = fs::File::open(to) { let _ = f.sync_all(); }
    Ok(())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> { std::os::unix::fs::symlink(fs::read_link(from)?, to) }
#[cfg(not(unix))]
fn copy_link(from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, crate::i18n::tr_args("'{path}' is a link and cannot go to another disk", &[("path", &from.display())])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ced-far-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("de/sub")).unwrap();
        fs::create_dir_all(d.join("para")).unwrap();
        fs::write(d.join("de/a.txt"), "a").unwrap();
        fs::write(d.join("de/sub/b.txt"), "b").unwrap();
        d
    }
    fn count(d: &Path) -> usize { fs::read_dir(d).unwrap().count() }

    #[test]
    fn a_whole_folder_moves_and_nothing_is_left_behind() {
        let d = tmp("ok");
        move_across(&d.join("de"), &d.join("para/de")).unwrap();
        assert!(!d.join("de").exists());
        assert_eq!(fs::read_to_string(d.join("para/de/sub/b.txt")).unwrap(), "b");
        assert_eq!(count(&d.join("para")), 1, "sem temporários");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn an_existing_name_keeps_both_sides_untouched() {
        let d = tmp("exists");
        fs::write(d.join("para/a.txt"), "outro").unwrap();
        assert!(move_across(&d.join("de/a.txt"), &d.join("para/a.txt")).is_err());
        assert_eq!((fs::read_to_string(d.join("de/a.txt")).unwrap(), fs::read_to_string(d.join("para/a.txt")).unwrap()), ("a".into(), "outro".into()));
        assert_eq!(count(&d.join("para")), 1);
        fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_private_folder_stays_private_during_and_after_the_copy() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("private");
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        private_dir(&d.join("t")).unwrap();
        assert_eq!(mode(&d.join("t")), 0o700);
        assert!(private_dir(&d.join("t")).is_err(), "não aceita uma que já existe");
        fs::set_permissions(d.join("de"), fs::Permissions::from_mode(0o700)).unwrap();
        move_across(&d.join("de"), &d.join("para/de")).unwrap();
        assert_eq!(mode(&d.join("para/de")), 0o700);
        fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "depende de permissões Unix para criar symlink e socket"]
    fn links_are_not_followed_and_a_failure_keeps_the_original() {
        let d = tmp("links");
        fs::write(d.join("segredo.txt"), "fica").unwrap();
        std::os::unix::fs::symlink(d.join("segredo.txt"), d.join("de/link")).unwrap();
        let sock = std::os::unix::net::UnixListener::bind(d.join("de/sub/s")).unwrap();
        assert!(move_across(&d.join("de"), &d.join("para/de")).is_err(), "um soquete não é copiado");
        assert!(d.join("de/a.txt").exists() && count(&d.join("para")) == 0);
        drop(sock);
        fs::remove_file(d.join("de/sub/s")).unwrap();
        move_across(&d.join("de"), &d.join("para/de")).unwrap();
        assert!(fs::symlink_metadata(d.join("para/de/link")).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(d.join("segredo.txt")).unwrap(), "fica");
        fs::remove_dir_all(d).unwrap();
    }
}
