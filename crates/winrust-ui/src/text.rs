//! UTF-16-first text helpers.
//!
//! Hard rule of the workspace: **no byte slices of strings**. Everything here walks `char`s
//! (for Rust strings) or UTF-16 code units (for Win32); `&s[..n]` never appears.

use smallvec::SmallVec;

/// A UTF-16 string that lives on the stack up to `N` code units and spills to the heap only
/// when a longer string comes by (SmallVec's inline buffer). Built for `CreateWindowExW`,
/// `DrawTextW`, `SetWindowTextW` and friends without a heap allocation per call.
pub struct WideStackStr<const N: usize = 128> {
    units: SmallVec<[u16; N]>, // always NUL-terminated
}

pub type WideStr = WideStackStr<128>;

impl<const N: usize> WideStackStr<N> {
    /// Encode `s` as UTF-16 with a trailing NUL.
    pub fn new(s: &str) -> Self {
        let mut units = SmallVec::with_capacity(s.chars().count() * 2 + 1);
        units.extend(s.encode_utf16());
        units.push(0);
        WideStackStr { units }
    }
    /// A single NUL, useful as an empty window title or class name.
    pub fn empty() -> Self {
        let mut units = SmallVec::new();
        units.push(0);
        WideStackStr { units }
    }
    /// Replace the contents with `s`.
    pub fn set(&mut self, s: &str) {
        self.units.clear();
        self.units.extend(s.encode_utf16());
        self.units.push(0);
    }
    /// The NUL-terminated UTF-16 buffer, ready for a `PCWSTR` parameter.
    pub fn as_wide(&self) -> &[u16] {
        // the trailing NUL belongs to the buffer, not the text; handed out as units only
        self.units
            .get(..self.units.len().saturating_sub(1))
            .unwrap_or(&[])
    }
    /// Pointer for raw FFI calls (valid until this value is dropped or mutated).
    pub fn as_ptr(&self) -> *const u16 {
        self.units.as_ptr()
    }
    /// Code units of text (without the NUL).
    pub fn len(&self) -> usize {
        self.units.len().saturating_sub(1)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Pointer to the NUL terminator (an empty wide string).
    pub fn nul_ptr(&self) -> *const u16 {
        static NUL: [u16; 1] = [0];
        if self.units.is_empty() {
            NUL.as_ptr()
        } else {
            self.units.as_ptr()
        }
    }
}

impl<const N: usize> From<&str> for WideStackStr<N> {
    fn from(s: &str) -> Self {
        WideStackStr::new(s)
    }
}

impl<const N: usize> Clone for WideStackStr<N> {
    fn clone(&self) -> Self {
        WideStackStr {
            units: self.units.clone(),
        }
    }
}

/// Truncate to `max_chars` characters and append `…` if anything was cut.
/// Walks `char`s: astral letters and combining marks survive as whole characters.
pub fn elide_end(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('\u{2026}');
    out
}

/// Keep both ends, replace the middle with `…`. Best for paths and `AppID`s, where the tail
/// identifies the entry (`C:\Users\…\payload.txt`).
pub fn elide_middle(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_string();
    }
    if max_chars == 1 {
        return String::from("\u{2026}");
    }
    let ellipsis = '\u{2026}';
    let keep = max_chars - 1; // one slot goes to the ellipsis
    let head = keep / 2;
    let tail = keep - head;
    let mut out: String = s.chars().take(head).collect();
    out.push(ellipsis);
    out.extend(s.chars().skip(total - tail));
    out
}

/// Shorten a path-like string for display: keep the drive/root and the file name, elide the
/// middle directories. Still pure `char` iteration.
pub fn elide_path(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_string();
    }
    let file_name = s.rsplit(['\\', '/']).next().unwrap_or("");
    let file_chars = file_name.chars().count();
    if file_chars + 1 >= max_chars {
        // the name alone fills the budget: fall back to a middle cut of the whole path
        return elide_middle(s, max_chars);
    }
    let head_chars = total - file_chars; // the path part, separator included
    let keep = (max_chars - file_chars).max(1);
    let mut out = String::new();
    if head_chars <= keep {
        out.extend(s.chars().take(head_chars));
    } else {
        out = elide_end(s, keep); // ends with the ellipsis, file name re-attaches below
    }
    out.push_str(file_name);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_stack_round_trip() {
        let mut w = WideStr::new("панель");
        assert_eq!(w.as_wide(), "панель".encode_utf16().collect::<Vec<_>>());
        assert_eq!(w.len(), 6);
        w.set("");
        assert!(w.is_empty());
        assert_eq!(w.as_ptr(), w.as_ptr()); // stable within scope
        let tiny: WideStackStr<4> = WideStackStr::new("0123456789"); // spills to heap
        assert_eq!(tiny.len(), 10);
    }

    #[test]
    fn elide_end_respects_chars() {
        assert_eq!(elide_end("abcdef", 6), "abcdef");
        assert_eq!(elide_end("abcdef", 3), "ab…");
        // astral plane: 🦀 is one character, not four bytes
        assert_eq!(elide_end("a🦀b", 2), "a…");
        assert_eq!(elide_end("🦀🦀🦀", 2), "🦀…");
        assert_eq!(elide_end("", 5), "");
    }

    #[test]
    fn elide_middle_keeps_ends() {
        assert_eq!(
            elide_middle("C:\\very\\long\\path\\payload.txt", 12),
            "C:\\ve…ad.txt"
        );
        assert_eq!(elide_middle("short", 10), "short");
        assert_eq!(elide_middle("abcdef", 1), "…");
        assert_eq!(elide_middle("abcdef", 0), "");
    }

    #[test]
    fn elide_path_keeps_file_name() {
        let out = elide_path("C:\\Users\\kaneki\\AppData\\payload.txt", 20);
        assert!(out.ends_with("payload.txt"));
        assert!(out.chars().count() <= 20);
    }
}
