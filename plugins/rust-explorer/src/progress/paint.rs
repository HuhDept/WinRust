//! Layout, formatting, hit-testing, and GDI painting for the progress dialog.
#![allow(unsafe_op_in_unsafe_fn)]
use super::{HOVER, SNAP, Snap};
use super::panel::Action;
use crate::*;
use std::mem::zeroed;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleDC, DeleteDC, DeleteObject, EndPaint, HDC, HFONT, PAINTSTRUCT,
        SelectObject, SetBkMode, SRCCOPY,
        DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, TRANSPARENT,
    },
    UI::WindowsAndMessaging::GetClientRect,
};

pub(super) struct Lay { pause: RECT, cancel: RECT }

/// Bottom-right buttons: Pause/Resume next to Cancel/Close, tight to the bottom edge so the detail lines above
/// (in particular a long "current file" name) never run under them.
pub(super) fn lay(w: i32, h: i32) -> Lay {
    let pad = ui::sc(24);
    let (bw, bh) = (ui::sc(92), ui::sc(32));
    let bottom = h - ui::sc(12);
    let cancel = RECT { left: w - pad - bw, top: bottom - bh, right: w - pad, bottom };
    let pause = RECT { left: cancel.left - ui::sc(8) - bw, top: cancel.top, right: cancel.left - ui::sc(8), bottom: cancel.bottom };
    Lay { pause, cancel }
}

pub(super) unsafe fn hit(hw: HWND, x: i32, y: i32) -> Action {
    let mut rc: RECT = zeroed();
    GetClientRect(hw, &mut rc);
    let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    ui::at_dpi_of(hw, || SNAP.with_borrow(|s| {
        let Some(s) = s.as_ref() else { return Action::None };
        if let Some(panel) = &s.panel {
            return panel.buttons(rc).into_iter().find(|(_, r, _)| inside(r)).map_or(Action::None, |(action, _, _)| action);
        }
        let l = lay(rc.right, rc.bottom);
        if inside(&l.cancel) { Action::Cancel } else if !s.done && inside(&l.pause) { Action::Pause } else { Action::None }
    }))
}

/// Remaining time in short units ("1 min 5 s", "30 s", "1 h 2 min"), localized.
fn fmt_duration(secs: u64) -> String {
    let s = secs.max(1);
    if s < 60 {
        trf!("rust_explorer.s", s)
    } else if s < 3600 {
        let (m, rest) = (s / 60, s % 60);
        if rest == 0 {
            trf!("rust_explorer.min", m)
        } else {
            trf!("rust_explorer.min_s", m, rest)
        }
    } else {
        let (hrs, m) = (s / 3600, s % 3600 / 60);
        trf!("rust_explorer.h_min", hrs, m)
    }
}

fn speed_text(bps: u64) -> String {
    trf!("rust_explorer.s_2", crate::size_text(bps))
}

fn pause_label(paused: bool) -> &'static str {
    if paused {
        tr!("rust_explorer.resume")
    } else {
        tr!("rust_explorer.pause")
    }
}

pub(super) unsafe fn draw_button(dc: HDC, r: RECT, label: &str, primary: bool, hot: bool) {
    let p = ui::pal();
    let bg = if primary {
        if hot { winrust_common::style::mix(p.accent, p.text, 0.15) } else { p.accent }
    } else if hot {
        winrust_common::style::mix(p.bg, p.text, 0.14)
    } else {
        winrust_common::style::mix(p.bg, p.text, 0.08)
    };
    ui::fill(dc, r, bg, ui::sc(16));
    let f = ui::font(14, 400, ui::ui_face()) as HFONT;
    let old = SelectObject(dc, f);
    let fg = if primary { winrust_common::style::on_accent() } else { p.text };
    ui::text(dc, label, r, fg, DT_CENTER | DT_SINGLELINE | DT_VCENTER);
    SelectObject(dc, old);
    DeleteObject(f as _);
}

