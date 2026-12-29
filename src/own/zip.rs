//! Leitor de `.zip` só com o que o Ced precisa: arquivos guardados ou em deflate. O conteúdo vem de fora:
//! todo número é conferido contra o tamanho real antes de ser usado, e nada é escrito em disco aqui.
use std::io::Read;

pub struct Entry {
    pub name: String,
    /// Tamanho declarado; `read` confere o verdadeiro.
    pub size: u64,
    pub link: bool,
    method: u16,
    encrypted: bool,
    crc: u32,
    packed: usize,
    at: usize,
}

pub struct Zip<'a> { data: &'a [u8], pub entries: Vec<Entry> }

const BAD: &str = "corrupted file";

fn slice(d: &[u8], at: usize, n: usize) -> Result<&[u8], String> { at.checked_add(n).and_then(|end| d.get(at..end)).ok_or_else(|| BAD.into()) }
fn n16(d: &[u8], at: usize) -> Result<u16, String> { slice(d, at, 2).map(|b| u16::from_le_bytes([b[0], b[1]])) }
fn n32(d: &[u8], at: usize) -> Result<u32, String> { slice(d, at, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }

impl<'a> Zip<'a> {
    /// Lê a lista de arquivos (o índice fica no fim). Mais de `max` arquivos é recusado antes de ler os nomes.
    pub fn open(data: &'a [u8], max: usize) -> Result<Zip<'a>, String> {
        // o índice termina com um registro de 22 bytes e um comentário de até 64 KiB, que tem que acabar junto com o arquivo
        let last = data.len().checked_sub(22).ok_or(BAD)?;
        let end = (last.saturating_sub(0xffff)..=last).rev()
            .find(|&i| data[i..].starts_with(b"PK\x05\x06") && n16(data, i + 20).is_ok_and(|c| i + 22 + c as usize == data.len())).ok_or(BAD)?;
        let (count, mut at) = (n16(data, end + 10)? as usize, n32(data, end + 16)? as usize);
        if count == 0xffff || at == 0xffff_ffff || n16(data, end + 4)? != 0 { return Err("zip64 and split files are not supported".into()); }
        if count > max { return Err(format!("too many files (>{max})")); }
        let mut entries = Vec::new();
        for _ in 0..count {
            if slice(data, at, 4)? != b"PK\x01\x02" { return Err(BAD.into()); }
            let (name, extra, comment) = (n16(data, at + 28)? as usize, n16(data, at + 30)? as usize, n16(data, at + 32)? as usize);
            // o tipo Unix fica na parte alta dos atributos, se foi um sistema Unix que gravou
            let mode = if n16(data, at + 4)? >> 8 == 3 { n32(data, at + 38)? >> 16 } else { 0 };
            entries.push(Entry {
                name: String::from_utf8_lossy(slice(data, at + 46, name)?).into_owned(), link: mode & 0o170000 == 0o120000,
                encrypted: n16(data, at + 8)? & 1 == 1, method: n16(data, at + 10)?, crc: n32(data, at + 16)?,
                packed: n32(data, at + 20)? as usize, size: n32(data, at + 24)? as u64, at: n32(data, at + 42)? as usize,
            });
            at += 46 + name + extra + comment;
        }
        Ok(Zip { data, entries })
    }

    /// Conteúdo de um arquivo, até `max` bytes: um arquivo pequeno que vira gigante para no limite.
    pub fn read(&self, e: &Entry, max: u64) -> Result<Vec<u8>, String> {
        if e.encrypted { return Err("password-protected file".into()); }
        if slice(self.data, e.at, 4)? != b"PK\x03\x04" { return Err(BAD.into()); }
        let start = e.at + 30 + n16(self.data, e.at + 26)? as usize + n16(self.data, e.at + 28)? as usize;
        let packed = slice(self.data, start, e.packed)?;
        let mut out = Vec::new();
        match e.method {
            0 => out.extend_from_slice(&packed[..packed.len().min(max as usize + 1)]),
            8 => { flate2::read::DeflateDecoder::new(packed).take(max + 1).read_to_end(&mut out).map_err(|_| BAD)?; }
            m => return Err(format!("unsupported compression ({m})")),
        }
        if out.len() as u64 > max { return Err("too large".into()); }
        let mut crc = flate2::Crc::new();
        crc.update(&out);
        if crc.sum() != e.crc || out.len() as u64 != e.size { return Err(BAD.into()); }
        Ok(out)
    }

    pub fn find(&self, name: &str) -> Option<&Entry> { self.entries.iter().find(|e| e.name == name) }
}
