//! Codificação dos arquivos: decodifica qualquer conteúdo para texto e grava de volta na mesma codificação.
//! Garantia: `encode(decode(bytes)) == bytes`. Abrir e salvar sem editar nunca altera um byte do arquivo.
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::Encoding;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Utf8,
    Utf16Le,
    Utf16Be,
    Legacy(&'static Encoding),
    /// Conteúdo binário: cada byte vira o caractere U+0000..U+00FF.
    Bytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextEnc { pub kind: Kind, pub bom: bool }

impl TextEnc {
    pub const UTF8: TextEnc = TextEnc { kind: Kind::Utf8, bom: false };

    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Utf8 => "UTF-8",
            Kind::Utf16Le => "UTF-16 LE",
            Kind::Utf16Be => "UTF-16 BE",
            Kind::Legacy(e) => e.name(),
            Kind::Bytes => crate::i18n::tr_mark("binary"),
        }
    }
}

const BOM8: &[u8] = &[0xef, 0xbb, 0xbf];

fn utf16(bytes: &[u8], le: bool) -> Option<String> {
    if bytes.len() % 2 != 0 { return None; }
    let units = bytes.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) });
    char::decode_utf16(units).collect::<Result<String, _>>().ok()
}

/// UTF-16 sem BOM: em texto comum quase todo caractere tem um dos dois bytes zerado, sempre do mesmo lado.
fn guess_utf16(bytes: &[u8]) -> Option<bool> {
    let head = &bytes[..bytes.len().min(8000) & !1];
    if head.len() < 4 || bytes.len() % 2 != 0 { return None; }
    let pairs = head.len() / 2;
    let even = head.iter().step_by(2).filter(|b| **b == 0).count();
    let odd = head.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if odd * 10 >= pairs * 7 && even * 20 <= pairs { return Some(true); }
    if even * 10 >= pairs * 7 && odd * 20 <= pairs { return Some(false); }
    None
}

fn legacy(bytes: &[u8]) -> Option<(String, &'static Encoding)> {
    let mut det = EncodingDetector::new(Iso2022JpDetection::Deny);
    det.feed(bytes, true);
    let enc = det.guess(None, Utf8Detection::Deny);
    let text = enc.decode_without_bom_handling_and_without_replacement(bytes)?.into_owned();
    let (back, used, bad) = enc.encode(&text);
    (!bad && used == enc && back.as_ref() == bytes).then_some((text, enc))
}

pub fn decode(bytes: Vec<u8>) -> (String, TextEnc) {
    let e = |kind, bom| TextEnc { kind, bom };
    if let Some(s) = bytes.strip_prefix(BOM8).and_then(|r| std::str::from_utf8(r).ok()) { return (s.to_string(), e(Kind::Utf8, true)); }
    if let Some(s) = bytes.strip_prefix(&[0xff, 0xfe]).and_then(|r| utf16(r, true)) { return (s, e(Kind::Utf16Le, true)); }
    if let Some(s) = bytes.strip_prefix(&[0xfe, 0xff]).and_then(|r| utf16(r, false)) { return (s, e(Kind::Utf16Be, true)); }
    let nul = bytes[..bytes.len().min(8000)].contains(&0);
    if nul {
        if let Some(le) = guess_utf16(&bytes) {
            if let Some(s) = utf16(&bytes, le) { return (s, e(if le { Kind::Utf16Le } else { Kind::Utf16Be }, false)); }
        }
    }
    let bytes = match String::from_utf8(bytes) { Ok(s) => return (s, TextEnc::UTF8), Err(err) => err.into_bytes() };
    if !nul { if let Some((s, enc)) = legacy(&bytes) { return (s, e(Kind::Legacy(enc), false)); } }
    (bytes.iter().map(|b| *b as char).collect(), e(Kind::Bytes, false))
}

/// `None` quando algum caractere não existe na codificação.
pub fn encode(text: &str, enc: TextEnc) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() + 3);
    match enc.kind {
        Kind::Utf8 => { if enc.bom { out.extend_from_slice(BOM8); } out.extend_from_slice(text.as_bytes()); }
        Kind::Utf16Le => { if enc.bom { out.extend_from_slice(&[0xff, 0xfe]); } for u in text.encode_utf16() { out.extend_from_slice(&u.to_le_bytes()); } }
        Kind::Utf16Be => { if enc.bom { out.extend_from_slice(&[0xfe, 0xff]); } for u in text.encode_utf16() { out.extend_from_slice(&u.to_be_bytes()); } }
        Kind::Legacy(e) => { let (b, _, bad) = e.encode(text); if bad { return None; } out.extend_from_slice(&b); }
        Kind::Bytes => for c in text.chars() { out.push(u8::try_from(c as u32).ok()?); },
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(b: &[u8]) -> (String, TextEnc) {
        let (s, e) = decode(b.to_vec());
        assert_eq!(encode(&s, e).as_deref(), Some(b), "{e:?} não devolveu os mesmos bytes");
        (s, e)
    }

    #[test]
    fn detects_common_encodings() {
        assert_eq!(roundtrip("ação".as_bytes()), ("ação".into(), TextEnc::UTF8));
        assert_eq!(roundtrip(b"\xef\xbb\xbfoi"), ("oi".into(), TextEnc { kind: Kind::Utf8, bom: true }));
        let pt = "A configuração não está disponível; verifique a instalação e então avalie a opção.\r\n";
        let (latin, _, _) = encoding_rs::WINDOWS_1252.encode(pt);
        let (s, e) = roundtrip(&latin);
        assert_eq!((s.as_str(), e.name()), (pt, "windows-1252"));
        let jp = "これは日本語のテキストです。漢字とひらがなとカタカナが含まれています。";
        let (sj, _, _) = encoding_rs::SHIFT_JIS.encode(jp);
        assert_eq!(roundtrip(&sj).0, jp);
        for (kind, bom) in [(Kind::Utf16Le, true), (Kind::Utf16Be, true), (Kind::Utf16Le, false), (Kind::Utf16Be, false)] {
            let enc = TextEnc { kind, bom };
            assert_eq!(roundtrip(&encode("int x = 1; // ação 😀\n", enc).unwrap()), ("int x = 1; // ação 😀\n".into(), enc));
        }
    }

    #[test]
    fn any_bytes_roundtrip() {
        roundtrip(b"");
        roundtrip(&[0xff, 0xfe, 0xfd]);
        roundtrip(&[0xff, 0xfe, 0x00, 0xd8]); // surrogate solto
        roundtrip(&[0xff, 0xfe, 0xff, 0xfe]);
        roundtrip(&[0xef, 0xbb, 0xbf, 0xef, 0xbb, 0xbf, 0xff]);
        assert_eq!(roundtrip(b"\x7fELF\x02\x01\x01\0\0\0\xff\x90").1.kind, Kind::Bytes);
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for n in 0..3000usize {
            let v: Vec<u8> = (0..n % 67).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; if n % 3 == 0 { (x as u8) | 0x20 } else { x as u8 } }).collect();
            roundtrip(&v);
        }
    }

    #[test]
    fn unmappable_is_reported_not_replaced() {
        let e = TextEnc { kind: Kind::Legacy(encoding_rs::WINDOWS_1252), bom: false };
        assert!(encode("日本", e).is_none());
        assert!(encode("€", TextEnc { kind: Kind::Bytes, bom: false }).is_none());
    }
}