/// Draws into a back buffer and blits it to `target` in one operation, so a repaint never shows intermediate
/// states (#3178): the pattern appchooser's view and the batch-rename dialog already use.
unsafe fn present_buffered(target: HDC, w: i32, h: i32, draw: impl FnOnce(HDC)) {
    let mem = CreateCompatibleDC(target);
    let bmp = winrust_common::backbuf::bitmap(target, w, h);
    let old = SelectObject(mem, bmp);
    draw(mem);
    BitBlt(target, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
}

pub(super) unsafe fn paint(hw: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(hw, &mut ps);
    winrust_common::backbuf::keep_pictures(dc);
    let mut rc: RECT = zeroed();
    GetClientRect(hw, &mut rc);
    if rc.right <= 0 || rc.bottom <= 0 {
        EndPaint(hw, &ps);
        return;
    }
    // The whole dialog into a back buffer, one blit to the screen: drawing straight to the window DC shows every
    // intermediate state as a flash on each 120 ms tick during a fast copy (#3178).
    present_buffered(dc, rc.right, rc.bottom, |mem| ui::at_dpi_of(hw, || unsafe { paint_into(mem, rc) }));
    EndPaint(hw, &ps);
}

/// The dialog itself, drawn into whatever DC it is given - the back buffer of `paint`.
unsafe fn paint_into(dc: HDC, rc: RECT) {
    let p = ui::pal();
    ui::fill(dc, rc, p.bg, 0);
    let (f_head, f_body, f_small) = (ui::font(17, 600, ui::ui_face()) as HFONT, ui::font(13, 400, ui::ui_face()) as HFONT, ui::font(12, 400, ui::ui_face()) as HFONT);
    let snap = SNAP.with_borrow(|s| s.clone()).unwrap_or(Snap {
        what: tr!("rust_explorer.working").to_string(),
        current: String::new(), files: 0, total_files: 0, bytes: 0, total_bytes: 0, pct: 0, done: false, failed: false, cancelled: false, paused: false, speed: 0, eta: None, panel: None,
    });
    let pad = ui::sc(24);
    let top = ui::sc(10);
    // Heading (operation name) and the big percentage at the right, like Windows 11's file dialog.
    let ofh = SelectObject(dc, f_head);
    let title = if snap.done && snap.cancelled {
        tr!("rust_explorer.cancelled").to_string()
    } else if snap.done && snap.failed {
        tr!("rust_explorer.failed").to_string()
    } else if snap.done {
        tr!("rust_explorer.completed").to_string()
    } else {
        snap.what.clone()
    };
    SetBkMode(dc, TRANSPARENT as i32);
    ui::text(dc, &title, RECT { left: pad, top, right: rc.right - pad - ui::sc(84), bottom: top + ui::sc(28) }, p.text, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    let pct_txt = format!("{}%", snap.pct);
    ui::text(dc, &pct_txt, RECT { left: rc.right - pad - ui::sc(120), top, right: rc.right - pad, bottom: top + ui::sc(28) }, p.accent, DT_RIGHT | DT_SINGLELINE | DT_VCENTER);
    SelectObject(dc, ofh);
    DeleteObject(f_head as _);

    // Progress bar: rounded track with an accent fill (dimmed while paused).
    let bar_top = top + ui::sc(38);
    let bar = RECT { left: pad, top: bar_top, right: rc.right - pad, bottom: bar_top + ui::sc(8) };
    ui::fill(dc, bar, winrust_common::style::mix(p.bg, p.text, 0.14), ui::sc(4));
    let w = (bar.right - bar.left) * snap.pct as i32 / 100;
    if w > 0 {
        let fill = if snap.paused || snap.cancelled { winrust_common::style::mix(p.accent, p.bg, 0.45) } else { p.accent };
        ui::fill(dc, RECT { left: bar.left, top: bar.top, right: bar.left + w.max(ui::sc(8)), bottom: bar.bottom }, fill, ui::sc(4));
    }

    // Remaining time on the left, transfer speed on the right.
    let status_top = bar_top + ui::sc(16);
    SelectObject(dc, f_body);
    let eta_lbl = if snap.panel.is_some() {
        tr!("rust_explorer.file_in_use").to_owned()
    } else if snap.done {
        String::new()
    } else if snap.paused {
        tr!("rust_explorer.paused_2").to_string()
    } else if let Some(secs) = snap.eta {
        trf!("rust_explorer.about_remaining", fmt_duration(secs))
    } else {
        tr!("rust_explorer.calculating_remaining_time").to_string()
    };
    let eta_color = if snap.paused || snap.panel.is_some() { p.accent } else { p.dim };
    ui::text(dc, &eta_lbl, RECT { left: pad, top: status_top, right: rc.right - pad - ui::sc(160), bottom: status_top + ui::sc(22) }, eta_color, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    if !snap.done && !snap.paused && snap.speed > 0 {
        let spd = speed_text(snap.speed);
        ui::text(dc, &spd, RECT { left: rc.right - pad - ui::sc(170), top: status_top, right: rc.right - pad, bottom: status_top + ui::sc(22) }, p.dim, DT_RIGHT | DT_SINGLELINE | DT_VCENTER);
    }

    // Detail lines: files, bytes, current file — one row each, in flow, well above the buttons.
    SelectObject(dc, f_small);
    let mut dy = status_top + ui::sc(22);
    if snap.total_files > 0 {
        let line1 = trf!("rust_explorer.of_files", snap.files, snap.total_files);
        ui::text(dc, &line1, RECT { left: pad, top: dy, right: rc.right - pad, bottom: dy + ui::sc(18) }, p.dim, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
        dy += ui::sc(18);
    }
    if snap.total_bytes > 0 {
        let line2 = format!("{} / {}", crate::size_text(snap.bytes), crate::size_text(snap.total_bytes));
        ui::text(dc, &line2, RECT { left: pad, top: dy, right: rc.right - pad, bottom: dy + ui::sc(18) }, p.dim, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
        dy += ui::sc(18);
    }
    if snap.panel.is_none() && !snap.done && !snap.current.is_empty() {
        let cur = trf!("rust_explorer.current_file", snap.current);
        ui::text(dc, &cur, RECT { left: pad, top: dy, right: rc.right - pad, bottom: dy + ui::sc(20) }, p.dim, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    // Buttons: Pause/Resume (running) and Cancel/Close.
    let l = lay(rc.right, rc.bottom);
    let hot = HOVER.get();
    if !snap.done && snap.panel.is_none() {
        draw_button(dc, l.pause, pause_label(snap.paused), false, hot == Action::Pause);
    }
    let close_label = if snap.done {
        tr!("rust_explorer.close")
    } else {
        tr!("rust_explorer.cancel_3")
    };
    if let Some(panel) = snap.panel {
        SelectObject(dc, f_body);
        panel.paint(dc, rc, hot);
    } else {
        draw_button(dc, l.cancel, close_label, true, hot == Action::Cancel);
    }

    SelectObject(dc, ofh);
    DeleteObject(f_body as _);
    DeleteObject(f_small as _);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_time_formats_in_short_units() {
        let text = fmt_duration(75);
        assert!(text.contains("1") && text.contains("15"), "{text}");
        assert!(!fmt_duration(5).is_empty());
        assert!(!fmt_duration(3725).is_empty());
    }

    /// #3178: a repaint must never show intermediate states. The whole dialog is drawn into a back buffer and
    /// blitted in one operation; this pins both halves of that: the drawing lands on a different DC, and one
    /// blit delivers it to the window.
    #[test]
    fn present_buffered_draws_into_a_back_buffer_and_blits_it_to_the_target() {
        unsafe { present_buffered_body() }
    }

    unsafe fn present_buffered_body() {
        use std::ptr;
        use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect, GetDC, GetPixel, ReleaseDC};
        // The target is a memory bitmap primed with a sentinel colour: GetPixel on a bitmap DC is
        // deterministic, unlike a window surface that was never composited.
        let screen = GetDC(ptr::null_mut());
        let target = CreateCompatibleDC(screen);
        let bmp = windows_sys::Win32::Graphics::Gdi::CreateCompatibleBitmap(screen, 64, 48);
        SelectObject(target, bmp);
        let p = ui::pal();
        let full = RECT { left: 0, top: 0, right: 64, bottom: 48 };
        let sentinel = CreateSolidBrush(p.bg);
        FillRect(target, &full, sentinel);
        let accent = CreateSolidBrush(p.accent);
        let mut saw_other_dc = false;
        present_buffered(target, 64, 48, |mem| {
            saw_other_dc = mem != target; // the drawing must land in a back buffer, not on the target
            FillRect(mem, &full, accent);
        });
        DeleteObject(sentinel);
        DeleteObject(accent);
        assert!(saw_other_dc, "a repaint must draw into a back buffer, not the target DC");
        assert_eq!(GetPixel(target, 32, 24), p.accent, "one blit must deliver the whole back buffer");
        DeleteObject(bmp);
        DeleteDC(target);
        ReleaseDC(0 as _, screen);
    }
}
