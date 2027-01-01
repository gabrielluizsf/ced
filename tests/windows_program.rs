//! O `ced.exe` tem que abrir num Windows recém-instalado, sem Rust, compilador nem pacotes da Microsoft.
#![cfg(windows)]

#[test]
fn the_program_needs_no_extra_library() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_ced")).unwrap().to_ascii_lowercase();
    // estas não vêm com o sistema: chegam junto de outros programas ou de um compilador
    for dll in ["vcruntime140", "msvcp140", "libgcc_s", "libstdc++", "libwinpthread"] {
        let name = format!("{dll}.dll");
        let found = exe.windows(dll.len()).enumerate().any(|(i, w)| w == dll.as_bytes() && exe[i..].iter().take(40).position(|b| *b == 0).is_some_and(|n| exe[i..i + n].ends_with(b".dll")));
        assert!(!found, "o ced.exe depende da {name}");
    }
}

/// Com a pilha de 1 MB que o Windows dá por padrão, o Ced fechava ao abrir.
#[test]
fn the_program_has_as_much_stack_as_on_linux() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_ced")).unwrap();
    let pe = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
    // SizeOfStackReserve, no cabeçalho de um programa de 64 bits
    let stack = u64::from_le_bytes(exe[pe + 96..pe + 104].try_into().unwrap());
    assert!(stack >= 8 << 20, "{} KB", stack >> 10);
}
