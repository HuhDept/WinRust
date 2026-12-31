//! Match the maximized Chromium frame only after the geometry points to an auto-hide inset.
use super::*;

pub(super) unsafe fn chromium(w: HWND) -> bool {
    let mut class = [0u16; 64];
    let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
    class[..n].iter().copied().eq("Chrome_WidgetWin_1".encode_utf16())
}

/// Explorer's hidden auto-hide taskbar still makes Chromium inset a maximized client by two physical pixels.
/// With a custom frame the outer rect already fills the work area, but DWM may leave one or both pixels
/// uncovered (#5015). Extend only by the visible gap. The corrected outer rect no longer matches this case.
pub(super) fn fit_reserved_edges(
    outer: [i32; 4], visible: [i32; 4], screen: [i32; 4], work: [i32; 4], style: u32,
    chromium_on_fixed_bar: impl FnOnce() -> bool,
) -> [i32; 4] {
    if work[3] < screen[3] && outer == work && visible[..3] == work[..3]
        && style & (WS_CAPTION | WS_THICKFRAME | WS_POPUP) == WS_THICKFRAME
        && (1..=2).contains(&(work[3] - visible[3])) && chromium_on_fixed_bar()
    {
        let mut fitted = outer;
        fitted[3] += work[3] - visible[3];
        return fitted;
    }
    trim_reserved_edges(outer, visible, screen, work)
}

/// Chromium's OnWindowPosChanging replaces a combined move and resize with its expected maximized
/// bounds, even if the supplied origin is unchanged. Request only a resize for the bottom inset.
pub(super) fn position_flags(outer: [i32; 4], next: [i32; 4]) -> u32 {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    if next[..3] == outer[..3] && next[3] > outer[3] { flags | SWP_NOMOVE } else { flags }
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    const SCREEN: [i32; 4] = [0, 0, 2560, 1600];
    const WORK: [i32; 4] = [0, 0, 2560, 1516];
    const VISIBLE: [i32; 4] = [0, 0, 2560, 1515];
    const ELECTRON: u32 = 0x1507_0000;

    #[test]
    fn only_the_bottom_inset_requests_a_size_only_change() {
        let base = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let next = fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, ELECTRON, || true);
        assert_eq!(position_flags(WORK, next), base | SWP_NOMOVE);
        assert_eq!(position_flags(SCREEN, WORK), base);
        assert_eq!(position_flags(WORK, [0, 40, 2560, 1600]), base);
    }

    #[test]
    fn maximized_electron_closes_only_the_measured_gap_once() {
        for gap in [1, 2] {
            let mut frame = WORK;
            frame[3] -= gap;
            let next = fit_reserved_edges(WORK, frame, SCREEN, WORK, ELECTRON, || true);
            assert_eq!(next, [0, 0, 2560, 1516 + gap]);
            assert_eq!(fit_reserved_edges(next, WORK, SCREEN, WORK, ELECTRON, || panic!()), next);
        }
    }

    #[test]
    fn no_growth_for_other_frames_unreserved_edges_or_unrelated_insets() {
        assert_eq!(fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, ELECTRON, || false), WORK);
        for style in [WS_CAPTION | WS_THICKFRAME, WS_POPUP, 0] {
            assert_eq!(fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, style, || panic!()), WORK);
        }
        for frame in [WORK, [0, 0, 2560, 1513], [1, 0, 2560, 1515]] {
            assert_eq!(fit_reserved_edges(WORK, frame, SCREEN, WORK, ELECTRON, || panic!()), WORK);
        }
        assert_eq!(fit_reserved_edges(WORK, VISIBLE, WORK, WORK, ELECTRON, || panic!()), WORK);
        assert_eq!(fit_reserved_edges(VISIBLE, VISIBLE, SCREEN, WORK, ELECTRON, || panic!()), VISIBLE);
        assert_eq!(fit_reserved_edges(SCREEN, SCREEN, SCREEN, WORK, ELECTRON, || panic!()), WORK);
    }
}
