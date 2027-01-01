//! Selection changes in the open Alt+Tab grid.
use super::*;

pub(super) unsafe fn step(sw: HWND, back: bool, by_row: bool) {
    let (old, new) = SW.with_borrow_mut(|(wins, i)| {
        let old = *i;
        let n = wins.len();
        *i = if by_row {
            SW_CARDS.with_borrow(|(cards, _)| adjacent(cards, old, back))
        } else if back { (old + n - 1) % n } else { (old + 1) % n };
        (old, *i)
    });
    switcher_hover::cancel(sw);
    if old != new { invalidate_sw_cards(sw, &[Some(old), Some(new)]); }
}

fn adjacent(cards: &[RECT], current: usize, up: bool) -> usize {
    let Some(here) = cards.get(current) else { return current };
    let n = cards.len();
    let mut tops: Vec<i32> = cards.iter().map(|r| r.top).collect();
    tops.sort_unstable();
    tops.dedup();
    let row = tops.iter().position(|&t| t == here.top).unwrap();
    // One row: move sideways, as Left/Right do. Several rows: wrap at the first and last row.
    if tops.len() == 1 { return if up { (current + n - 1) % n } else { (current + 1) % n }; }
    let dest = if up {
        if row == 0 { *tops.last().unwrap() } else { tops[row - 1] }
    } else {
        tops.get(row + 1).copied().unwrap_or(tops[0])
    };
    // Cards have equal width. On a half-column tie prefer right going down, left going up.
    cards.iter().enumerate()
        .filter(|(_, r)| r.top == dest)
        .min_by_key(|(_, r)| (r.left.abs_diff(here.left), (r.left < here.left) != up))
        .map_or(current, |(i, _)| i)
}

/// Ignore hidden helper windows (common with Qt / Chromium) but respect modal dialogs.
unsafe fn active_popup(w: HWND) -> HWND {
    let owner = GetAncestor(w, GA_ROOTOWNER);
    let popup = GetLastActivePopup(if IsWindowEnabled(w) == 0 { owner } else { w });
    if popup != w && !popup.is_null() && IsWindowVisible(popup) != 0
        && IsWindowEnabled(popup) != 0
        && GetWindowLongW(popup, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE == 0
        && GetAncestor(popup, GA_ROOTOWNER) == owner
    { popup } else { w }
}

/// Submit the foreground change here. Queuing it behind a busy app on the switch
/// worker would let the next Alt+Tab run against the previous foreground again.
pub(super) unsafe fn switch_to_card(w: HWND) {
    let target = active_popup(w);
    if GetForegroundWindow() == target && !crate::activate::needs_restore(target) { return; }
    let mut pid = 0;
    GetWindowThreadProcessId(target, &mut pid);
    if pid != 0 { AllowSetForegroundWindow(pid); }
    // Keep slow cross-thread restores off the bar thread. Windows preserves
    // WPF_RESTORETOMAXIMIZED, and the bar remembers windows it minimized itself.
    if crate::activate::needs_restore(w) { restore_card(w); }
    if target != w && crate::activate::needs_restore(target) { restore_card(target); }
    if SetForegroundWindow(target) == 0 || crate::activate::parked(target) {
        bring(target); // also unparks a window SetForegroundWindow accepted while invisible (#4134)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_arrows_follow_centered_rows() {
        let (cards, _, _) = thumbs::grid(7, 430, 300, 100, 80, 10);
        assert_eq!([0, 1, 2, 3].map(|i| adjacent(&cards, i, false)), [4, 5, 6, 6]);
        assert_eq!([4, 5, 6].map(|i| adjacent(&cards, i, true)), [0, 1, 2]);
    }

    #[test]
    fn vertical_arrows_wrap_at_the_top_and_bottom_rows() {
        let (cards, _, _) = thumbs::grid(7, 430, 300, 100, 80, 10);
        assert_eq!(adjacent(&cards, 6, false), 3); // bottom row wraps to the top, nearest column
        assert_eq!(adjacent(&cards, 0, true), 4); // top row wraps to the centered last one
        let (cards, _, _) = thumbs::grid(9, 320, 300, 100, 80, 10);
        assert_eq!(adjacent(&cards, 1, false), 4);
        assert_eq!(adjacent(&cards, 7, true), 4);
        assert_eq!(adjacent(&cards, 1, true), 7); // wraps to the bottom row
        assert_eq!(adjacent(&cards, 7, false), 1); // wraps to the top row
        assert_eq!(adjacent(&cards[..3], 1, false), 2);
        assert_eq!(adjacent(&cards[..3], 1, true), 0); // a single row wraps sideways
        assert_eq!(adjacent(&[], 0, true), 0);
    }
}
