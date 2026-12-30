//! Clock toast: Win8/8.1-style pop-up in the bottom-left corner of the screen.
//! Pure geometry; the time text is built from a `SYSTEMTIME` so tests run on the host.

use windows_sys::Win32::Foundation::SYSTEMTIME;

/// How far the toast's left edge sits from the screen's left edge.
pub const TOAST_LEFT_MARGIN_DIP: i32 = 32;
/// How far the toast's bottom sits from the screen's bottom edge.
pub const TOAST_BOTTOM_MARGIN_DIP: i32 = 48;
/// The toast's size in DIP.
pub const TOAST_W_DIP: i32 = 420;
pub const TOAST_H_DIP: i32 = 126;

/// Where the toast sits on a monitor `(left, top, right, bottom)`: `(left, top, right, bottom)` in px.
pub fn toast_rect(monitor: (i32, i32, i32, i32), scale: f32) -> (i32, i32, i32, i32) {
    let (ml, _, _, mb) = monitor;
    let s = if scale > 0.01 { scale } else { 1.0 };
    let l = ml + px(TOAST_LEFT_MARGIN_DIP, s);
    let b = mb - px(TOAST_BOTTOM_MARGIN_DIP, s);
    let w = px(TOAST_W_DIP, s);
    let h = px(TOAST_H_DIP, s);
    (l, b - h, l + w, b)
}

fn px(dip: i32, scale: f32) -> i32 {
    (dip as f32 * scale).round() as i32
}

/// The big clock line ("14:30") from a local time.
pub fn time_text(t: &SYSTEMTIME) -> String {
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// The date line under the clock, as the system's short date pattern puts it.
pub fn date_text(t: &SYSTEMTIME) -> String {
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(hour: u16, minute: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: 2026, wMonth: 12, wDayOfWeek: 0, wDay: 30, wHour: hour, wMinute: minute, wSecond: 0, wMilliseconds: 0 }
    }

    #[test]
    fn rect_sits_in_the_bottom_left() {
        let r = toast_rect((0, 0, 1920, 1080), 1.0);
        assert_eq!(r.0, 32);
        assert_eq!(r.3, 1080 - 48);
        assert_eq!(r.2 - r.0, 420);
        assert_eq!(r.3 - r.1, 126);
    }

    #[test]
    fn rect_scales_with_dpi() {
        let r = toast_rect((0, 0, 1920, 1080), 2.0);
        assert_eq!(r.0, 64);
        assert_eq!(r.2 - r.0, 840);
    }

    #[test]
    fn texts_are_zero_padded() {
        assert_eq!(time_text(&t(9, 5)), "09:05");
        assert_eq!(time_text(&t(23, 59)), "23:59");
        assert_eq!(date_text(&t(0, 0)), "2026-12-30");
    }
}
