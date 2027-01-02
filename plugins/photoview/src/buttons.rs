//! The floating bottom toolbar: prev, zoom out, reset/fit, 1:1 actual size, 200%, zoom in,
//! rotate, print, next. Auto-hides when idle (unless pinned in Settings), scales per-monitor DPI,
//! and adapts to Light / Dark / Auto themes.
use crate::{APP, full, prefs, wide, wndproc::{KeyAction, run}};
use std::{cell::Cell, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::{shortcuts::{self, Action}, style::{icon_face, mix, sans_face, style}, tr};

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_HIDE: usize = 2;
const HIDE_MS: u32 = 2000;
const OPACITY: u8 = 238;

#[derive(Clone, Copy)]
struct BtnSpec {
    does: KeyAction,
    action: Option<Action>,
    label: &'static str,
    is_text: bool,
    width_dip: i32,
}

const BUTTONS: [BtnSpec; 9] = [
    BtnSpec { does: KeyAction::Prev, action: Some(Action::PhotoPrev), label: "\u{E76B}", is_text: false, width_dip: 40 },
    BtnSpec { does: KeyAction::Zoom(false), action: None, label: "\u{E71F}", is_text: false, width_dip: 38 },
    BtnSpec { does: KeyAction::Fit, action: Some(Action::PhotoFit), label: "\u{E9A6}", is_text: false, width_dip: 40 },
    BtnSpec { does: KeyAction::ActualSize, action: Some(Action::PhotoActualSize), label: "1:1", is_text: true, width_dip: 42 },
    BtnSpec { does: KeyAction::Zoom200, action: None, label: "200%", is_text: true, width_dip: 52 },
    BtnSpec { does: KeyAction::Zoom(true), action: None, label: "\u{E8A3}", is_text: false, width_dip: 38 },
    BtnSpec { does: KeyAction::Rotate(true), action: Some(Action::PhotoRotateCw), label: "\u{E7AD}", is_text: false, width_dip: 40 },
    BtnSpec { does: KeyAction::Print, action: Some(Action::PhotoPrint), label: "\u{E749}", is_text: false, width_dip: 40 },
    BtnSpec { does: KeyAction::Next, action: Some(Action::PhotoNext), label: "\u{E76C}", is_text: false, width_dip: 40 },
];
const COUNT: usize = BUTTONS.len();

#[derive(Clone, Copy, Default)]
struct Bar {
    shown: bool,
    hot: Option<usize>,
    pressed: Option<usize>,
    at: (i32, i32),
}
thread_local! { static BAR: Cell<Bar> = const { Cell::new(Bar { shown: false, hot: None, pressed: None, at: (-1, -1) }) } }

fn sc(v: i32, dpi: i32) -> i32 { (v * dpi + 48) / 96 }

/// Buttons side by side at the bottom centre; None when the window is too small for them.
fn layout(cw: i32, ch: i32, dpi: i32) -> Option<[RECT; COUNT]> {
    let (h, margin) = (sc(42, dpi), sc(16, dpi));
    let widths: [i32; COUNT] = std::array::from_fn(|i| sc(BUTTONS[i].width_dip, dpi));
    let total_w: i32 = widths.iter().sum();
    let (mut x, top) = ((cw - total_w) / 2, ch - margin - h);
    (x >= margin && top >= h + margin).then(|| {
        std::array::from_fn(|i| {
            let r = RECT { left: x, top, right: x + widths[i], bottom: top + h };
            x += widths[i];
            r
        })
    })
}

fn hit(rects: &[RECT; COUNT], (x, y): (i32, i32)) -> Option<usize> {
    rects.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

fn enabled(idx: usize, count: usize, picture: bool) -> [bool; COUNT] {
    [
        idx > 0,
        picture,
        picture,
        picture,
        picture,
        picture,
        picture,
        picture,
        idx + 1 < count,
    ]
}

fn at(hwnd: HWND, p: (i32, i32)) -> Option<usize> {
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc) };
    let dpi = APP.with_borrow(|a| (!a.files.is_empty()).then_some(a.dpi.max(96)))?;
    hit(&layout(rc.right, rc.bottom, dpi)?, p)
}

