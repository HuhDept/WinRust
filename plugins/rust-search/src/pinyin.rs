//! Pinyin search: a Han character name gets its tone-less pinyin stored next to it, so a plain
//! ASCII query ("gaojing") also matches Chinese names ("告警规则"). Off by default:
//! `%ProgramData%\WinRust\search-pinyin.txt` holds `on` or `off` (anything else = off), read by
//! `winrust_common::search::pinyin`.
//!
//! The table is the `pinyin` crate's static data (mozillazg/rust-pinyin, MIT). No reading is
//! done at query time: one `char::to_pinyin()` lookup per character while building the index,
//! nothing per query. Multi-pronunciation characters (重庆) keep the crate's first reading:
//! good enough for finding files, and cheaper than every reading.
//!
//! Layout (see `entry_bytes` / `py_name` / `Ent.len`): the name stays exactly as it was in the
//! arena; a name that has a Han character also gets its pinyin in the same arena right after the
//! name — `[name][u16 tail len][tail]` — and `Ent` spends one bit of its `len` to mark that the
//! entry has one. One bit of `len` is safe: file names are at most 255 UTF-16 units, so a name
//! in UTF-8 is at most 1020 bytes (well under the 0x8000 the bit would need to reach). That
//! keeps `Ent` at 10 bytes, and an index built without the option is byte-for-byte what it was;
//! an old build rejects a snapshot with the bit set (a too-long name fails the utf-8 check) and
//! rebuilds.

use crate::index::Ent;
use ::pinyin::ToPinyin;

/// Whether new names get a pinyin tail. Set when the service starts and when a rebuild begins,
/// from the setting file: a change takes effect for names that arrive after it (the journal's
/// inserts), so switching the option on fills the tails in as files change, and restarting the
/// drive's task converts every name at once.
static PY_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether new names get a pinyin tail right now (the service's copy of the setting).
pub(crate) fn on() -> bool {
    PY_ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// The service starts with (or rebuilds its index to) this setting.
pub(crate) fn set(on: bool) {
    PY_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Top bit of `Ent.len`: the entry has a pinyin tail after its name. A file name is at most 255
/// UTF-16 units, so its UTF-8 is at most 1020 bytes — far below 0x8000.
pub(crate) const PY_BIT: u16 = 0x8000;
/// The longest name an entry holds: `len` without the tail bit.
pub(crate) const NAME_MAX: usize = (PY_BIT - 1) as usize;

/// Is the pinyin tail written for `name`? Only names with a Han character get one: an ASCII
/// name is its own pinyin, and a tail after every name would grow the arena for nothing.
pub(crate) fn wants_pinyin(name: &str) -> bool {
    name.chars().any(|c| c as u32 >= 0x2E80)
}

/// The tone-less pinyin of `name`: Han characters become their reading, everything else passes
/// through lowercased (so "2026报告" is "2026baogao" and a mixed name stays one searchable
/// string).
pub(crate) fn pinyin_of(name: &str) -> String {
    let mut out = String::with_capacity(name.len() * 3 / 2 + 2);
    for c in name.chars() {
        match c.to_pinyin() {
            Some(p) => out.push_str(p.plain()),
            None => out.push(c.to_ascii_lowercase()),
        }
    }
    out
}

/// The arena bytes for a name that has a pinyin tail: the pinyin, as lowercase ASCII.
pub(crate) fn tail_bytes(name: &str) -> Vec<u8> {
    pinyin_of(name).into_bytes()
}

/// Whether the pinyin tail `tail` contains `term` (both lowercase; `term` is ASCII by the time
/// the search gets here). Straight byte search: no case folding to do.
pub(crate) fn tail_contains(tail: &str, term: &str) -> bool {
    tail.contains(term)
}

/// The bytes an entry occupies in the arena: its name, plus the tail's length and bytes when
/// it has one. What the entry gives back to the arena when it dies, and what `compact` copies.
pub(crate) fn entry_bytes(arena: &[u8], e: &Ent) -> usize {
    let n = (e.len & !PY_BIT) as usize;
    if e.len & PY_BIT == 0 {
        return n;
    }
    let s = e.off as usize + n;
    match arena.get(s..s + 2) {
        Some(b) => n + 2 + u16::from_le_bytes([b[0], b[1]]) as usize,
        None => n,
    }
}

/// The pinyin of a name, when the index has one (the option was on when it was built and the
/// name has a Han character). None for an ASCII name or an index built without pinyin.
pub(crate) fn py_name<'a>(arena: &'a [u8], e: &'a Ent) -> Option<&'a str> {
    if e.len & PY_BIT == 0 {
        return None;
    }
    let n = (e.len & !PY_BIT) as usize;
    let s = e.off as usize + n;
    let b = arena.get(s..s + 2)?;
    let tl = u16::from_le_bytes([b[0], b[1]]) as usize;
    // SAFETY: the tail was written as the bytes of a String.
    Some(unsafe { std::str::from_utf8_unchecked(arena.get(s + 2..s + 2 + tl)?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_han_and_keeps_the_rest() {
        assert_eq!(pinyin_of("告警规则"), "gaojingguize");
        assert_eq!(pinyin_of("2026报告"), "2026baogao");
        assert_eq!(pinyin_of("plain.txt"), "plain.txt");
        // 多音字 keeps the crate's first reading
        let s = pinyin_of("重庆");
        assert!(s == "chongqing" || s == "zhongqing", "{s}");
    }

    #[test]
    fn only_han_names_get_a_tail() {
        assert!(wants_pinyin("告警"));
        assert!(!wants_pinyin("plain.txt"));
        assert!(!wants_pinyin(""));
    }

    #[test]
    fn the_tail_matches_a_plain_query() {
        let t = String::from_utf8(tail_bytes("告警规则.md")).unwrap();
        assert_eq!(t, "gaojingguize.md");
        assert!(tail_contains(&t, "gaojing"));
        assert!(tail_contains(&t, "gui"));
        assert!(!tail_contains(&t, "xyz"));
        // a multi-character and a partial segment both hit
        assert!(tail_contains(&t, "jinggui"));
        // an ASCII name's tail is the name itself, lowercased
        let t = String::from_utf8(tail_bytes("Report.TXT")).unwrap();
        assert_eq!(t, "report.txt");
    }

    /// An entry laid out as `[name][u16 tail len][tail]` reads back through `entry_bytes` and
    /// `py_name`, and one without the bit looks like a plain name.
    #[test]
    fn the_arena_layout_reads_back() {
        let (mut arena, name, tail) = (Vec::new(), "告警规则.md", tail_bytes("告警规则.md"));
        arena.extend_from_slice(name.as_bytes());
        arena.extend_from_slice(&(tail.len() as u16).to_le_bytes());
        let whole = arena.len() as u32;
        arena.extend_from_slice(&tail);
        let e = Ent { parent: 5, off: 0, len: name.len() as u16 | PY_BIT };
        assert_eq!(entry_bytes(&arena, &e), name.len() + 2 + tail.len());
        assert_eq!(py_name(&arena, &e), Some("gaojingguize.md"));
        let plain = Ent { parent: 5, off: 0, len: name.len() as u16 };
        assert_eq!(entry_bytes(&arena, &plain), name.len());
        assert_eq!(py_name(&arena, &plain), None);
        // a tail length running past the arena is read as far as the bytes go, not a panic
        let short = &arena[..whole as usize - 1];
        assert!(py_name(short, &e).is_none());
        assert_eq!(entry_bytes(short, &e), name.len(), "no tail header, no tail bytes counted");
    }
}
