//! Bounded, read-only text preview. Inspect the bytes so extensionless notes and
//! source files work without a list of known file types.
use std::io::Read;
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

pub(super) const LIMIT: usize = 128 * 1024;

#[derive(Debug)]
pub(super) struct Text {
    pub body: String,
    pub encoding: &'static str,
    pub cut: bool,
}

pub(super) fn read(file: impl Read) -> Option<Text> {
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut bytes).ok()?;
    let cut = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let (body, encoding) = decode(&bytes, cut)?;
    if body.chars().any(|c| c == '\0') { return None; }
    let body = body.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n");
    Some(Text { body, encoding, cut })
}

/// Extract the words as typed, not the lowercased version used by indexing.
pub(super) fn office(file: impl Read, ext: &str) -> Option<Text> {
    const INPUT_LIMIT: u64 = 32 << 20;
    let mut bytes = vec![];
    file.take(INPUT_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > INPUT_LIMIT { return None; }
    let raw = winrust_common::extract::ooxml(&bytes)?;
    let mut data = read(raw.trim().as_bytes())?;
    if data.body.is_empty() { return None; }
    data.encoding = match ext {
        "docx" | "docm" => "Word",
        "xlsx" | "xlsm" => "Excel",
        _ => "PowerPoint",
    };
    Some(data)
}

fn decode(bytes: &[u8], cut: bool) -> Option<(String, &'static str)> {
    let words = |buf: &[u8], big: bool| {
        let codes = buf.chunks_exact(2).map(|p| if big { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) });
        let value: String = char::decode_utf16(codes).map(|c| c.unwrap_or('�')).collect();
        (value, if big { "UTF-16 BE" } else { "UTF-16 LE" })
    };
    if let Some(buf) = bytes.strip_prefix(&[0xff, 0xfe]) { return Some(words(buf, false)); }
    if let Some(buf) = bytes.strip_prefix(&[0xfe, 0xff]) { return Some(words(buf, true)); }
    if bytes.contains(&0) {
        // UTF-16 without a BOM is common in logs. Reject binary or mixed data.
        let n = (bytes.len() / 2).min(256);
        if n < 4 || !bytes.len().is_multiple_of(2) { return None; }
        for big in [false, true] {
            let count = bytes.chunks_exact(2).take(n).filter(|p| p[usize::from(!big)] == 0 && p[usize::from(big)].is_ascii()).count();
            if count * 4 >= n * 3 {
                let (s, enc) = words(bytes, big);
                return readable(&s).then_some((s, enc));
            }
        }
        return None;
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => readable(s).then(|| (s.to_owned(), "UTF-8")),
        Err(e) if cut && e.error_len().is_none() => decode(&bytes[..e.valid_up_to()], false),
        Err(_) => {
            if bytes.iter().filter(|&&b| b.is_ascii_graphic() || b.is_ascii_whitespace()).count() * 2 < bytes.len() { return None; }
            let mut out = vec![0u16; bytes.len()];
            let n = unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), bytes.len() as i32, out.as_mut_ptr(), out.len() as i32) };
            if n <= 0 { return None; }
            let s = String::from_utf16_lossy(&out[..n as usize]);
            readable(&s).then_some((s, "ANSI"))
        }
    }
}

fn readable(text: &str) -> bool {
    let controls = text.chars().filter(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t' | '\u{c}' | '\u{1b}')).count();
    controls * 100 <= text.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_without_an_extension_and_both_windows_encodings() {
        let value = "Héllo 東京\tok\n✓";
        let expected = value.replace('\n', "\r\n");
        assert_eq!(read(value.as_bytes()).unwrap().body, expected);
        for big in [false, true] {
            let bytes: Vec<_> = format!("\u{feff}{value}").encode_utf16()
                .flat_map(|u| if big { u.to_be_bytes() } else { u.to_le_bytes() }).collect();
            assert_eq!(read(bytes.as_slice()).unwrap().body, expected);
        }
        assert_eq!(read(&b"\xef\xbb\xbfnotes\r\nline 2\rend"[..]).unwrap().body, "notes\r\nline 2\r\nend");
        let bytes: Vec<_> = "sample".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(read(bytes.as_slice()).unwrap().body, "sample");
    }

    #[test]
    fn binary_is_not_text_and_utf8_limit_ends_on_a_character() {
        assert!(read(&b"\0\x01\x02\x03"[..]).is_none());
        assert!(read(&[0u8; 100][..]).is_none());
        let text = read(format!("{}✓", "a".repeat(LIMIT - 1)).as_bytes()).unwrap();
        assert!(text.cut);
        assert_eq!(text.body.len(), LIMIT - 1);
    }
}
