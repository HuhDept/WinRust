//! rust-explorer: the NTFS marks of an item — compressed and encrypted — that colour its name.
//!
//! Windows Explorer paints compressed files and folders in blue and encrypted ones in green. The marks are
//! bits of the attribute word every listing already reads (`FILE_ATTRIBUTE_COMPRESSED`, `FILE_ATTRIBUTE_ENCRYPTED`),
//! so filling them into a row costs no extra call. Only NTFS sets these bits: FAT, exFAT and shares that
//! do not report them simply carry no mark and keep their usual colour.

/// `FILE_ATTRIBUTE_COMPRESSED` (0x800): the file or folder is compressed on disk.
pub(crate) const ATTR_COMPRESSED: u32 = 0x0000_0800;
/// `FILE_ATTRIBUTE_ENCRYPTED` (0x4000): the file or folder is encrypted (EFS).
pub(crate) const ATTR_ENCRYPTED: u32 = 0x0000_4000;

pub(crate) const NONE: u8 = 0; // no mark: the name keeps its usual colour
pub(crate) const COMPRESSED: u8 = 1; // painted blue, as Explorer does
pub(crate) const ENCRYPTED: u8 = 2; // painted green, as Explorer does; wins when both marks are set

/// The mark of the bits of `std::os::windows::fs::MetadataExt::file_attributes`: an item that is compressed
/// and encrypted at once shows as encrypted, the way Explorer colours it.
pub(crate) fn state(attrs: u32) -> u8 {
    if attrs & ATTR_ENCRYPTED != 0 { ENCRYPTED } else if attrs & ATTR_COMPRESSED != 0 { COMPRESSED } else { NONE }
}

/// The name colour of a marked row, as Explorer colours it: blue for compressed, green for encrypted,
/// deep on light surfaces and bright on dark ones so every style stays readable. None: keep the usual colour.
pub(crate) fn ink(st: u8, light: bool) -> Option<u32> {
    use winrust_common::style::rgb;
    Some(match st {
        COMPRESSED => if light { rgb(0, 96, 176) } else { rgb(96, 165, 250) },
        ENCRYPTED => if light { rgb(0, 112, 52) } else { rgb(96, 200, 128) },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_items_carry_no_mark() {
        // plain, archive, archive+directory, archive+reparse point
        for attrs in [0, 0x20, 0x20 | 0x10, 0x20 | 0x400] {
            assert_eq!(state(attrs), NONE);
        }
    }

    #[test]
    fn the_two_marks_are_told_apart() {
        assert_eq!(state(ATTR_COMPRESSED), COMPRESSED);
        assert_eq!(state(ATTR_ENCRYPTED), ENCRYPTED);
        // the marks sit among the other bits of a real attribute word: Archive | Compressed, Archive | Encrypted
        assert_eq!(state(0x20 | ATTR_COMPRESSED), COMPRESSED);
        assert_eq!(state(0x20 | ATTR_ENCRYPTED), ENCRYPTED);
    }

    #[test]
    fn encrypted_wins_when_an_item_is_both() {
        assert_eq!(state(ATTR_COMPRESSED | ATTR_ENCRYPTED), ENCRYPTED);
    }

    #[test]
    fn the_inks_follow_the_mark_and_the_surface() {
        use winrust_common::style::rgb;
        assert_eq!(ink(COMPRESSED, true), Some(rgb(0, 96, 176)));
        assert_eq!(ink(ENCRYPTED, true), Some(rgb(0, 112, 52)));
        assert_eq!(ink(COMPRESSED, false), Some(rgb(96, 165, 250)));
        assert_eq!(ink(ENCRYPTED, false), Some(rgb(96, 200, 128)));
        assert_eq!(ink(NONE, true), None);
        assert_eq!(ink(NONE, false), None);
    }
}
