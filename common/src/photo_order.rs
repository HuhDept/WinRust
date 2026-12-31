//! A bounded, ephemeral folder-order snapshot passed from Explorer to PhotoView over stdin.
use std::io::Read;

pub const FLAG: &str = "--folder-order";
const LIMIT: usize = 8 * 1024 * 1024;
const HEADER: &str = "WRPHOTO1\n";

fn basename(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".."
        && !name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// The terminator distinguishes a complete snapshot from a broken pipe or a truncated write.
pub fn encode<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<Vec<u8>> {
    let mut data = HEADER.as_bytes().to_vec();
    for name in names {
        if !basename(name) || name.len() > LIMIT.saturating_sub(data.len() + 2) { return None; }
        data.extend_from_slice(name.as_bytes());
        data.push(b'\n');
    }
    if data.len() == HEADER.len() { return None; }
    data.push(0);
    Some(data)
}

/// Read only on explicit opt-in. A malformed or incomplete snapshot falls back to the usual album.
pub fn read(input: impl Read) -> Option<Vec<String>> {
    let mut data = Vec::new();
    input.take((LIMIT + 1) as u64).read_to_end(&mut data).ok()?;
    if data.len() > LIMIT { return None; }
    let body = std::str::from_utf8(&data).ok()?.strip_prefix(HEADER)?.strip_suffix("\n\0")?;
    let names: Vec<String> = body.split('\n').map(str::to_owned).collect();
    names.iter().all(|name| basename(name)).then_some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_snapshot_is_complete_bounded_and_unicode_safe() {
        let names = ["10.png", "2.png", "\u{4e2d}\u{6587}\u{1f600}.jpg"];
        let data = encode(names).unwrap();
        assert_eq!(read(data.as_slice()).unwrap(), names);
        assert!(read(&data[..data.len()-1]).is_none());
        assert!(encode(["../other.png"]).is_none());
        assert!(encode(["C:\\other.png"]).is_none());
        assert!(encode(["a\nb.png"]).is_none());
        assert!(read(b"WRPHOTO1\n..\n\0".as_slice()).is_none());
        assert!(encode(std::iter::empty()).is_none());
        assert!(encode(["x".repeat(LIMIT).as_str()]).is_none());
        assert!(read(vec![b'x'; LIMIT + 1].as_slice()).is_none());
    }
}
