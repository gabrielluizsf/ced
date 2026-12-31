//! Baixa a versão e só devolve o programa se ele bater com o código publicado junto (`SHA256SUMS`).
use super::check::{ASSET, REPO, SUMS};
use super::version;
use crate::i18n::tr;
use crate::own::{download, sha256, untar, zip::Zip};

const MAX_PACKED: u64 = 200 << 20;
const MAX_PROGRAM: u64 = 500 << 20;

pub fn program(tag: &str) -> Result<Vec<u8>, String> {
    if version::parse(tag).is_none() { return Err(tr("invalid version").into()); }
    let base = format!("https://github.com/{REPO}/releases/download/{tag}");
    let sums = download::get(&format!("{base}/{SUMS}"), 64 << 10)?;
    let packed = download::get_slow(&format!("{base}/{ASSET}"), MAX_PACKED)?;
    checked(&packed, &String::from_utf8_lossy(&sums))?;
    unpack(&packed)
}

/// O código que `sums` traz para o arquivo `name` (`<código>  <nome>` ou `<código> *<nome>`).
pub fn wanted<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|l| { let (code, file) = l.trim().split_once(char::is_whitespace)?; (file.trim_start().trim_start_matches('*') == name).then_some(code) })
}

pub fn checked(packed: &[u8], sums: &str) -> Result<(), String> {
    let ok = wanted(sums, ASSET).is_some_and(|w| w.eq_ignore_ascii_case(&sha256::hex(packed)));
    if ok { Ok(()) } else { Err(tr("The downloaded file does not match the published one. Nothing was changed.").into()) }
}

fn unpack(packed: &[u8]) -> Result<Vec<u8>, String> {
    if !cfg!(windows) { return untar::file(packed, "ced", MAX_PROGRAM); }
    let z = Zip::open(packed, 10)?;
    let e = z.find("ced.exe").filter(|e| !e.link).ok_or("ced.exe is not in the file")?;
    z.read(e, MAX_PROGRAM)
}
