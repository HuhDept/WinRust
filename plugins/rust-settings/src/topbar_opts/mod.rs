//! Topbar %APPDATA% option files (`topbar-*.txt` and `bar-clock.txt`) read/written directly by rust-settings.
//! `%APPDATA%` is user-writable even when topbar runs elevated, so no ACL changes are needed.

use super::*;

pub(crate) mod barmenu_ui; pub(crate) mod cards; pub(crate) mod editors;
mod flags;
mod io;
pub(crate) mod position_ui;
pub(crate) mod preview;
mod preview_buttons;
pub(crate) mod enhancements;
pub(crate) mod tiler;
pub(crate) mod sections;
mod sections_more; mod start_icon;
#[cfg(test)]
mod opt_tests;

pub(crate) use cards::{card_at, card_count, card_rect, click_card, close_view, go_cards, home_max_scroll, is_home, open_view, page_title, paint_home, refresh_index, subtitle, with_index};
pub(crate) use flags::{flag_fn, toggle_flag};
use flags::FLAGS;
#[cfg(test)]
use flags::flag_state;
pub(crate) use io::reload_topbar;
use io::{
    ClockFormat, HIDE_SLIDE_FILE, START_POWER_FLAG_BASE, appdata_dir,
    clock_format, hide_slide_index, island_hud_on, island_rest, read_opt,
    set_clock_format, start_power_shown_in, toggle_start_power_in, write_opt, write_opt_in,
};
#[cfg(test)]
use io::{HIDE_START_POWER_FILE, alerts_enabled, read_opt_in, resolve_island_rest};

pub(crate) fn choice_value<const ID: u8>() -> String {
    let (mut list, cur) = choices(ID);
    cur.filter(|&i| i < list.len()).map(|i| list.swap_remove(i)).unwrap_or_default()
}

pub(crate) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    if matches!(id, 80..=84) { return enhancements::choices(id); }
    sections::choices(id)
}

pub(crate) fn choose(owner: HWND, id: u8, i: usize) {
    if matches!(id, 80..=84) { return enhancements::choose(id, i); }
    sections::choose(owner, id, i);
}

pub(crate) fn rows() -> Vec<Row> {
    sections::rows_for(cards::current_view())
}
