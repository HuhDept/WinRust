//! Match the maximized Chromium frame only after the geometry points to an auto-hide inset.
use super::*;

pub(super) unsafe fn chromium_client(w: HWND) -> Option<[i32; 4]> {
    let mut class = [0u16; 64];
    let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
    if !class[..n].iter().copied().eq("Chrome_WidgetWin_1".encode_utf16()) {
        return None;
    }
    let mut client = RECT::default();
    let mut origin = POINT::default();
    if GetClientRect(w, &mut client) == 0 || ClientToScreen(w, &mut origin) == 0 {
        return None;
    }
    Some([origin.x, origin.y, origin.x + client.right, origin.y + client.bottom])
}

/// Chromium can leave a transparent row inside its DWM frame above the hidden Explorer taskbar (#5015).
/// Align the client edge to our fixed bar. Include already adjusted windows so the normal overlap trim
/// leaves the transparent frame alone once the client is flush.
pub(super) fn fit_reserved_edges(
    outer: [i32; 4], visible: [i32; 4], screen: [i32; 4], work: [i32; 4], style: u32,
    chromium_on_fixed_bar: impl FnOnce() -> Option<[i32; 4]>,
) -> [i32; 4] {
    if work[3] < screen[3] && outer[..3] == work[..3] && visible[..3] == work[..3]
        && style & (WS_CAPTION | WS_THICKFRAME | WS_POPUP) == WS_THICKFRAME
        && (0..=2).contains(&(outer[3] - work[3]))
        && (1..=2).contains(&(outer[3] - visible[3]))
        && let Some(client) = chromium_on_fixed_bar()
        && client[..3] == work[..3] && client[3] <= work[3] && client[3] <= visible[3]
        && (1..=2).contains(&(outer[3] - client[3]))
    {
        let mut fitted = outer;
        fitted[3] = work[3] + (outer[3] - client[3]);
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
        let next = fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, ELECTRON, || Some(VISIBLE));
        assert_eq!(position_flags(WORK, next), base | SWP_NOMOVE);
        assert_eq!(position_flags(SCREEN, WORK), base);
        assert_eq!(position_flags(WORK, [0, 40, 2560, 1600]), base);
    }

    #[test]
    fn maximized_electron_closes_only_the_measured_gap_once() {
        for gap in [1, 2] {
            let mut frame = WORK;
            frame[3] -= gap;
            let next = fit_reserved_edges(WORK, frame, SCREEN, WORK, ELECTRON, || Some(frame));
            assert_eq!(next, [0, 0, 2560, 1516 + gap]);
            assert_eq!(fit_reserved_edges(next, WORK, SCREEN, WORK, ELECTRON, || Some(WORK)), next);
        }
    }

    #[test]
    fn transparent_row_inside_the_dwm_frame_is_corrected_once() {
        let partial = [0, 0, 2560, 1517];
        let target = [0, 0, 2560, 1518];
        let client = [0, 0, 2560, 1514];
        assert_eq!(fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, ELECTRON, || Some(client)), target);
        assert_eq!(fit_reserved_edges(partial, WORK, SCREEN, WORK, ELECTRON, || Some(VISIBLE)), target);
        assert_eq!(fit_reserved_edges(target, partial, SCREEN, WORK, ELECTRON, || Some(WORK)), target);
        // A real overlap still needs trimming, including when no client measurement is available.
        assert_eq!(fit_reserved_edges(target, partial, SCREEN, WORK, ELECTRON, || Some(partial)), partial);
        assert_eq!(fit_reserved_edges(target, partial, SCREEN, WORK, ELECTRON, || None), partial);
    }

    #[test]
    fn client_coordinates_use_the_monitors_screen_origin() {
        let screen = [-1920, -1080, 0, 0];
        let work = [-1920, -1080, 0, -48];
        let frame = [-1920, -1080, 0, -49];
        let client = [-1920, -1080, 0, -50];
        assert_eq!(fit_reserved_edges(work, frame, screen, work, ELECTRON, || Some(client)), [-1920, -1080, 0, -46]);
    }

    #[test]
    fn unrelated_client_insets_are_left_alone() {
        for client in [[0, 0, 2560, 1513], [0, 1, 2560, 1515], [0, 0, 2559, 1514], WORK] {
            assert_eq!(fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, ELECTRON, || Some(client)), WORK);
        }
    }

    #[test]
    fn no_growth_for_other_frames_unreserved_edges_or_unrelated_insets() {
        assert_eq!(fit_reserved_edges(WORK, VISIBLE, SCREEN, WORK, ELECTRON, || None), WORK);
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