fn set(hwnd: HWND, b: Bar) {
    let old = BAR.replace(b);
    if (old.shown, old.hot, old.pressed) != (b.shown, b.hot, b.pressed) {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

/// Sees every message before the viewer canvas does; Some = it was for the buttons.
pub(crate) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let p = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
    let b = BAR.get();
    let pinned = APP.with_borrow(|a| a.prefs.pin_toolbar);
    let visible = b.shown || pinned;
    match msg {
        WM_MOUSEMOVE if p != b.at => {
            if APP.with_borrow(|a| a.drag.is_some()) {
                return None;
            }
            set(hwnd, Bar { shown: true, hot: at(hwnd, p), at: p, ..b });
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            unsafe {
                TrackMouseEvent(&mut t);
                if !pinned { SetTimer(hwnd, TIMER_HIDE, HIDE_MS, None); }
            }
            None
        }
        WM_MOUSELEAVE => {
            set(hwnd, Bar { hot: None, at: (-1, -1), ..b });
            Some(0)
        }
        WM_TIMER if wp == TIMER_HIDE => {
            let hot = at(hwnd, b.at);
            let shown = pinned || hot.is_some() || b.pressed.is_some();
            set(hwnd, Bar { shown, hot, ..b });
            if !shown {
                unsafe { KillTimer(hwnd, TIMER_HIDE) };
                hide_pointer(hwnd);
            }
            Some(0)
        }
        WM_SIZE if full::on() && !pinned => {
            unsafe { SetTimer(hwnd, TIMER_HIDE, HIDE_MS, None) };
            None
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if visible => {
            let i = at(hwnd, p)?;
            unsafe { SetCapture(hwnd) };
            set(hwnd, Bar { shown: true, hot: Some(i), pressed: Some(i), ..b });
            Some(0)
        }
        WM_LBUTTONUP => {
            let i = b.pressed?;
            set(hwnd, Bar { pressed: None, ..b });
            unsafe { ReleaseCapture() };
            if at(hwnd, p) == Some(i) {
                run(hwnd, BUTTONS[i].does);
            }
            Some(0)
        }
        WM_CAPTURECHANGED => {
            set(hwnd, Bar { pressed: None, ..b });
            None
        }
        _ => None,
    }
}

fn hide_pointer(hwnd: HWND) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p);
        if full::on() && WindowFromPoint(p) == hwnd {
            SetCursor(null_mut());
        }
    }
}

fn hint(i: usize) -> String {
    let spec = BUTTONS[i];
    let text = match spec.does {
        KeyAction::Prev => tr!("photoview.btn.prev"),
        KeyAction::Next => tr!("photoview.btn.next"),
        KeyAction::Zoom(false) => tr!("photoview.btn.zoom_out"),
        KeyAction::Zoom(true) => tr!("photoview.btn.zoom_in"),
        KeyAction::Fit => tr!("photoview.btn.fit"),
        KeyAction::ActualSize => tr!("photoview.btn.actual_size"),
        KeyAction::Zoom200 => tr!("photoview.btn.zoom_200"),
        KeyAction::Print => tr!("photoview.btn.print"),
        _ => tr!("photoview.btn.rotate_cw"),
    };
    if let Some(action) = spec.action {
        let key = shortcuts::get(action);
        if !key.is_none() { return format!("{text}  ({})", key.format()); }
    }
    text.into()
}

fn round(dc: HDC, r: RECT, radius: i32, back: u32, border: u32) {
    let radius = if style().square() { 0 } else { radius };
    unsafe {
        let (pen, brush) = (CreatePen(PS_SOLID, 1, border), CreateSolidBrush(back));
        let (op, ob) = (SelectObject(dc, pen as _), SelectObject(dc, brush as _));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, op);
        SelectObject(dc, ob);
        DeleteObject(pen as _);
        DeleteObject(brush as _);
    }
}

fn text(dc: HDC, s: &str, mut r: RECT, colour: u32, font: HFONT) {
    unsafe {
        let old = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, colour);
        DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
    }
}

fn panel(dc: HDC, r: RECT, radius: i32, back: u32, border: u32, f: impl FnOnce(HDC)) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 { return; }
    unsafe {
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp as _);
        BitBlt(mem, 0, 0, w, h, dc, r.left, r.top, SRCCOPY);
        SetViewportOrgEx(mem, -r.left, -r.top, null_mut());
        round(mem, r, radius, back, border);
        f(mem);
        SetViewportOrgEx(mem, 0, 0, null_mut());
        AlphaBlend(dc, r.left, r.top, w, h, mem, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: OPACITY, AlphaFormat: 0 });
        SelectObject(mem, old);
        DeleteObject(bmp as _);
        DeleteDC(mem);
    }
}

