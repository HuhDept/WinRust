//! The `Shell IDList Array` clipboard format (`CIDA`) as plain bytes. Any program can put it on the clipboard, so its count,
//! offsets and item lengths are checked against the size of the block before the shell gets a pointer into it.

use std::ops::Range;

/// More items than this are not worth a cue in the list.
const MAX_ITEMS: usize = 10_000;

/// Where the parent folder's ID list and those of its items lie in `block`, each with its closing zero.
/// None if there are no items, too many, or anything reaches past the end of the block.
pub(super) fn ranges(block: &[u8]) -> Option<(Range<usize>, Vec<Range<usize>>)> {
    let count = u32_at(block, 0)?;
    if count == 0 || count > MAX_ITEMS { return None; }
    if block.len() < 4 + (count + 1) * 4 { return None; } // the count, then the offsets of the parent and of each item
    let list = |i: usize| {
        let start = u32_at(block, 4 + i * 4)?;
        Some(start..list_end(block, start)?)
    };
    Some((list(0)?, (1..=count).map(list).collect::<Option<_>>()?))
}

/// The end of the ID list at `start`: items that begin with their own length, up to a length of 0.
fn list_end(block: &[u8], start: usize) -> Option<usize> {
    let mut at = start;
    loop {
        let after = at.checked_add(2)?;
        match u16::from_ne_bytes(block.get(at..after)?.try_into().ok()?) {
            0 => return Some(after),
            1 => return None, // shorter than the length field itself
            len => at = at.checked_add(len as usize)?,
        }
    }
}

fn u32_at(block: &[u8], at: usize) -> Option<usize> {
    let bytes = block.get(at..at.checked_add(4)?)?;
    Some(u32::from_ne_bytes(bytes.try_into().ok()?) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with the given count, offsets and the bytes after them.
    fn block(count: u32, offsets: &[u32], lists: &[u8]) -> Vec<u8> {
        [count].iter().chain(offsets).flat_map(|n| n.to_ne_bytes()).chain(lists.iter().copied()).collect()
    }

    #[test]
    fn a_parent_and_two_items_are_found() {
        // the parent at 16 (one item of 4 bytes), "AB" at 22 (two items), "C" at 31
        let lists = [4, 0, 9, 9, 0, 0, /* 22 */ 3, 0, b'A', 4, 0, b'B', b'B', 0, 0, /* 31 */ 3, 0, b'C', 0, 0];
        let good = block(2, &[16, 22, 31], &lists);
        assert_eq!(ranges(&good), Some((16..22, vec![22..31, 31..36])));
        // the memory manager may round the block up: bytes after the lists change nothing
        assert_eq!(ranges(&[&good[..], &[0xFF; 7]].concat()), Some((16..22, vec![22..31, 31..36])));
        // each byte is needed: cut anywhere, the last list has no end
        for len in 0..good.len() { assert_eq!(ranges(&good[..len]), None, "{len} bytes"); }
    }

    #[test]
    fn the_desktop_as_parent_is_an_empty_list() {
        assert_eq!(ranges(&block(2, &[16, 18, 23], &[0, 0, 3, 0, b'A', 0, 0, 3, 0, b'B', 0, 0])), Some((16..18, vec![18..23, 23..28])));
    }

    #[test]
    fn a_count_that_does_not_fit_is_refused() {
        assert_eq!(ranges(&[]), None);
        assert_eq!(ranges(&[1, 0, 0]), None);
        assert_eq!(ranges(&block(0, &[8], &[0, 0])), None);
        assert_eq!(ranges(&block(3, &[12, 12], &[0, 0])), None);
        assert_eq!(ranges(&block(u32::MAX, &[12, 12], &[0, 0])), None);
        // the limit itself, with every offset in place
        let many = |n: u32| block(n, &vec![4 + (n + 1) * 4; n as usize + 1], &[0, 0]);
        assert_eq!(ranges(&many(10_000)).map(|(_, items)| items.len()), Some(10_000));
        assert_eq!(ranges(&many(10_001)), None);
    }

    #[test]
    fn an_offset_or_length_past_the_end_is_refused() {
        let empty_parent = |item: u32, lists: &[u8]| ranges(&block(1, &[12, item], &[&[0, 0], lists].concat()));
        assert!(empty_parent(14, &[0, 0]).is_some());
        assert_eq!(empty_parent(16, &[0, 0]), None); // right behind the block
        assert_eq!(empty_parent(15, &[0, 0]), None); // its last byte
        assert_eq!(empty_parent(u32::MAX, &[0, 0]), None);
        assert_eq!(empty_parent(14, &[200, 0, 1, 0, 0]), None); // the item runs past the end
        assert_eq!(empty_parent(14, &[1, 0, 0, 0]), None); // a length of 1
        assert_eq!(empty_parent(14, &[4, 0, 9, 9]), None); // no closing zero
        assert_eq!(empty_parent(14, &[4, 0, 9, 9, 0]), None); // half of one
        assert_eq!(ranges(&block(1, &[99, 12], &[0, 0])), None); // the parent is checked too
    }
}
