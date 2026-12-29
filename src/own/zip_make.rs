//! Monta arquivos `.zip` para os testes.
use std::io::Write;

pub fn make(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut index) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(text).unwrap();
        let packed = z.finish().unwrap();
        let mut crc = flate2::Crc::new();
        crc.update(text);
        // versão, opções, método 8, hora, data, crc, tamanhos, nome, extra
        let mut common = Vec::new();
        for n in [20u16, 0, 8, 0, 0] { common.extend(n.to_le_bytes()); }
        for n in [crc.sum(), packed.len() as u32, text.len() as u32] { common.extend(n.to_le_bytes()); }
        for n in [name.len() as u16, 0] { common.extend(n.to_le_bytes()); }
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04"); out.extend(&common); out.extend(name.as_bytes()); out.extend(packed);
        index.extend(b"PK\x01\x02"); index.extend(20u16.to_le_bytes()); index.extend(&common); index.extend([0; 10]); index.extend(at.to_le_bytes()); index.extend(name.as_bytes());
    }
    let (at, n) = (out.len() as u32, files.len() as u16);
    out.extend(&index);
    out.extend(b"PK\x05\x06"); out.extend([0; 4]); out.extend(n.to_le_bytes()); out.extend(n.to_le_bytes());
    out.extend((index.len() as u32).to_le_bytes()); out.extend(at.to_le_bytes()); out.extend([0; 2]);
    out
}
