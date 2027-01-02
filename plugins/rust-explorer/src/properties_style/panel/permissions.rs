//! CHECKLIST_ACLUI is not a list view. Draw only the existing non-client bar,
//! preserving its native hit areas, capture, line buttons and accessibility.
use super::*;

// GetScrollBarInfo and GetWindowInfo return screen coordinates, except that
// the thumb offsets are relative to the rail. Support a left-hand rail too.
fn bounds(w: &WINDOWINFO, b: &SCROLLBARINFO, dpi: i32) -> Option<(RECT, Option<RECT>)> {
    let (frame, client, bar) = (w.rcWindow, w.rcClient, b.rcScrollBar);
    if w.dwStyle & WS_VSCROLL == 0 || b.rgstate[0] & STATE_SYSTEM_INVISIBLE != 0
        || bar.left < frame.left || bar.right > frame.right || bar.top < frame.top || bar.bottom > frame.bottom
        || (bar.right > client.left && bar.left < client.right) { return None; }
    let width = bar.right - bar.left;
    let height = bar.bottom - bar.top;
    if width < 3 || height < 2 { return None; }
    let rail = RECT { left: bar.left - frame.left, top: bar.top - frame.top,
        right: bar.right - frame.left, bottom: bar.bottom - frame.top };
    if b.rgstate[0] & STATE_SYSTEM_UNAVAILABLE != 0 { return Some((rail, None)); }
    let (top, bottom) = (b.xyThumbTop, b.xyThumbBottom);
    if top < 0 || bottom > height || top >= bottom { return None; }
    let diameter = ((4*dpi + 48)/96).clamp(2, width-1).min(bottom-top);
    let left = rail.left + (width-diameter)/2;
    Some((rail, Some(RECT { left, top: rail.top + top, right: left + diameter, bottom: rail.top + bottom })))
}

pub(super) unsafe fn rail(h: HWND, print: HDC) {
    let Some(t) = atmos::current() else { return };
    let mut window = WINDOWINFO { cbSize: size_of::<WINDOWINFO>() as _, ..Default::default() };
    let mut bar = SCROLLBARINFO { cbSize: size_of::<SCROLLBARINFO>() as _, ..Default::default() };
    if GetWindowInfo(h, &mut window) == 0 || window.dwStyle & WS_VSCROLL == 0
        || GetScrollBarInfo(h, OBJID_VSCROLL, &mut bar) == 0 { return; }
    let dpi = (GetDpiForWindow(h) as i32).max(96);
    let Some((track, thumb)) = bounds(&window, &bar, dpi) else { return };
    let dc = if print.is_null() { GetWindowDC(h) } else { print };
    if dc.is_null() { return; }
    let saved = SaveDC(dc);
    if saved != 0 {
        IntersectClipRect(dc, track.left, track.top, track.right, track.bottom);
        ui::fill_rect_solid(dc, &track, t.pal.bg);
        if let Some(thumb) = thumb {
            let hot = bar.rgstate[3] & (STATE_SYSTEM_PRESSED | STATE_SYSTEM_HOTTRACKED) != 0;
            let ink = if hot { t.pal.accent } else { t.pal.dim };
            ui::fill(dc, thumb, ink, thumb.right - thumb.left);
        }
        RestoreDC(dc, saved);
    }
    if print.is_null() { ReleaseDC(h, dc); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (WINDOWINFO, SCROLLBARINFO) {
        let w = WINDOWINFO { dwStyle: WS_VSCROLL,
            rcWindow: RECT { left:-500, top:125, right:-24, bottom:303 },
            rcClient: RECT { left:-499, top:126, right:-51, bottom:302 }, ..Default::default() };
        let b = SCROLLBARINFO { rcScrollBar: RECT { left:-51, top:126, right:-25, bottom:302 },
            xyThumbTop:26, xyThumbBottom:132, ..Default::default() };
        (w,b)
    }

    #[test]
    fn thumb_matches_native_hit_area_on_either_edge() {
        let (mut w, mut b) = sample();
        let (track, thumb) = bounds(&w, &b, 144).unwrap();
        let thumb = thumb.unwrap();
        assert_eq!((track.left, track.right, thumb.left, thumb.right), (449,475,459,465));
        assert_eq!((thumb.top, thumb.bottom), (27,133));
        (w.rcClient.left, w.rcClient.right) = (-473, -25);
        (b.rcScrollBar.left, b.rcScrollBar.right) = (-499, -473);
        assert_eq!(bounds(&w, &b, 96).unwrap().1.unwrap().left, 12);
    }

    #[test]
    fn invalid_or_hidden_bars_never_cover_permission_rows() {
        let (w, mut b) = sample();
        b.rgstate[0] = STATE_SYSTEM_INVISIBLE;
        assert!(bounds(&w, &b, 144).is_none());
        b.rgstate[0] = STATE_SYSTEM_UNAVAILABLE;
        assert!(bounds(&w, &b, 144).unwrap().1.is_none());
        b.rgstate[0] = 0;
        b.rcScrollBar.left -= 1;
        assert!(bounds(&w, &b, 144).is_none());
    }
}
