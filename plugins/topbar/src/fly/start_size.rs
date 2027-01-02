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

fn fit_mode(mode: StartSize, available_px: i32, phone_width: i32) -> StartSize {
    // Scale the entire window as placement does, including the optional Phone Link column.
    if mode == StartSize::WidePins && available_px < sc(WIDE + phone_width) { StartSize::FitPins } else { mode }
}

pub(super) fn place(available_px: i32) {
    let mode = if crate::mac() || crate::start_win7() { StartSize::Default } else { crate::start_prefs::current().size };
    MODE.set(fit_mode(mode, available_px, phone::panel_w()));
    COUNT.set(if mode == StartSize::Default { 0 } else { visible_pin_count(true) });
}

pub(super) fn width() -> i32 {
    if MODE.get() == StartSize::WidePins { WIDE } else { 560 }
}

pub(super) fn columns() -> usize {
    if MODE.get() == StartSize::WidePins { WIDE_COLUMNS } else { GRID_COLS }
}

fn fitted() -> bool { MODE.get() != StartSize::Default && COUNT.get() > 0 }

// The controls start 52 px above the bottom. Allow a 12 px gap above them.
fn footer_space(regular: i32, fit: bool) -> i32 {
    if fit { regular.min(52 + 12) } else { regular }
}

pub(super) fn footer() -> i32 { footer_space(START_FOOT, fitted()) }

fn fit_phone(height: i32, panel_on: impl FnOnce() -> bool) -> i32 {
    // Status text starts at 236 and ends 24 px above the bottom. Keep a 20 px line.
    const MIN_HEIGHT: i32 = 236 + 20 + 24;
    if height < MIN_HEIGHT && panel_on() { MIN_HEIGHT } else { height }
}

fn panel_height(n: usize, cols: usize, chrome: i32, room: i32) -> i32 {
    // Leave Recent and All below the fold. Both are still reachable by scrolling, keys and the letter rail.
    let rows = n.div_ceil(cols) as i32;
    let fixed = chrome + START_HEADER_H + 8;
    (fixed + rows * PIN_H).min(room).max(fixed + PIN_H)
}

pub(super) fn height(room: i32) -> Option<i32> {
    fitted().then(|| {
        let h = panel_height(COUNT.get(), columns(), list_y() + footer(), room);
        fit_phone(h, phone::panel_on)
    })
}

pub(super) unsafe fn refresh(hw: HWND) {
    if MODE.get() == StartSize::Default { return; }
    // Pin changes reach us after the writer has released the pin lock.
    let count = visible_pin_count(true);
    let changed = COUNT.replace(count) != count;
    // Typing can also reveal a hidden search box. The resize helper skips unchanged dimensions.
    resize_state_panel(hw, Kind::Start);
    if changed { clamp_start_scroll(size(Kind::Start).0); }
    InvalidateRect(hw, null(), 0);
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
    fn compact_footer_and_phone_floor_apply_once() {
        for regular in [112, 64] {
            assert_eq!(footer_space(regular, false), regular);
            assert_eq!(footer_space(regular, true), 64);
        }
        assert_eq!(fit_phone(206, || false), 206);
        assert_eq!(fit_phone(206, || true), 280);
        assert_eq!(fit_phone(280, || panic!("unnecessary phone probe")), 280);
    }

    #[test]
    fn short_screens_keep_one_pin_row_between_search_and_footer() {
        for chrome in [78, 130, 192] {
            let minimum = chrome + START_HEADER_H + PIN_H + 8;
            assert_eq!(panel_height(20, 8, chrome, 1), minimum);
            assert_eq!(panel_height(20, 6, chrome, minimum + 1), minimum + 1);
        }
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
    fn wide_mode_includes_phone_column_at_monitor_scale() {
        use StartSize::*;
        let old = SCALE.replace(1.0);
        assert_eq!(fit_mode(WidePins, 1024 - 16, 0), WidePins);
        assert_eq!(fit_mode(WidePins, 1024 - 16, phone::PANEL_W), FitPins);
        SCALE.set(1.5);
        assert_eq!(fit_mode(WidePins, 1280 - 24, 0), WidePins);
        assert_eq!(fit_mode(WidePins, 1280 - 24, phone::PANEL_W), FitPins);
        assert_eq!(fit_mode(WidePins, 1583, phone::PANEL_W), FitPins);
        assert_eq!(fit_mode(WidePins, 1584, phone::PANEL_W), WidePins);
        assert_eq!(fit_mode(Default, 1024, phone::PANEL_W), Default);
        SCALE.set(old);
    }
}
