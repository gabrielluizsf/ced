//! Só faz algo ao compilar para Windows: põe no `ced.exe` o ícone, o nome do desenvolvedor e a versão, e aumenta a pilha.
#[path = "build/winres.rs"]
mod winres;

fn main() {
    for f in ["build.rs", "build/winres.rs", "assets/ced.ico"] { println!("cargo:rerun-if-changed={f}"); }
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    // a tela é desenhada em funções dentro de funções, e o 1 MB do Windows não basta: o mesmo que o Linux dá
    if var("CARGO_CFG_TARGET_OS") == "windows" {
        let msvc = var("CARGO_CFG_TARGET_ENV") == "msvc";
        println!("cargo:rustc-link-arg-bins={}", if msvc { "/STACK:8388608" } else { "-Wl,--stack,8388608" });
    }
    // só o ligador da Microsoft aceita o .res direto
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" { return; }
    let ico = std::fs::read("assets/ced.ico").expect("assets/ced.ico");
    let info = winres::Info { author: &var("CARGO_PKG_AUTHORS"), version: &var("CARGO_PKG_VERSION") };
    let out = std::path::Path::new(&var("OUT_DIR")).join("ced.res");
    std::fs::write(&out, winres::res_file(&info, &ico).expect("version info")).expect("ced.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
