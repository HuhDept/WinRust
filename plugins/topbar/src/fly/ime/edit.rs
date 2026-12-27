//! Keyboard and clipboard actions for the Start search field.
use super::*;
use history::Group;
use std::time::Duration;
use unicode_segmentation::UnicodeSegmentation;
use windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable;

pub(super) fn previous_boundary(query: &str, at: usize) -> usize {
    query.grapheme_indices(true).take_while(|&(i, _)| i < at).last().map_or(0, |(i, _)| i)
}

pub(super) fn next_boundary(query: &str, at: usize) -> usize {
    query.grapheme_indices(true).find(|&(i, _)| i > at).map_or(query.len(), |(i, _)| i)
}

pub(super) fn clear_selection() {
    SELALL.set(false);
    QUERY_ANCHOR.set(None);
}

pub(super) fn move_caret(query: &str, next: usize, extend: bool) {
    let anchor = if SELALL.replace(false) { 0 } else { QUERY_ANCHOR.get().unwrap_or_else(|| query_caret(query)) };
    QUERY_ANCHOR.set((extend && anchor != next).then_some(anchor));
    set_query_caret(query, next);
}

pub(super) fn insert(query: &mut String, text: &str, group: Group) -> bool {
    let selected = selection(query);
    let (start, end) = selected.unwrap_or_else(|| { let at = query_caret(query); (at, at) });
    replace(query, start, end, text, group, selected.is_none())
}

fn replace(query: &mut String, start: usize, end: usize, text: &str, group: Group, extend_group: bool) -> bool {
    if query[start..end] == *text {
        move_caret(query, start + text.len(), false);
        history::break_group();
        return false;
    }
    history::record(query, group, extend_group);
    query.replace_range(start..end, text);
    // The edit can join a base letter or an emoji to a combining sequence after the insertion point.
    let at = start + text.len();
    let caret = if at == 0 { 0 } else { next_boundary(query, at - 1) };
    move_caret(query, caret, false);
    true
}

fn erase(query: &mut String, ctrl: bool, forward: bool) -> bool {
    let (start, end, group) = if let Some((start, end)) = selection(query) {
        (start, end, Group::Single)
    } else {
        let at = query_caret(query);
        match (ctrl, forward) {
            (true, true) => (at, words::next(query, at), Group::Single),
            (true, false) => (words::previous(query, at), at, Group::Single),
            (false, true) => (at, next_boundary(query, at), Group::Delete),
            (false, false) => (previous_boundary(query, at), at, Group::Backspace),
        }
    };
    replace(query, start, end, "", group, true)
}

fn navigate(key: u16, shift: bool, ctrl: bool) -> bool {
    QUERY.with_borrow_mut(|q| {
        if key == VK_DELETE {
            return erase(q, ctrl, true);
        }
        let caret = query_caret(q);
        let range = if shift { None } else { selection(q) };
        let next = match key {
            VK_LEFT if ctrl => words::previous(q, caret),
            VK_RIGHT if ctrl => words::next(q, caret),
            VK_LEFT => range.map_or_else(|| previous_boundary(q, caret), |(start, _)| start),
            VK_RIGHT => range.map_or_else(|| next_boundary(q, caret), |(_, end)| end),
            VK_HOME => 0,
            VK_END => q.len(),
            _ => return false,
        };
        history::break_group();
        move_caret(q, next, shift);
        false
    })
}

fn select_all() {
    history::break_group();
    QUERY.with_borrow(|query| {
        clear_selection();
        SELALL.set(!query.is_empty());
        set_query_caret(query, query.len());
    });
}

pub(in crate::fly) fn clear_query() {
    QUERY.with_borrow_mut(|query| {
        let len = query.len();
        replace(query, 0, len, "", Group::Single, false);
    });
}

pub(in crate::fly) fn query_char(c: u32) -> bool {
    if c == 1 {
        select_all();
        return false;
    }
    QUERY.with_borrow_mut(|q| match c {
        8 | 127 => erase(q, c == 127, false),
        _ => char::from_u32(c).filter(|ch| !ch.is_control()).is_some_and(|ch| {
            insert(q, ch.encode_utf8(&mut [0; 4]), Group::Typing)
        }),
    })
}

pub(super) fn query_paste(text: &str) -> bool {
    let one_line = text.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    let clean: String = one_line.chars().filter(|ch| !ch.is_control()).collect();
    !clean.is_empty() && QUERY.with_borrow_mut(|q| insert(q, &clean, Group::Single))
}

/// Read the clipboard outside every QUERY borrow. Delayed clipboard data can dispatch messages.
pub(super) fn copy_selection(cut: bool, copy: impl FnOnce(&str) -> bool) -> bool {
    let Some((start, end, text)) = QUERY.with_borrow(|q| selection(q).map(|(a, b)| (a, b, q[a..b].to_owned()))) else {
        return false;
    };
    let generation = QUERY_GEN.get();
    if !copy(&text) || !cut || QUERY_GEN.get() != generation {
        return false;
    }
    QUERY.with_borrow_mut(|q| {
        selection(q) == Some((start, end)) && q[start..end] == text && replace(q, start, end, "", Group::Single, false)
    })
}

