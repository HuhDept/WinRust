//! Optional Windows Start sizes. Keep the normal scrollable page, with its first viewport fitted to pins.
use super::*;
use winrust_common::startmenu::StartSize;

const WIDE: i32 = 832;
const WIDE_COLUMNS: usize = 8;

thread_local! {
    // Width is chosen at placement time so an open menu does not jump sideways as pins change.
    static MODE: Cell<StartSize> = const { Cell::new(StartSize::Default) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn fit_mode(mode: StartSize, room: i32, wide: i32) -> StartSize {
    if mode == StartSize::WidePins && room < wide { StartSize::FitPins } else { mode }
}

pub(super) fn place(available_px: i32) {
    let mode = if crate::mac() || crate::start_win7() { StartSize::Default } else { crate::start_prefs::current().size };
    MODE.set(fit_mode(mode, available_px, sc(WIDE)));
    COUNT.set(if mode == StartSize::Default { 0 } else { visible_pin_count(true) });
}

pub(super) fn width() -> i32 {
    if MODE.get() == StartSize::WidePins { WIDE } else { 560 }
}

pub(super) fn columns() -> usize {
    if MODE.get() == StartSize::WidePins { WIDE_COLUMNS } else { GRID_COLS }
}

fn fitted() -> bool { MODE.get() != StartSize::Default && COUNT.get() > 0 }

pub(super) fn footer() -> i32 { if fitted() { 64 } else { START_FOOT } }

fn panel_height(n: usize, cols: usize, chrome: i32, room: i32) -> i32 {
    // Leave Recent and All below the fold. Both are still reachable by scrolling, keys and the letter rail.
    let rows = n.div_ceil(cols) as i32;
    (chrome + START_HEADER_H + rows * PIN_H + 8).min(room).max(1)
}

pub(super) fn height(room: i32) -> Option<i32> {
    fitted().then(|| panel_height(COUNT.get(), columns(), list_y() + footer(), room))
}

pub(super) unsafe fn refresh(hw: HWND) {
    if MODE.get() == StartSize::Default { return; }
    // Called before painting, outside drag/layout code that can hold the pin lock.
    let count = visible_pin_count(true);
    let changed = COUNT.replace(count) != count;
    // Typing can also reveal a hidden search box. The resize helper skips unchanged dimensions.
    resize_state_panel(hw, Kind::Start);
    if changed { clamp_start_scroll(width()); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_changes_only_at_row_boundaries_and_fits_the_monitor() {
        let h = |n, cols| panel_height(n, cols, 130, 1000);
        assert_eq!(h(20, 8), h(24, 8));
        assert_eq!(h(25, 8) - h(24, 8), PIN_H);
        assert_eq!(h(20, 6), h(25, 8));
        assert_eq!(panel_height(100, 8, 130, 475), 475);
    }

    #[test]
    fn empty_pinned_page_uses_the_standard_height_and_footer() {
        MODE.set(StartSize::WidePins);
        COUNT.set(0);
        assert_eq!(height(900), None);
        assert_eq!(footer(), START_FOOT);
        assert_eq!(columns(), 8);
        MODE.set(StartSize::Default);
        assert_eq!(columns(), GRID_COLS);
    }

    #[test]
    fn wide_mode_falls_back_when_scaled_menu_would_not_fit() {
        assert_eq!(fit_mode(StartSize::WidePins, 1247, 1248), StartSize::FitPins);
        assert_eq!(fit_mode(StartSize::WidePins, 1248, 1248), StartSize::WidePins);
        assert_eq!(fit_mode(StartSize::Default, 1248, 1248), StartSize::Default);
    }
}
