//! One island state, timer and rendered bitmap. Other monitors only need a layered surface.
use super::*;

thread_local! {
    static MIRRORS: RefCell<Vec<(HWND, [i32; 4])>> = const { RefCell::new(Vec::new()) };
}

pub(super) unsafe fn sync(host: HWND) {
    let mut old = MIRRORS.take();
    let mut next = Vec::new();
    if crate::opt(Opt::IslandAllScreens) != 0 && (on() || hud_on()) {
        let ex = GetWindowLongW(host, GWL_EXSTYLE) as u32;
        for (_, area, _) in crate::barmon::all() {
            if area == crate::barmon::rect() {
                continue;
            }
            let h = old.pop().map(|p| p.0).unwrap_or_else(|| {
                CreateWindowExW(ex, wide(CLASS).as_ptr(), null(), WS_POPUP, 0, 0, 1, 1,
                    null_mut(), null_mut(), GetModuleHandleW(null()), null())
            });
            if !h.is_null() {
                next.push((h, area));
            }
        }
    }
    MIRRORS.set(next);
    for (h, _) in old {
        DestroyWindow(h);
    }
}

pub(super) fn each(host: HWND, mut visit: impl FnMut(HWND, [i32; 4])) {
    visit(host, crate::barmon::rect());
    MIRRORS.with_borrow(|list| {
        for &(h, area) in list {
            visit(h, area);
        }
    });
}

/// The island also stands on other monitors.
pub(super) fn mirrored() -> bool {
    MIRRORS.with_borrow(|list| !list.is_empty())
}

/// Whether `surface` takes the open shape: the island opens only where the pointer is, and with no `active` one all show the same.
pub(super) fn takes(active: HWND, surface: HWND) -> bool {
    active.is_null() || active == surface
}

pub(super) unsafe fn hide(host: HWND) {
    each(host, |h, _| { ShowWindow(h, SW_HIDE); });
}

pub(super) fn origin(area: [i32; 4], width: i32, gap: i32) -> POINT {
    POINT { x: area[0] + (area[2] - area[0] - width) / 2, y: area[1] + gap }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_island_under_the_pointer_opens() {
        let (a, b) = (1usize as HWND, 2usize as HWND);
        assert!(takes(a, a) && !takes(a, b));
        assert!(takes(null_mut(), a) && takes(null_mut(), b)); // alerts and cards show on every monitor
    }

    #[test]
    fn island_is_centered_relative_to_each_monitor() {
        let p = origin([-1920, -300, 0, 780], 200, 12);
        assert_eq!((p.x, p.y), (-1060, -288));
        let p = origin([800, 1080, 2080, 1920], 100, 0);
        assert_eq!((p.x, p.y), (1390, 1080));
    }
}