#[derive(Clone, Copy)]
pub(in crate::fly) enum EditCommand {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

impl EditCommand {
    pub(in crate::fly) fn from_character(c: u32) -> Option<Self> {
        match c {
            1 => Some(Self::SelectAll), // Ctrl+A
            3 => Some(Self::Copy),
            22 => Some(Self::Paste),
            24 => Some(Self::Cut),
            _ => None,
        }
    }
}

pub(in crate::fly) fn can_execute(command: EditCommand) -> bool {
    if composing() { return false }
    match command {
        EditCommand::Undo => history::available(false),
        EditCommand::Redo => history::available(true),
        EditCommand::Cut | EditCommand::Copy | EditCommand::Delete => QUERY.with_borrow(|q| selection(q).is_some()),
        EditCommand::Paste => unsafe { IsClipboardFormatAvailable(crate::hist::CF_UNICODETEXT) != 0 },
        EditCommand::SelectAll => QUERY.with_borrow(|q| !q.is_empty()),
    }
}

fn active_start(hw: HWND) -> bool {
    FH.get() == hw && FLY.get() == Some(Kind::Start) && !composing()
}

unsafe fn execute(hw: HWND, command: EditCommand) -> bool {
    match command {
        EditCommand::Undo => history::restore(false),
        EditCommand::Redo => history::restore(true),
        EditCommand::Cut | EditCommand::Copy => copy_selection(matches!(command, EditCommand::Cut), |text| {
            crate::hist::set_text(hw, text) && active_start(hw)
        }),
        EditCommand::Paste => {
            let generation = QUERY_GEN.get();
            for attempt in 0..3 {
                if let Some(text) = crate::hist::get_text_capped(hw, 256) {
                    return active_start(hw) && QUERY_GEN.get() == generation && query_paste(&text);
                }
                if attempt < 2 { std::thread::sleep(Duration::from_millis(20)); }
            }
            false
        }
        EditCommand::Delete => QUERY.with_borrow_mut(|q| {
            selection(q).is_some() && erase(q, false, true)
        }),
        EditCommand::SelectAll => {
            select_all();
            false
        }
    }
}

pub(in crate::fly) unsafe fn run_edit_command(hw: HWND, command: EditCommand) {
    if !active_start(hw) { return }
    let changed = execute(hw, command);
    if active_start(hw) {
        update(hw, changed);
    }
}

unsafe fn update(hw: HWND, changed: bool) {
    if changed {
        CHOSEN.set(false);
        query_changed(hw);
        repaint_bar();
    }
    InvalidateRect(hw, null(), 0);
}

pub(in crate::fly) unsafe fn search_keydown(hw: HWND, key: u16, lp: LPARAM) -> bool {
    let shift = GetKeyState(VK_SHIFT as i32) < 0;
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    let alt = GetKeyState(VK_MENU as i32) < 0;
    if composing() {
        return matches!(key, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE);
    }
    if alt { return false }
    let command = match (key, ctrl, shift) {
        (VK_Z, true, false) => Some(EditCommand::Undo),
        (VK_Z, true, true) | (VK_Y, true, false) => Some(EditCommand::Redo),
        (VK_INSERT, true, false) => Some(EditCommand::Copy),
        (VK_INSERT, false, true) => Some(EditCommand::Paste),
        (VK_DELETE, false, true) => Some(EditCommand::Cut),
        _ => None,
    };
    if let Some(command) = command {
        if lp & (1 << 30) == 0 { run_edit_command(hw, command); }
        return true;
    }
    if matches!(key, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE) && QUERY.with_borrow(|q| !q.is_empty()) {
        let changed = navigate(key, shift, ctrl);
        update(hw, changed);
        return true;
    }
    false
}

#[cfg(test)]
pub(super) fn query_key(key: u16, shift: bool) -> bool {
    navigate(key, shift, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_and_deletion_keep_graphemes_whole() {
        let text = "Аe\u{301}👩\u{200d}💻Я";
        QUERY.set(text.into());
        navigate(VK_LEFT, false, false);
        navigate(VK_LEFT, true, false);
        assert_eq!(QUERY.with_borrow(|q| selection(q).map(|(a, b)| q[a..b].to_string())), Some("👩\u{200d}💻".into()));
        assert!(query_char(8));
        assert!(query_char(8));
        assert_eq!(QUERY.with_borrow(Clone::clone), "АЯ");
    }

    #[test]
    fn control_arrows_and_deletion_follow_word_boundaries() {
        QUERY.set("один два три".into());
        navigate(VK_LEFT, false, true);
        assert!(query_char(127));
        assert_eq!(QUERY.with_borrow(Clone::clone), "один три");
        navigate(VK_HOME, false, false);
        navigate(VK_RIGHT, true, true);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, "один ".len())));
        assert!(navigate(VK_DELETE, false, true));
        assert_eq!(QUERY.with_borrow(Clone::clone), "три");
    }

    #[test]
    fn undo_groups_typing_restores_selection_and_discards_redo_after_an_edit() {
        QUERY.set("abc".into());
        select_all();
        assert!(query_char('я' as u32));
        assert!(query_char('!' as u32));
        assert!(history::restore(false));
        assert_eq!(QUERY.with_borrow(Clone::clone), "abc");
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 3)));
        assert!(history::restore(true));
        assert_eq!(QUERY.with_borrow(Clone::clone), "я!");
        assert!(history::restore(false));
        assert!(query_paste("замена"));
        assert!(!history::available(true));
        history::clear();
        assert!(!history::available(false));
    }
}
