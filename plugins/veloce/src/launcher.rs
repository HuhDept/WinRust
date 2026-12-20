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

/// Columns and visible rows of the "all apps" grid.
pub const GRID_COLS: usize = 5;
pub const GRID_ROWS: usize = 4;

/// The selection after an arrow key in a grid of `len` cells, `cols` wide: left/right by one (wrapping), up/down by a
/// row (staying put at the top or bottom edge).
pub fn grid_move(sel: usize, len: usize, cols: usize, dx: i32, dy: i32) -> usize {
    if len == 0 || cols == 0 {
        return 0;
    }
    if dx != 0 {
        return move_selection(sel, len, dx);
    }
    let next = sel as i64 + dy as i64 * cols as i64;
    if next < 0 || next >= len as i64 { sel.min(len - 1) } else { next as usize }
}

/// The highest first visible row: the last rows fill the view.
pub fn max_scroll(len: usize, cols: usize, rows: usize) -> usize {
    len.div_ceil(cols.max(1)).saturating_sub(rows)
}

/// The first visible row once `sel` is brought into view.
pub fn scroll_to(sel: usize, scroll: usize, cols: usize, rows: usize) -> usize {
    let row = sel / cols.max(1);
    if row < scroll {
        row
    } else if row >= scroll + rows {
        row + 1 - rows
    } else {
        scroll
    }
}

/// All apps by name, for the grid before anything is typed. `names` in any order; returns their indexes.
pub fn by_name(names: &[&str]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..names.len()).collect();
    idx.sort_by_key(|&i| names[i].to_lowercase());
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_keys_and_scrolling() {
        // 12 apps, 5 wide: rows 0-4, 5-9, 10-11
        assert_eq!(grid_move(0, 12, 5, 1, 0), 1);
        assert_eq!(grid_move(11, 12, 5, 1, 0), 0);
        assert_eq!(grid_move(2, 12, 5, 0, 1), 7);
        assert_eq!(grid_move(7, 12, 5, 0, 1), 7, "no cell below: stays");
        assert_eq!(grid_move(2, 12, 5, 0, -1), 2, "top row: stays");
        assert_eq!(grid_move(3, 0, 5, 0, 1), 0);
        assert_eq!(max_scroll(12, 5, 2), 1);
        assert_eq!(max_scroll(12, 5, 4), 0);
        assert_eq!(scroll_to(11, 0, 5, 2), 1);
        assert_eq!(scroll_to(0, 1, 5, 2), 0);
        assert_eq!(scroll_to(6, 1, 5, 2), 1);
    }

    #[test]
    fn all_apps_by_name() {
        assert_eq!(by_name(&["Paint", "calculator", "Chrome", "alarms"]), [3, 1, 2, 0]);
    }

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
