//! topbar: independent mouse-hover highlight gating for the Alt+Tab grid.
//!
//! Hovering never changes the Tab-focused selection (only Alt+Tab and clicks do).
//! While Tab is held down during Alt+Tab, hover highlight stays disabled; releasing Tab
//! enables it so moving the pointer highlights the card under it independently.

use super::*;

pub(super) fn can_hover(enabled: bool, initial_pt: Option<(i32, i32)>, cur: (i32, i32), slack: i32) -> bool {
    enabled && !initial_pt.is_some_and(|p| nudged(p, cur, slack))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_is_blocked_until_tab_is_released() {
        assert!(!can_hover(false, None, (200, 200), 10));
        assert!(!can_hover(false, Some((100, 100)), (200, 200), 10));
    }

    #[test]
    fn hover_waits_for_real_pointer_move_after_tab_release() {
        assert!(!can_hover(true, Some((100, 100)), (105, 104), 10));
        assert!(can_hover(true, Some((100, 100)), (112, 100), 10));
        assert!(can_hover(true, None, (100, 100), 10));
    }
}
