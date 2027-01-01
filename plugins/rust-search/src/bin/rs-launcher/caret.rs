//! Shared geometry for the rendered editor and the Windows text pointer.
use crate::*;

pub(crate) fn field(scale: f32, w: i32, top: i32) -> RECT {
    let p = |n: i32| (n as f32 * scale).round() as i32;
    // the typed text area of the Windows 11 search box: inside the 40 px field, right of the glyph
    RECT { left: p(INPUT_TEXT_X), top: top + p(FIELD_Y), right: w - p(FIELD_X + 12), bottom: top + p(FIELD_Y + FIELD_H) }
}

fn contains(r: RECT, pt: POINT) -> bool {
    (r.left..r.right).contains(&pt.x) && (r.top..r.bottom).contains(&pt.y)
}

pub(crate) unsafe fn text_pointer(h: HWND) -> bool {
    let mut pt: POINT = zeroed();
    let mut rc: RECT = zeroed();
    if GetCursorPos(&mut pt) == 0 || ScreenToClient(h, &mut pt) == 0 || GetClientRect(h, &mut rc) == 0 {
        return false;
    }
    let hit = st(|s| {
        let top = (history_h(s) as f32 * s.scale).round() as i32;
        s.menu.is_none() && s.purge.is_none() && contains(field(s.scale, rc.right, top), pt)
    });
    if hit { SetCursor(LoadCursorW(null_mut(), IDC_IBEAM)); }
    hit
}

fn interval(ms: u32) -> Option<u32> {
    match ms { u32::MAX => None, 0 => Some(530), n => Some(n) }
}

pub(crate) unsafe fn restart(h: HWND) {
    if !st(|s| std::mem::replace(&mut s.caret, true)) { InvalidateRect(h, null(), 0); }
    if let Some(ms) = interval(GetCaretBlinkTime()) {
        SetTimer(h, T_CARET, ms, None);
    } else {
        KillTimer(h, T_CARET);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_area_follows_dpi_and_history() {
        let r = field(1.5, 900, 54);
        assert_eq!((r.left, r.top, r.right, r.bottom), (69, 66, 870, 126));
        assert!(contains(r, POINT { x: 69, y: r.top }));
        assert!(!contains(r, POINT { x: 68, y: r.top }));
        assert!(!contains(r, POINT { x: 120, y: r.bottom }));
        assert!(!contains(r, POINT { x: 120, y: 30 }));
        assert_eq!(field(1.5, 900, 0).top, r.top - 54);
    }

    #[test]
    fn blink_time_tracks_windows() {
        assert_eq!(interval(0), Some(530));
        assert_eq!(interval(420), Some(420));
        assert_eq!(interval(u32::MAX), None);
    }
}
