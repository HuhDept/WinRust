//! Store search box input wrapper delegating UTF-16 decoding and editing to `winrust_common::text_field::TextField`.
use winrust_common::text_field::TextField;

const LIMIT: usize = 40;

pub(crate) fn edit(filter: &mut String, pending_high: &mut Option<u16>, unit: u32) -> bool {
    let mut field = TextField::from_parts(std::mem::take(filter), *pending_high);
    let close = match unit {
        27 => {
            let empty = field.text.is_empty();
            field.clear();
            empty
        }
        8 => {
            field.delete_back(false, LIMIT);
            false
        }
        0..=0xFFFF => {
            field.push_utf16(unit as u16, LIMIT);
            false
        }
        _ => {
            field.clear_pending_surrogate();
            false
        }
    };
    *filter = field.text;
    *pending_high = field.high;
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_text(filter: &mut String, pending: &mut Option<u16>, text: &str) {
        for unit in text.encode_utf16() {
            assert!(!edit(filter, pending, unit as u32));
        }
    }

    #[test]
    fn supplementary_and_bmp_are_whole_characters() {
        let (mut filter, mut pending) = (String::new(), None);
        type_text(&mut filter, &mut pending, "普通𠀀😀");
        assert_eq!((filter.as_str(), pending), ("普通𠀀😀", None));
        edit(&mut filter, &mut pending, 8);
        assert_eq!(filter, "普通𠀀");
        edit(&mut filter, &mut pending, 8);
        assert_eq!(filter, "普通");
    }

    #[test]
    fn limit_counts_scalars_not_utf16_units() {
        let (mut filter, mut pending) = ("a".repeat(39), None);
        type_text(&mut filter, &mut pending, "𠀀");
        assert_eq!(filter, format!("{}𠀀", "a".repeat(39)));
        type_text(&mut filter, &mut pending, "😀b");
        assert_eq!((filter.chars().count(), pending), (40, None));
        edit(&mut filter, &mut pending, 8);
        type_text(&mut filter, &mut pending, "😀");
        assert!(filter.ends_with('😀'));
    }

    #[test]
    fn malformed_escape_and_backspace_clear_pending_input() {
        let (mut filter, mut pending) = (String::new(), None);
        edit(&mut filter, &mut pending, 0xDC00);
        edit(&mut filter, &mut pending, 0xD840);
        type_text(&mut filter, &mut pending, "x");
        edit(&mut filter, &mut pending, 0xDC00);
        assert_eq!(filter, "x");
        edit(&mut filter, &mut pending, 0xD840);
        assert!(!edit(&mut filter, &mut pending, 27));
        assert_eq!((filter.as_str(), pending), ("", None));
        assert!(edit(&mut filter, &mut pending, 27));
        type_text(&mut filter, &mut pending, "中");
        edit(&mut filter, &mut pending, 0xD840);
        edit(&mut filter, &mut pending, 8);
        edit(&mut filter, &mut pending, 0xDC00);
        assert_eq!((filter.as_str(), pending), ("", None));
    }
}
