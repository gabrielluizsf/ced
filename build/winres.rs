//! Monta o arquivo de recursos (.res) do `ced.exe`: ícone, nome do desenvolvedor e versão, o que o Windows
//! mostra em Propriedades > Detalhes. Feito aqui para não depender do `rc.exe` nem de outra biblioteca.

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const EN_US: u16 = 0x0409;
const UTF16: u16 = 0x04B0;

pub struct Info<'a> { pub author: &'a str, pub version: &'a str }

/// Arquivo .res completo. `ico` é um arquivo .ico comum.
pub fn res_file(info: &Info, ico: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    resource(&mut out, 0, 0, 0, &[]); // o formato começa com um recurso vazio
    let (group, images) = split_ico(ico)?;
    for (i, image) in images.iter().enumerate() { resource(&mut out, RT_ICON, i as u16 + 1, EN_US, image); }
    resource(&mut out, RT_GROUP_ICON, 1, EN_US, &group);
    resource(&mut out, RT_VERSION, 1, EN_US, &version_info(info)?);
    Ok(out)
}

fn align4(out: &mut Vec<u8>) { while out.len() % 4 != 0 { out.push(0); } }
fn put16(out: &mut Vec<u8>, v: u16) { out.extend_from_slice(&v.to_le_bytes()); }
fn put32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_le_bytes()); }

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, lang: u16, data: &[u8]) {
    put32(out, data.len() as u32);
    put32(out, 32); // tamanho deste cabeçalho
    for n in [0xFFFF, kind, 0xFFFF, id] { put16(out, n); } // 0xFFFF: o que segue é número, não nome
    put32(out, 0);
    put16(out, 0);
    put16(out, lang);
    put32(out, 0);
    put32(out, 0);
    out.extend_from_slice(data);
    align4(out);
}

/// O índice do .ico aponta para posições no arquivo; o do executável, para o número de cada imagem.
fn split_ico(ico: &[u8]) -> Result<(Vec<u8>, Vec<&[u8]>), String> {
    let bad = || "invalid .ico file".to_string();
    let count = ico.get(4..6).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(bad)?;
    let mut group = ico[..6].to_vec();
    let mut images = Vec::new();
    for i in 0..count {
        let at = 6 + 16 * i as usize;
        let e = ico.get(at..at + 16).ok_or_else(bad)?;
        let num = |p: usize| u32::from_le_bytes([e[p], e[p + 1], e[p + 2], e[p + 3]]) as usize;
        let (size, offset) = (num(8), num(12));
        images.push(offset.checked_add(size).and_then(|end| ico.get(offset..end)).ok_or_else(bad)?);
        group.extend_from_slice(&e[..12]);
        put16(&mut group, i + 1);
    }
    Ok((group, images))
}

fn version_info(info: &Info) -> Result<Vec<u8>, String> {
    let core = info.version.split(['-', '+']).next().unwrap_or_default();
    let mut n = [0u16; 4];
    for (slot, part) in n.iter_mut().zip(core.split('.')) { *slot = part.parse().map_err(|_| format!("invalid version: {}", info.version))?; }
    let (high, low) = ((n[0] as u32) << 16 | n[1] as u32, (n[2] as u32) << 16 | n[3] as u32);
    let mut fixed = Vec::new();
    // assinatura, formato 1.0, versão do arquivo e do produto, máscara, opções, Windows NT, aplicativo, subtipo, data
    for v in [0xFEEF_04BD, 0x0001_0000, high, low, high, low, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] { put32(&mut fixed, v); }

    let copyright = format!("Copyright (c) {}. MIT License", info.author);
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", info.author), ("FileDescription", "Ced"), ("FileVersion", info.version), ("InternalName", "ced"),
        ("LegalCopyright", &copyright), ("OriginalFilename", "ced.exe"), ("ProductName", "Ced"), ("ProductVersion", info.version),
    ].iter().map(|(k, v)| text(k, v)).collect();
    let table = block(&format!("{EN_US:04X}{UTF16:04X}"), 1, 0, &[], &strings);
    let mut lang = Vec::new();
    put16(&mut lang, EN_US);
    put16(&mut lang, UTF16);
    let translation = block("Translation", 0, 4, &lang, &[]);
    Ok(block("VS_VERSION_INFO", 0, fixed.len() as u16, &fixed, &[
        block("StringFileInfo", 1, 0, &[], &[table]),
        block("VarFileInfo", 1, 0, &[], &[translation]),
    ]))
}

/// O tamanho de um texto é contado em letras de 16 bits, com o zero final.
fn text(key: &str, value: &str) -> Vec<u8> {
    let v = wide(value);
    block(key, 1, (v.len() / 2) as u16, &v, &[])
}

fn wide(s: &str) -> Vec<u8> { s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect() }

fn block(key: &str, kind: u16, value_len: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in [0, value_len, kind] { put16(&mut out, n); }
    out.extend_from_slice(&wide(key));
    align4(&mut out);
    out.extend_from_slice(value);
    for c in children { align4(&mut out); out.extend_from_slice(c); }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out
}
