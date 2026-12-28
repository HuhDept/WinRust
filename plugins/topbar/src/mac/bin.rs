//! topbar: the Recycle Bin at the right end of the Oxid dock, as the Trash is on a Mac.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicIsize};

static ICONS: [AtomicIsize; 2] = [const { AtomicIsize::new(0) }; 2]; // empty, full
static FULL: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! { pub(crate) static TEST_ON: Cell<bool> = const { Cell::new(false) }; }

/// It stands on the main dock only.
fn shown() -> bool {
    #[cfg(test)]
    return TEST_ON.get() && !second::lent(); // not this PC's own setting
    #[cfg(not(test))]
    return opt(Opt::RecycleBin) != 0 && !second::lent();
}

/// The px it takes behind the apps, with the air of its divider.
pub(crate) fn room() -> i32 {
    if shown() { cell() + divider_room() } else { 0 }
}

/// Its left and right edges on the dock laid out as `l`.
pub(crate) fn at(l: &Layout) -> Option<(i32, i32)> {
    let end = l.apps.0 - divider_room();
    shown().then(|| (end - cell(), end))
}

/// Its middle along the dock (for its label and menu).
pub(crate) fn cx(l: &Layout) -> i32 {
    at(l).map_or(l.apps.0, |(a, b)| (a + b) / 2)
}

/// The picture for what is in it now; null until it was read.
pub(super) fn icon() -> HICON {
    let ic = ICONS[FULL.load(Relaxed) as usize].load(Relaxed);
    if ic == 0 { look(); }
    ic as HICON
}

/// Every few seconds: whether something is in it.
pub(crate) fn tick() {
    if shown() && mac_dock() && TICK.get().is_multiple_of(3) { look(); }
}

/// Reads the pictures and the state away from the bar's thread: a large bin takes a while.
fn look() {
    use windows_sys::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW, SIID_RECYCLER, SIID_RECYCLERFULL};
    static BUSY: AtomicBool = AtomicBool::new(false);
    if cfg!(test) { return; }
    crate::shared::spawn_one(&BUSY, || unsafe {
        let mut changed = false;
        for (at, id) in ICONS.iter().zip([SIID_RECYCLER, SIID_RECYCLERFULL]) {
            if at.load(Relaxed) == 0 {
                at.store(stock(id) as isize, Relaxed);
                changed |= at.load(Relaxed) != 0;
            }
        }
        let mut q: SHQUERYRBINFO = zeroed();
        q.cbSize = size_of::<SHQUERYRBINFO>() as u32;
        if SHQueryRecycleBinW(null(), &mut q) >= 0 {
            let full = q.i64NumItems > 0;
            changed |= FULL.swap(full, Relaxed) != full;
        }
        if changed { InvalidateRect(BAR.load(Relaxed) as HWND, null(), 0); }
    });
}

/// Windows' own icon `id`, as large as there is one.
unsafe fn stock(id: i32) -> HICON {
    use windows_sys::Win32::UI::Shell::{SHDefExtractIconW, SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONINFO};
    let mut si: SHSTOCKICONINFO = zeroed();
    si.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
    let mut ic: HICON = null_mut();
    if SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut si) >= 0 {
        SHDefExtractIconW(si.szPath.as_ptr(), si.iIcon, 0, &mut ic, null_mut(), 256);
    }
    ic
}

/// For the dock's picture: the bin with something in it.
#[cfg(test)]
pub(crate) unsafe fn sample() {
    TEST_ON.set(true);
    ICONS[1].store(stock(windows_sys::Win32::UI::Shell::SIID_RECYCLERFULL) as isize, Relaxed);
    FULL.store(true, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_behind_the_apps_and_a_click_finds_it() {
        use menubar::TEST_ON as TOP_BAR;
        i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
        if !mac_dock() { return; } // this PC's own bar is not at the bottom
        let b = || Btn { pin: None, wins: vec![], icon: null_mut(), mon: 0, title: String::new() };
        BTNS.set((0..=4).map(|_| b()).collect());
        PRIMARY_N.set(5);
        for top_bar in [true, false] {
            TOP_BAR.set(top_bar);
            TEST_ON.set(false);
            let bare = unsafe { fitted_w(1920) };
            assert_eq!(at(&layout(bare)), None);
            TEST_ON.set(true);
            let w = unsafe { fitted_w(1920) };
            assert_eq!(w, bare + cell() + divider_room());
            let l = layout(w);
            let (a, z) = at(&l).unwrap();
            assert_eq!((l.bw, z - a), (cell(), cell())); // nothing is squeezed
            assert_eq!(l.btn_pos(4) + l.btn_width(4) + divider_room(), a);
            if top_bar { assert_eq!(z, w - pad()); }
            unsafe {
                let class = wide("STATIC");
                let win = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, w, bar_height(), null_mut(), null_mut(), null_mut(), null());
                let mid = bar_height() / 2;
                assert_eq!((hit(win, a, mid), hit(win, z - 1, mid)), (TRASH, TRASH));
                assert_eq!((hit(win, a - 1, mid), hit(win, l.btn_pos(4) + 1, mid)), (NONE, 4));
                DestroyWindow(win);
            }
        }
        TEST_ON.set(false);
    }
}
