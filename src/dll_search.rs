//! No Windows, tira a pasta atual e o PATH da busca de DLLs. O terminal pede a `conpty.dll` só pelo
//! nome: sem isto, um projeto baixado com uma `conpty.dll` falsa teria o código dela executado.
//! Vale só para este processo: os programas abertos no terminal continuam com a busca normal.
#![cfg(windows)]

/// Pasta do programa, System32 e as pastas adicionadas de propósito.
const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x1000;

#[link(name = "kernel32")]
extern "system" { fn SetDefaultDllDirectories(flags: u32) -> i32; }

/// Chame antes de qualquer outra coisa: depois de carregada, uma DLL falsa já executou.
pub fn harden() -> bool { unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) != 0 } }

#[cfg(test)]
mod tests {
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;

    const CHILD: &str = "CED_TEST_DLL_CHILD";

    #[link(name = "kernel32")]
    extern "system" { fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void; }

    fn loads(name: &str) -> bool {
        let wide: Vec<u16> = std::ffi::OsStr::new(name).encode_wide().chain(Some(0)).collect();
        !unsafe { LoadLibraryW(wide.as_ptr()) }.is_null()
    }

    /// A busca de DLLs e a pasta atual são do processo inteiro: a prova roda num processo filho.
    #[test]
    fn a_dll_in_the_open_folder_is_never_loaded() {
        if std::env::var_os(CHILD).is_some() {
            assert!(loads("ced-before.dll"), "sem a proteção, a DLL da pasta atual é aceita");
            assert!(super::harden());
            assert!(!loads("ced-folder.dll"), "DLL da pasta atual");
            assert!(!loads("ced-path.dll"), "DLL de uma pasta do PATH");
            assert!(loads("version.dll"), "as do sistema continuam funcionando");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ced-dll-{}", std::process::id()));
        let on_path = dir.join("path");
        std::fs::create_dir_all(&on_path).unwrap();
        let real = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("version.dll");
        for to in [dir.join("ced-before.dll"), dir.join("ced-folder.dll"), on_path.join("ced-path.dll")] {
            std::fs::copy(&real, to).unwrap();
        }
        let old = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::join_paths(std::iter::once(on_path).chain(std::env::split_paths(&old))).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "dll_search::tests::a_dll_in_the_open_folder_is_never_loaded", "--nocapture"])
            .env(CHILD, "1").env("PATH", path).current_dir(&dir).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }
}
