//! O que o Windows mostra do `ced.exe`: nome do desenvolvedor, versão e ícone (montados em `build/winres.rs`).
use crate::winres::{res_file, Info};

fn has(data: &[u8], text: &str) -> bool {
    let w: Vec<u8> = text.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
    data.windows(w.len()).any(|p| p == w)
}

/// Percorre o arquivo como o ligador faz: (tipo, número, conteúdo).
fn entries(res: &[u8]) -> Vec<(u16, u16, &[u8])> {
    let (mut at, mut out) = (0, Vec::new());
    while at < res.len() {
        let n32 = |p: usize| u32::from_le_bytes(res[p..p + 4].try_into().unwrap()) as usize;
        let n16 = |p: usize| u16::from_le_bytes(res[p..p + 2].try_into().unwrap());
        let (size, header) = (n32(at), n32(at + 4));
        out.push((n16(at + 10), n16(at + 14), &res[at + header..at + header + size]));
        at = (at + header + size).next_multiple_of(4);
    }
    out
}

#[test]
fn the_exe_carries_the_developer_name_and_version() {
    assert_eq!(env!("CARGO_PKG_AUTHORS"), "gabrielluizsf");
    let ico = include_bytes!("../assets/ced.ico");
    let res = res_file(&Info { author: env!("CARGO_PKG_AUTHORS"), version: "1.2.3" }, ico).unwrap();
    let all = entries(&res);
    assert_eq!(all.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(), [(0, 0), (3, 1), (3, 2), (3, 3), (14, 1), (16, 1)]);
    assert!(all[1..4].iter().all(|e| e.2.starts_with(b"\x89PNG")));
    let v = all[5].2;
    assert_eq!(u16::from_le_bytes([v[0], v[1]]) as usize, v.len());
    for t in ["CompanyName", "gabrielluizsf", "ProductName", "Ced", "FileVersion", "1.2.3"] { assert!(has(v, t), "{t}"); }
}

#[test]
fn a_broken_icon_or_version_is_an_error() {
    let ico = include_bytes!("../assets/ced.ico");
    assert!(res_file(&Info { author: "a", version: "1.0.0" }, &ico[..40]).is_err());
    assert!(res_file(&Info { author: "a", version: "x" }, ico).is_err());
    assert!(res_file(&Info { author: "a", version: "1.0.0-beta.1" }, ico).is_ok());
}

/// `assets/ced.ico` é gerado com `ced --write-ico assets/ced.ico`: refaça se o desenho mudar.
#[test]
fn the_icon_file_matches_the_drawing() {
    let load = |b: &[u8]| image::load_from_memory_with_format(b, image::ImageFormat::Ico).unwrap().to_rgba8();
    let (file, now) = (load(include_bytes!("../assets/ced.ico")), load(&crate::orb::ico_bytes().unwrap()));
    assert_eq!(file.dimensions(), now.dimensions());
    // a conta do desenho pode arredondar diferente em cada sistema
    let far = file.as_raw().iter().zip(now.as_raw()).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    assert!(far * 1000 < file.as_raw().len(), "{far} valores diferentes");
}
