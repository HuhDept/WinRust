//! The launcher's own logic: editing the query, moving the selection, the list shown before anything is typed.
//! Pure, tested. Matching apps by name is `winrust_common::apps` (shared with rust-search and topbar's Start); the
//! flyout window is `popup.rs`, its layout `flyout::launcher_scene`.

/// How many apps the launcher lists.
pub const MAX_ROWS: usize = 8;

/// Adds a typed character; control characters (Backspace, Enter, Esc arrive as characters too) are ignored.
pub fn type_char(query: &mut String, c: char) -> bool {
    if c.is_control() {
        return false;
    }
    query.push(c);
    true
}

/// Backspace: one character, or with Ctrl the last word and the spaces after it.
pub fn backspace(query: &mut String, word: bool) -> bool {
    if query.is_empty() {
        return false;
    }
    if !word {
        query.pop();
        return true;
    }
    let kept = query.trim_end().trim_end_matches(|c: char| !c.is_whitespace()).len();
    query.truncate(kept);
    true
}

/// The selection after moving `delta` rows in a list of `len`, wrapping at both ends.
pub fn move_selection(sel: usize, len: usize, delta: i32) -> usize {
    if len == 0 {
        return 0;
    }
    (sel as i64 + delta as i64).rem_euclid(len as i64) as usize
}

/// What the launcher shows before anything is typed: the most launched apps, then by name, at most `n`.
/// `items` are (name, launches); returns their indexes.
pub fn most_used(items: &[(&str, u32)], n: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..items.len()).collect();
    idx.sort_by(|&a, &b| {
        let (na, ua) = items[a];
        let (nb, ub) = items[b];
        ub.cmp(&ua).then_with(|| na.to_lowercase().cmp(&nb.to_lowercase()))
    });
    idx.truncate(n);
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_and_control_chars() {
        let mut q = String::new();
        assert!(type_char(&mut q, 'v'));
        assert!(type_char(&mut q, 'ж'));
        assert!(!type_char(&mut q, '\u{8}'), "Backspace as a character");
        assert!(!type_char(&mut q, '\r'));
        assert_eq!(q, "vж");
    }

    #[test]
    fn backspace_by_char_and_word() {
        let mut q = "visual studio  ".to_string();
        assert!(backspace(&mut q, true));
        assert_eq!(q, "visual ");
        assert!(backspace(&mut q, false));
        assert_eq!(q, "visual");
        assert!(backspace(&mut q, true));
        assert_eq!(q, "");
        assert!(!backspace(&mut q, false), "nothing to delete");
        let mut q = "коды".to_string();
        backspace(&mut q, false);
        assert_eq!(q, "код", "a whole character, not a byte");
    }

    #[test]
    fn selection_wraps() {
        assert_eq!(move_selection(0, 5, 1), 1);
        assert_eq!(move_selection(4, 5, 1), 0);
        assert_eq!(move_selection(0, 5, -1), 4);
        assert_eq!(move_selection(3, 0, 1), 0);
    }

    #[test]
    fn most_used_first_then_by_name() {
        let items = [("Notepad", 3), ("calculator", 0), ("Chrome", 12), ("Paint", 3), ("Alarms", 0)];
        assert_eq!(most_used(&items, 4), [2, 0, 3, 4]);
        assert_eq!(most_used(&items, 10).len(), 5);
        assert!(most_used(&[], 8).is_empty());
    }
}
