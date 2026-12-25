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

/// The name a dock pin is listed under in the launcher: WinRust's programs and the common browsers and tools by their
/// usual names, any other program by its file name (`own` is the name the app list gives a Store app id; `None` for a
/// program).
pub fn pin_name(spec: &str, own: Option<&str>) -> String {
    if let Some(n) = own {
        return n.to_string();
    }
    let file = spec.rsplit(['\\', '/']).next().unwrap_or(spec).trim();
    let stem = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
    let known = match stem.to_lowercase().as_str() {
        "rust-explorer" => "Rust Explorer",
        "rtaskmgr-win32" => "Task Manager (Rust)",
        "rust-settings" => "WinRust Settings",
        "rs-launcher" => "WinRust Search",
        "wiztree" => "WizTree",
        "photoview" => "Photo View",
        "msedge" => "Microsoft Edge",
        "chrome" => "Google Chrome",
        "firefox" => "Firefox",
        "code" => "Visual Studio Code",
        "wt" | "windowsterminal" => "Terminal",
        "notepad" => "Notepad",
        "explorer" => "File Explorer",
        "taskmgr" => "Task Manager",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let mut c = stem.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The list before anything is typed: the apps the user started (most first), then the dock's pins not among them;
/// the apps by name only when neither gives anything. `apps` are (name, launches), `pins` names; returns
/// (from apps, index) or (from pins, index), at most `n`.
pub fn start_list(apps: &[(&str, u32)], pins: &[&str], n: usize) -> Vec<(bool, usize)> {
    let mut out: Vec<(bool, usize)> =
        most_used(apps, n).into_iter().filter(|&i| apps[i].1 > 0).map(|i| (true, i)).collect();
    for (k, p) in pins.iter().enumerate() {
        if out.len() >= n {
            break;
        }
        let listed = |name: &str| name.eq_ignore_ascii_case(p);
        if out.iter().any(|&(from_apps, i)| if from_apps { listed(apps[i].0) } else { listed(pins[i]) }) {
            continue;
        }
        out.push((false, k));
    }
    if out.is_empty() {
        out = most_used(apps, n).into_iter().map(|i| (true, i)).collect();
    }
    out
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
    fn pins_get_their_usual_names() {
        assert_eq!(pin_name(r"C:\Program Files\rust-explorer\rust-explorer.exe", None), "Rust Explorer");
        assert_eq!(pin_name("msedge.exe", None), "Microsoft Edge");
        assert_eq!(pin_name(r"D:\Tools\putty.exe", None), "Putty");
        assert_eq!(pin_name("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", Some("Calculator")), "Calculator");
    }

    #[test]
    fn the_start_list_is_used_apps_then_pins() {
        let apps = [("Administrative Tools", 0), ("Visual Studio 2022", 9), ("Microsoft Edge", 2), ("Run", 1)];
        let pins = ["Rust Explorer", "Microsoft Edge", "WinRust Settings"];
        assert_eq!(start_list(&apps, &pins, 8), [(true, 1), (true, 2), (true, 3), (false, 0), (false, 2)]);
        assert_eq!(start_list(&apps, &pins, 2), [(true, 1), (true, 2)]);
        // nothing used and nothing pinned: the apps by name, so the list is not empty
        let fresh = [("B", 0), ("A", 0)];
        assert_eq!(start_list(&fresh, &[], 8), [(true, 1), (true, 0)]);
        assert_eq!(start_list(&fresh, &["Rust Explorer"], 8), [(false, 0)]);
    }

    #[test]
    fn most_used_first_then_by_name() {
        let items = [("Notepad", 3), ("calculator", 0), ("Chrome", 12), ("Paint", 3), ("Alarms", 0)];
        assert_eq!(most_used(&items, 4), [2, 0, 3, 4]);
        assert_eq!(most_used(&items, 10).len(), 5);
        assert!(most_used(&[], 8).is_empty());
    }
}
