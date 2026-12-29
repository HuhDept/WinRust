//! Made-up contents of the panels for pictures (`menubar::pictures`): nothing of this PC is in them.

use super::*;
pub(crate) use super::draw::picture;

pub(crate) fn notes() {
    let note = |id, app: &str, text: &str| crate::notif::Note { id, app: app.into(), text: text.into(), aumid: String::new() };
    *crate::notif::LIST.lock().unwrap() = Some(vec![note(1, "Mail", "Lunch on Friday?"), note(2, "Calendar", "Team meeting in 10 minutes"), note(3, "Photos", "Your album is ready")]);
    CAL_NOTES.set(true);
    reset_notes();
    refresh_calendar();
}

pub(crate) fn calendar() {
    CAL_NOTES.set(false);
    crate::options::opt_vals()[Opt::CalNoReminders as usize].store(1, Relaxed);
    CAL.set((2026, 6));
    refresh_calendar();
}

pub(crate) fn menu() {
    MITEMS.set(["Open", "New window", "Keep in Dock", "Close"].map(MItem::new).into());
}

pub(crate) fn corner(k: Kind) -> i32 { draw::glass_radius(k) }
pub(crate) fn wide_high(k: Kind) -> (i32, i32) { (sc(size(k).0), sc(size(k).1)) }

pub(crate) fn start() {
    let names = ["Calculator", "Camera", "Clock", "Drawing", "Files", "Games", "Holiday", "Letters", "Mail", "Map", "Music", "Notes", "Paint", "Photos", "Recipes", "Songs", "Terminal", "Travel", "Video", "Weather"];
    *APPS.lock().unwrap() = names.map(|n| start::made_up(n)).into();
    APPS_GEN.fetch_add(1, Release);
}
