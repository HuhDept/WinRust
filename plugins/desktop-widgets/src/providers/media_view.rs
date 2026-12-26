//! Media widget input contract: track-time formatting, transport/seek hit testing and the draw entry point.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use super::media::{self, Cmd};
use crate::text::Texts;
use crate::theme::Ui;

/// Formats milliseconds as `m:ss`, or `h:mm:ss` past an hour.
pub fn fmt_ms(ms: i64) -> String {
    let secs = (ms.max(0)) / 1000;
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Button(Cmd),
    /// Fraction of the track to seek to (0..1).
    Seek(f32),
}

/// Button and timeline hit test in card-relative DIP; only the wide and large cards carry controls.
pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<Hit> {
    let snap = media::snapshot();
    if !snap.active {
        return None;
    }
    let (prev_x, play_x, next_x, cy, half) = match ui.size {
        Size::One => return None,
        Size::Wide => (194.0, 220.0, 246.0, 106.0, 12.0),
        Size::Tall => (90.0, 138.0, 186.0, 238.0, 22.0),
    };
    if (y - cy).abs() <= half {
        if (x - prev_x).abs() <= half {
            return Some(Hit::Button(Cmd::Prev));
        } else if (x - play_x).abs() <= half {
            return Some(Hit::Button(Cmd::Toggle));
        } else if (x - next_x).abs() <= half {
            return Some(Hit::Button(Cmd::Next));
        }
    }
    if snap.seekable && snap.len > 0 {
        let (x0, x1, y0, y1) = match ui.size {
            Size::One => return None,
            Size::Wide => (16.0, 260.0, 80.0, 98.0),
            Size::Tall => (28.0, 248.0, 186.0, 212.0),
        };
        if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
            return Some(Hit::Seek(((x - x0) / (x1 - x0)).clamp(0.0, 1.0)));
        }
    }
    None
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    super::media_paint::draw(g, ui, t);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_track_times() {
        assert_eq!(fmt_ms(0), "0:00");
        assert_eq!(fmt_ms(65_000), "1:05");
        assert_eq!(fmt_ms(3_725_000), "1:02:05");
        assert_eq!(fmt_ms(-50), "0:00");
    }
}
