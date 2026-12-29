use std::fs::File;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Verdadeiro para executáveis com cabeçalho de binário (ELF, Mach-O, PE). Dá o ícone orb aos binários gerados.
pub fn is_binary(path: &Path) -> bool {
    let Ok(md) = std::fs::metadata(path) else { return false };
    if !md.is_file() { return false; }
    #[cfg(unix)]
    if md.permissions().mode() & 0o111 == 0 { return false; }
    #[cfg(windows)]
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("dll")) { return false; }
    let mut h = [0u8; 4];
    let Ok(mut f) = File::open(path) else { return false };
    if f.read_exact(&mut h).is_err() { return false; }
    h == *b"\x7fELF"
        || h == [0xcf, 0xfa, 0xed, 0xfe] || h == [0xfe, 0xed, 0xfa, 0xcf]
        || h == [0xce, 0xfa, 0xed, 0xfe] || h == [0xfe, 0xed, 0xfa, 0xce]
        || (h[0] == b'M' && h[1] == b'Z')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::io::Write;

    #[cfg(unix)]
    fn mk(name: &str, bytes: &[u8], mode: u32) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("ced-bin-{}-{}", name, std::process::id()));
        File::create(&p).unwrap().write_all(bytes).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
        let _ = mode;
        p
    }

    #[cfg(unix)]
    #[test]
    fn detects_headers() {
        let elf = mk("elf", b"\x7fELF....", 0o755);
        let mz = mk("mz", b"MZ\x90\x00", 0o755);
        let mach = mk("mach", &[0xcf, 0xfa, 0xed, 0xfe, 0], 0o755);
        let txt = mk("txt", b"#!/bin/sh\necho", 0o755);
        let noexec = mk("noexec", b"\x7fELF....", 0o644);
        let short = mk("short", b"ab", 0o755);
        assert!(is_binary(&elf) && is_binary(&mz) && is_binary(&mach));
        assert!(!is_binary(&txt) && !is_binary(&noexec) && !is_binary(&short));
        assert!(!is_binary(Path::new("/nao/existe")));
        assert!(!is_binary(&std::env::temp_dir()));
        for p in [elf, mz, mach, txt, noexec, short] { let _ = std::fs::remove_file(p); }
    }

    #[cfg(windows)]
    #[test]
    fn detects_pe_by_extension_and_header() {
        let exe = std::env::temp_dir().join(format!("ced-bin-{}.exe", std::process::id()));
        std::fs::write(&exe, b"MZ\x90\x00").unwrap();
        let txt = std::env::temp_dir().join(format!("ced-bin-{}.txt", std::process::id()));
        std::fs::write(&txt, b"MZ\x90\x00").unwrap();
        assert!(is_binary(&exe));
        assert!(!is_binary(&txt));
    }
}
