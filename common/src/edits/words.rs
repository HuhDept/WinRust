//! Shared word boundaries for mouse selection, navigation and deletion. Offsets are UTF-8 bytes.
use unicode_segmentation::UnicodeSegmentation;

pub fn grapheme_indices(input: &str) -> impl Iterator<Item = (usize, &str)> {
    input.grapheme_indices(true)
}

pub fn at(query: &str, byte: usize) -> Option<(usize, usize)> {
    query.split_word_bound_indices().find_map(|(start, s)| {
        let end = start + s.len();
        (byte < end).then_some((start, end))
    })
}

pub fn previous(query: &str, caret: usize) -> usize {
    query.split_word_bound_indices().rev().find(|(i, s)| *i < caret && !s.trim().is_empty()).map_or(0, |(i, _)| i)
}

pub fn next(query: &str, caret: usize) -> usize {
    query.split_word_bound_indices().find(|(i, s)| *i > caret && !s.trim().is_empty()).map_or(query.len(), |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_commands_agree_on_spaces_punctuation_and_combining_marks() {
        let q = "мой_файл  cafe\u{301}-2";
        let start = q.find('c').unwrap();
        let end = q.find('-').unwrap();
        assert_eq!(next(q, 0), start);
        assert_eq!(previous(q, start), 0);
        assert_eq!(at(q, start - 1), Some((start - 2, start)));
        assert_eq!(at(q, start + 4), Some((start, end)));
        assert_eq!(next(q, start), end);
        assert_eq!(previous(q, end), start);
        assert_eq!(at(q, end), Some((end, end + 1)));
        assert_eq!(at(q, q.len()), None);
    }
}
