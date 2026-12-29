//! The notifications in a panel of their own, opened from the bell of the Oxid style. It is the calendar's panel with that
//! part alone, as the island's month is: cards, reading, the wheel and the clicks are the same code.

use super::*;

/// The rows it shows before it scrolls: it has the screen for itself.
const ROWS: usize = 6;

/// The calendar's panel is, or was last, the notifications alone.
pub(crate) fn notes_only() -> bool { CAL_NOTES.get() }

pub(crate) fn notes_open() -> bool { is_open(Kind::Cal) && CAL_NOTES.get() }

/// There is a bell for them: the calendar goes without.
pub(super) fn apart() -> bool { crate::mac_dock() && i18n::style::glass_cfg().bell }

/// The cards in view.
pub(super) fn rows() -> usize { if CAL_NOTES.get() { ROWS } else { crate::notif::ROWS } }

/// The place of its parts: the list from its top edge on.
pub(super) fn metrics(count: usize, reading: bool) -> CalMetrics {
    let (top, note_h) = (4, notes_height(count, reading));
    CalMetrics { clock_h: 0, rem_y: 0, rem_h: 0, note_y: top, note_h, total_h: top + note_h, show_clock: false, show_rem: false, show_notifs: true }
}

/// A click on the bell, or its key: opens them, and a second time closes them.
pub(crate) fn toggle_notes() {
    let (deact, was) = (DEACT.replace((None, 0)), CAL_NOTES.get() && !CAL_MINI.get());
    let alive = !FH.get().is_null() && unsafe { IsWindow(FH.get()) } != 0;
    let shown = FLY.get().filter(|&k| k != Kind::Cal || was); // the calendar in its place does not count
    if panel::should_suppress_toggle_click(shown, alive, deact, Kind::Cal, !was, unsafe { now_ms() }) { return; }
    let open = is_open(Kind::Cal);
    if open { close(); }
    if open && was { return; }
    CAL_MINI.set(false);
    CAL_NOTES.set(true);
    open_panel(Kind::Cal, None);
    if !is_open(Kind::Cal) { CAL_NOTES.set(false); }
}

#[test]
fn the_panel_has_the_notifications_and_nothing_else() {
    let note = |id| crate::notif::Note { id, app: format!("App {id}"), text: "Text".into(), aumid: String::new() };
    let was = crate::notif::LIST.lock().unwrap().replace((1..=9).map(note).collect());
    CAL_NOTES.set(true);
    reset_notes();
    refresh_calendar();
    let (w, h) = size(Kind::Cal);
    let hits = rects(Kind::Cal);
    assert_eq!(hits.iter().filter(|(_, a)| matches!(a, Act::NoteOpen(_))).count(), ROWS);
    assert!(hits.iter().all(|(r, a)| matches!(a, Act::NoteClear | Act::NoteOpen(_) | Act::Note(_)) && r.top >= 0 && r.bottom <= sc(h) && r.right <= sc(w)));
    CAL_NOTES.set(false);
    refresh_calendar();
    assert!(rects(Kind::Cal).iter().any(|(_, a)| *a == Act::CalToday));
    i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
    if apart() { assert!(!cal_metrics().show_notifs); } // the bell has them
    *crate::notif::LIST.lock().unwrap() = was;
}
