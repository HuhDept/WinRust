//! Remember only the last Alt+Tab handoff. A minimized source can sink to the
//! bottom of the Z-order before the next Alt+Tab.
use super::*;

thread_local! {
    static LAST: Cell<Option<(HWND, HWND)>> = const { Cell::new(None) };
}

pub(super) fn remember(from: HWND, to: HWND) {
    if from != to && SW.with_borrow(|(cards, _)| cards.contains(&from)) {
        LAST.set(Some((from, to)));
    }
}

pub(super) fn order(wins: &[(HWND, bool)], front: HWND) -> Vec<HWND> {
    let mut cards = alt_order::switcher_order(wins, Some(front));
    alt_order::keep_previous(&mut cards, front, LAST.get());
    cards
}

pub(crate) fn foreground(w: HWND) {
    if w != SWWND.get() && LAST.get().is_some_and(|(_, to)| w != to) {
        LAST.set(None);
    }
}

pub(crate) fn forget(w: HWND) {
    if LAST.get().is_some_and(|(from, to)| from == w || to == w) {
        LAST.set(None);
    }
}
