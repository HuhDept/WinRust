//! Main-bar hover timing and continuous preview-scrubbing state.

use crate::*;

thread_local! {
    static SCRUB_ARMED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn scrub_armed() -> bool { SCRUB_ARMED.get() }
pub(super) fn arm_scrub(on: bool) { SCRUB_ARMED.set(on); }

/// Updates continuous scrubbing state on hover transitions across a single bar: inter-button gaps (`NONE`)
/// keep eligibility alive while the popup stays open; leaving the bar or moving onto non-running items resets it.
pub(crate) fn step_scrub(was_eligible: bool, h: i32, has_windows: bool, preview_open: bool, reused: bool) -> (bool, bool) {
    if !preview_open { return (false, false); }
    if reused { return (true, false); }
    if h == NONE { return (was_eligible, false); }
    if h > 0 && has_windows { (was_eligible, was_eligible) } else { (false, false) }
}

/// How long the pointer rests on a button, in ms: until its previews or its tip, and in the Mac dock, where that is the
/// app's name, from the name to the previews. By PreviewDelay: 0 normal, 1 short, 2 long, 3 immediately.
pub(crate) fn hover_ms(delay: u32, dock: bool) -> (u32, u32) {
    match (delay, dock) {
        (3, false) => (60, 0),
        (3, true) => (50, 120),
        (1, false) => (200, 0),
        (1, true) => (200, 200),
        (2, false) => (900, 0),
        (2, true) => (600, 1400),
        (_, false) => (450, 0),
        (_, true) => (380, 900),
    }
}

/// Hover wait before switching previews to another running button while a preview popup is already open:
/// keeps scrubbing brisk without hijacking diagonal exits toward the open popup.
pub(crate) fn preview_hover_ms(delay: u32, dock: bool, scrubbing: bool) -> u32 {
    if scrubbing && !dock {
        match delay {
            3 => 40,
            1 => 70,
            2 => 130,
            _ => 90,
        }
    } else {
        hover_ms(delay, dock).0
    }
}

pub(super) fn button_has_windows(h: i32) -> bool {
    h > 0 && BTNS.with_borrow(|b| b.get(h as usize).is_some_and(|btn| !btn.wins.is_empty()))
}

#[cfg(test)]
#[test]
fn hover_delay_is_unchanged_by_default_and_ordered() {
    assert_eq!(hover_ms(3, false), (60, 0));
    assert_eq!(hover_ms(3, true), (50, 120));
    assert_eq!(hover_ms(0, false), (450, 0));
    assert_eq!(hover_ms(0, true), (380, 900));
    assert_eq!(hover_ms(7, true), hover_ms(0, true)); // an unknown value in the file
    for dock in [false, true] {
        let total = |delay| { let (first, then) = hover_ms(delay, dock); first + then };
        assert!(total(3) < total(1) && total(1) < total(0) && total(0) < total(2));
    }
    for delay in [0, 1, 2, 3, 7] {
        assert_eq!(preview_hover_ms(delay, false, false), hover_ms(delay, false).0);
        assert_eq!(preview_hover_ms(delay, true, false), hover_ms(delay, true).0);
        assert_eq!(preview_hover_ms(delay, true, true), hover_ms(delay, true).0);
        assert!(preview_hover_ms(delay, false, true) < hover_ms(delay, false).0);
    }
    assert_eq!([3, 1, 0, 2].map(|d| preview_hover_ms(d, false, true)), [40, 70, 90, 130]);
    // Scrubbing requires continuous travel across running buttons/inter-button gaps while open.
    assert_eq!(step_scrub(true, NONE, false, true, false), (true, false));
    assert_eq!(step_scrub(true, 2, true, true, false), (true, true));
    assert_eq!(step_scrub(true, 2, false, true, false), (false, false));
    assert_eq!(step_scrub(true, 0, false, true, false), (false, false));
    assert_eq!(step_scrub(false, 2, true, true, false), (false, false));
    assert_eq!(step_scrub(false, 1, true, true, true), (true, false));
    assert_eq!(step_scrub(true, 2, true, false, false), (false, false));
}