/// Draws the bottom floating toolbar over the painted picture, and the tooltip of the hovered item.
pub(crate) fn draw(dc: HDC, cw: i32, ch: i32) {
    let b = BAR.get();
    let Some((on, dpi, p)) = APP.with_borrow(|a| {
        ((b.shown || a.prefs.pin_toolbar) && !a.files.is_empty()).then(|| {
            (enabled(a.idx, a.files.len(), a.img.is_some()), a.dpi.max(96), prefs::effective_theme(&a.prefs).1)
        })
    }) else { return };
    let Some(rects) = layout(cw, ch, dpi) else { return };
    let px = |v: i32| sc(v, dpi);
    let bar = RECT { right: rects[COUNT - 1].right, ..rects[0] };
    let icons = unsafe { CreateFontW(-px(16), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(icon_face()).as_ptr()) };
    let labels = unsafe { CreateFontW(-px(12), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr()) };
    panel(dc, bar, px(14), p.bg, p.line, |dc| {
        for (i, r) in rects.into_iter().enumerate() {
            if on[i] && b.hot == Some(i) {
                let back = if b.pressed == Some(i) { p.active } else { p.hover };
                round(dc, RECT { left: r.left + px(3), top: r.top + px(4), right: r.right - px(3), bottom: r.bottom - px(4) }, px(8), back, back);
            }
            let f = if BUTTONS[i].is_text { labels } else { icons };
            text(dc, BUTTONS[i].label, r, if on[i] { p.text } else { mix(p.bg, p.text, 0.3) }, f);
        }
    });
    unsafe { DeleteObject(icons as _); DeleteObject(labels as _); }
    if let Some(i) = b.hot.filter(|&i| on[i]) {
        let s = hint(i);
        let tip_f = unsafe { CreateFontW(-px(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr()) };
        let mut m = RECT::default();
        unsafe {
            let old = SelectObject(dc, tip_f as _);
            DrawTextW(dc, wide(&s).as_ptr(), -1, &mut m, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(dc, old);
        }
        let (w, bottom) = (m.right + px(18), bar.top - px(8));
        let left = ((rects[i].left + rects[i].right - w) / 2).min(cw - w).max(0);
        let r = RECT { left, top: bottom - m.bottom - px(8), right: left + w, bottom };
        panel(dc, r, px(8), p.bg, p.line, |dc| text(dc, &s, r, p.text, tip_f));
        unsafe { DeleteObject(tip_f as _) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_sit_centred_at_the_bottom_and_grow_with_the_dpi() {
        for (dpi, h, margin) in [(96, 42, 16), (144, 63, 24), (192, 84, 32)] {
            let r = layout(1600, 900, dpi).expect("room for the buttons");
            let total = r[COUNT - 1].right - r[0].left;
            assert_eq!(r[0].left, (1600 - total) / 2);
            assert!(r.iter().all(|b| (b.bottom - b.top, b.bottom) == (h, 900 - margin)));
        }
    }

    #[test]
    fn a_window_too_small_for_them_has_no_buttons() {
        assert!(layout(280, 800, 96).is_none());
        assert!(layout(1280, 80, 96).is_none());
        assert!(layout(0, 0, 96).is_none());
    }

    #[test]
    fn a_click_finds_its_button_and_nothing_beside_them() {
        let r = layout(1280, 800, 96).unwrap();
        for (i, b) in r.iter().enumerate() {
            assert_eq!(hit(&r, (b.left, b.top)), Some(i));
            assert_eq!(hit(&r, (b.right - 1, b.bottom - 1)), Some(i));
        }
        assert_eq!(hit(&r, (r[0].left - 1, r[0].top)), None);
        assert_eq!(hit(&r, (r[COUNT - 1].right, r[COUNT - 1].top)), None);
        assert_eq!(hit(&r, (r[1].left, r[1].top - 1)), None);
        assert_eq!(hit(&r, (r[1].left, r[1].bottom)), None);
    }

    #[test]
    fn a_button_with_nothing_to_do_is_greyed_out() {
        assert_eq!(enabled(0, 1, true), [false, true, true, true, true, true, true, true, false]);
        assert_eq!(enabled(0, 3, true), [false, true, true, true, true, true, true, true, true]);
        assert_eq!(enabled(1, 3, true), [true, true, true, true, true, true, true, true, true]);
        assert_eq!(enabled(2, 3, true), [true, true, true, true, true, true, true, true, false]);
        assert_eq!(enabled(1, 3, false), [true, false, false, false, false, false, false, false, true]);
    }
}
