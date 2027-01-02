//! Occupied spans of each secondary bar, using its existing layout and monitor scale.
use super::*;
use super::layout::{right, shown, slots_for};

fn occupied(width: i32, buttons: &[(i32, i32)], side: i32, left: bool) -> Vec<(i32, i32)> {
    let mut spans: Vec<_> = buttons.iter().map(|&(x, w)| (x, x + w)).collect();
    if side > 0 { spans.push(if left { (0, side.min(width)) } else { ((width - side).max(0), width) }); }
    spans
}

pub(super) unsafe fn apply(hwnd: HWND, cr: RECT) {
    if opt(Opt::Segments) == 0 || edge_of(hwnd).is_vert() || use_dock(hwnd) {
        crate::paint::clear_segments(hwnd);
        return;
    }
    let list = shown(hwnd);
    let side = right(hwnd).0;
    let buttons = slots_for(hwnd, cr.right, &list, side.width());
    crate::paint::segment_bar(hwnd, cr, occupied(cr.right, &buttons, side.width(), side.left));
}

/// Placement and option changes must update layered bars before their next paint too.
pub(super) unsafe fn refresh(hwnd: HWND) {
    at_monitor(hwnd, || {
        let mut cr: RECT = zeroed();
        if GetClientRect(hwnd, &mut cr) != 0 && cr.right > 0 && cr.bottom > 0 { apply(hwnd, cr); }
    });
}

#[cfg(test)]
mod tests {
    use super::occupied;
    use super::super::layout::{Side, row_slots};

    #[test]
    fn secondary_refresh_shapes_layered_windows_before_paint() {
        const CHILD: &str = "WINRUST_SECOND_SEGMENTS_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let profile = std::env::temp_dir().join(format!("winrust-second-segments-{}", std::process::id()));
            std::fs::create_dir_all(&profile).unwrap();
            std::fs::write(profile.join("topbar-segments.txt"), "1").unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "second::segments::tests::secondary_refresh_shapes_layered_windows_before_paint", "--nocapture"])
                .env(CHILD, "1").env("APPDATA", &profile).env_remove("WINRUST_STYLE").output().unwrap();
            let _ = std::fs::remove_dir_all(&profile);
            assert!(result.status.success(), "{}\n{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
            return;
        }
        unsafe {
            use crate::*;
            use windows_sys::Win32::Graphics::Gdi::{GetWindowRgn, PtInRegion};
            // Ordinary hidden windows exercise secondary-bar refresh without hiding Explorer or reserving work areas.
            for width in [1200, 1800] {
                let hwnd = CreateWindowExW(WS_EX_LAYERED, wide("STATIC").as_ptr(), null(), WS_POPUP,
                    0, 0, width, 48, null_mut(), null_mut(), GetModuleHandleW(null()), null());
                assert!(!hwnd.is_null());
                super::refresh(hwnd);
                let region = CreateRectRgn(0, 0, 0, 0);
                assert!(GetWindowRgn(hwnd, region) > 0);
                assert_eq!(PtInRegion(region, width / 4, 24), 0, "the empty bar area must be a gap before WM_PAINT");
                assert_ne!(PtInRegion(region, width - 20, 24), 0, "the clock must remain visible");
                super::super::EXTRA_META.with_borrow_mut(|m| m.insert(hwnd, crate::panels::Panel::new(workarea::Edge::Top)));
                super::refresh(hwnd);
                assert!(GetWindowRgn(hwnd, region) > 0);
                assert_eq!(PtInRegion(region, width / 4, 24), 0, "horizontal extra panels keep gaps");
                super::super::EXTRA_META.with_borrow_mut(|m| m.insert(hwnd, crate::panels::Panel::new(workarea::Edge::Left)));
                super::refresh(hwnd);
                assert_eq!(GetWindowRgn(hwnd, region), 0, "vertical panels clear horizontal segments");
                super::super::EXTRA_META.with_borrow_mut(|m| m.remove(&hwnd));
                super::refresh(hwnd);
                crate::paint::reset_segments(hwnd);
                assert!(GetWindowRgn(hwnd, region) > 0, "resetting the cache must keep the window clipped");
                assert_eq!(PtInRegion(region, width / 4, 24), 0);
                super::refresh(hwnd);
                crate::opt_vals()[Opt::Segments as usize].store(0, Relaxed);
                super::refresh(hwnd);
                assert_eq!(GetWindowRgn(hwnd, region), 0, "disabling segments restores the full strip");
                crate::opt_vals()[Opt::Segments as usize].store(1, Relaxed);
                DeleteObject(region);
                crate::paint::reset_segments(hwnd);
                DestroyWindow(hwnd);
            }
        }
    }

    #[test]
    fn hidden_secondary_controls_leave_no_placeholder_segments() {
        let hidden = Side::new(false, false, 8, 100, 28);
        assert!(occupied(1200, &[], hidden.width(), false).is_empty());
        let clock_only = Side::new(false, true, 8, 100, 28);
        assert_eq!(occupied(1200, &[], clock_only.width(), false), [(1100, 1200)]);
        let tray_only = Side::new(true, false, 2, 100, 28);
        assert_eq!(occupied(1200, &[], tray_only.width(), false), [(1116, 1200)]);
    }

    #[test]
    fn each_monitor_uses_its_own_row_and_status_width() {
        for scale in [1, 2, 3] {
            let side = Side::new(true, true, 2, 100 * scale, 28 * scale).with_widgets(60 * scale);
            let width = 1200 * scale;
            // A search field takes several ordinary row slots, all of which must stay inside the islands.
            let row = row_slots(width, 6, 2 * scale, 16 * scale, 36 * scale, side.width(), false);
            let spans = occupied(width, &row, side.width(), false);
            assert_eq!(spans.len(), 7);
            for (&(x, w), &(a, b)) in row.iter().zip(&spans) { assert_eq!((a, b), (x, x + w)); }
            assert_eq!(spans.last(), Some(&(width - side.width(), width)));
        }
    }
}
