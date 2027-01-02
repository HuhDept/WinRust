//! Capacity meters for System overview, Power & storage and About.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;

/// Keep the numbers and bar on the same right-hand grid across drives.
/// Long model names truncate at the left column's edge.
pub(super) fn columns(inner: RECT, dpi: i32) -> (RECT, RECT, RECT) {
    let p = |v: i32| v * dpi / 96;
    let room = inner.right - inner.left - p(space::PANEL);
    let width = p(control::FIELD_MAX).min((room - p(capacity::NAME_MIN)).max(room / 2));
    let left = inner.right - width;
    let name = RECT { right: left - p(space::PANEL), ..inner };
    let bottom = inner.bottom - p(CONTROL_INSET);
    let track = RECT { left, top: bottom - p(capacity::HEIGHT), bottom, ..inner };
    let text = RECT { left, top: inner.top + p(CONTROL_INSET), bottom: track.top - p(capacity::GAP), ..inner };
    (name, text, track)
}

fn used_share(free: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| total.saturating_sub(free) as f64 / total as f64)
}

/// Fill always represents occupied space. The labels retain the exact localized figures.
pub(crate) unsafe fn meter(g: *mut GpGraphics, track: RECT, t: &Theme, free: u64, total: u64) {
    let Some(used) = used_share(free, total) else { return };
    let width = ((track.right - track.left) as f64 * used).round() as i32;
    let fill = RECT { right: track.left + width, ..track };
    let d = if t.square { 0 } else { track.bottom - track.top };
    unsafe {
        if t.contrast {
            glass::outline(g, track, t.fg, 1.0, 1.0, d);
            glass::fill_rounded_on(g, fill, t.fg, 1.0, d);
        } else {
            let color = if used > capacity::WARNING { t.bad } else { t.accent };
            glass::fill_rounded_on(g, track, t.fg, capacity::TRACK_ALPHA, d);
            glass::fill_rounded_on(g, fill, color, capacity::USED_ALPHA, d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_shows_used_bytes_and_skips_unknown_totals() {
        assert_eq!(used_share(0, 0), None);
        assert_eq!(used_share(101, 100), Some(0.0));
        assert_eq!(used_share(100, 100), Some(0.0));
        assert_eq!(used_share(75, 100), Some(0.25));
        assert_eq!(used_share(0, u64::MAX), Some(1.0));
        assert!(used_share(7, 100).unwrap() > capacity::WARNING);
        assert!(used_share(8, 100).unwrap() <= capacity::WARNING);
    }

    #[test]
    fn capacity_text_and_bar_fit_the_same_column() {
        for dpi in [96, 106, 120, 144, 168, 192, 240] {
            let p = |v| v * dpi / 96;
            for w in [680, 800, 1010, 1920] {
                let (l, r) = col(p(w), dpi);
                let row = RECT { left: l + p(FORM_PAD), right: r - p(FORM_PAD), top: 0, bottom: p(ROW_H) };
                let (name, text, track) = columns(row, dpi);
                assert!(name.right - name.left >= p(capacity::NAME_MIN));
                assert!(name.right < text.left && text.right - text.left >= p(198));
                assert_eq!((text.left, text.right), (track.left, track.right));
                assert!(text.bottom - text.top >= p(22) && text.bottom < track.top);
                assert!(track.top < track.bottom && track.bottom < row.bottom);
            }
        }
    }
}
