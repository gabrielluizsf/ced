//! Números de versão no formato exato `v1.2.3`.

/// Só o formato exato: o texto entra num endereço.
pub fn parse(tag: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = tag.strip_prefix('v')?.split('.').map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None }).collect::<Option<_>>()?;
    parts.try_into().ok()
}

pub fn current() -> String { format!("v{}", env!("CARGO_PKG_VERSION")) }

pub fn newer(tag: &str, than: &str) -> bool { matches!((parse(tag), parse(than)), (Some(a), Some(b)) if a > b) }
