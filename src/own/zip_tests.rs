use super::zip::Zip;
use super::zip_make::make;

/// Feito pelo `git archive`, o mesmo programa que GitHub e GitLab usam.
const REAL: &[u8] = include_bytes!("../../tests/fixtures/repo.zip");

#[test]
fn reads_a_real_repository() {
    let z = Zip::open(REAL, 100).unwrap();
    assert_eq!(z.entries.iter().map(|e| (e.name.as_str(), e.link)).collect::<Vec<_>>(), [("repo-main/", false), ("repo-main/atalho.ts", true), ("repo-main/extension.json", false),
        ("repo-main/exts/", false), ("repo-main/exts/a.ts", false), ("repo-main/index.ts", false)]);
    let text = |n: &str| String::from_utf8(z.read(z.find(n).unwrap(), 1000).unwrap()).unwrap();
    assert_eq!(text("repo-main/extension.json"), r#"{"id":"demo"}"#, "guardado");
    assert_eq!(text("repo-main/index.ts"), "ced.log(1);\n".repeat(40), "comprimido");
    assert!(Zip::open(REAL, 5).is_err(), "arquivos demais");
}

#[test]
fn a_bomb_stops_at_the_limit() {
    let z = make(&[("a", &vec![0; 5_000_000])]);
    assert!(z.len() < 20_000);
    let z = Zip::open(&z, 10).unwrap();
    assert_eq!(z.read(&z.entries[0], 1000).unwrap_err(), "too large");
    // o tamanho declarado mente
    let mut lie = make(&[("a", &vec![0; 5_000_000])]);
    let i = lie.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    lie[i + 24..i + 28].copy_from_slice(&10u32.to_le_bytes());
    let z = Zip::open(&lie, 10).unwrap();
    assert!(z.entries[0].size == 10 && z.read(&z.entries[0], 1000).is_err() && z.read(&z.entries[0], 9_000_000).is_err());
}

/// Cortado em qualquer ponto ou com qualquer byte trocado: pode dar erro, nunca derrubar o editor.
#[test]
fn damaged_files_never_crash() {
    let all = |d: &[u8]| if let Ok(z) = Zip::open(d, 100) { for e in &z.entries { let _ = z.read(e, 10_000); } };
    for source in [REAL.to_vec(), make(&[("a/b.ts", b"texto texto texto"), ("c", b"")])] {
        for n in 0..source.len() { all(&source[..n]); assert!(Zip::open(&source[..n], 100).is_err(), "cortado em {n}"); }
        for i in 0..source.len() { for v in [0, 1, 0x7f, 0xff, source[i] ^ 0x80] { let mut d = source.clone(); d[i] = v; all(&d); } }
    }
    let mut d = make(&[("a", b"conteudo")]);
    let i = d.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    d[i + 16] ^= 1;
    let z = Zip::open(&d, 10).unwrap();
    assert!(z.read(&z.entries[0], 100).is_err(), "o conteúdo é conferido");
}
