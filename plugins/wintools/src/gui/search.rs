//! The search field of every tool: a rounded grey box with a magnifier. It is one plain EDIT that paints its own frame,
//! so a tool places it like any other control, and the keyboard and screen readers find an ordinary field.
use super::{client, ctl, px, w};
use crate::{anim::mix, draw, theme::ui_font};
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::{EM_GETMARGINS, EM_SETSEL}, Input::KeyboardAndMouse::{GetFocus, SetFocus}, Shell::DefSubclassProc, WindowsAndMessaging::*},
};
use winrust_common::{
    edits::{self, EditFlags, EditOptions, FrameHooks},
    style::{self, pal},
};

const TEXT: i32 = 17; // the height of a line of ui_font
const SIDE: i32 = 34; // where the text starts, right of the magnifier

thread_local!(static HINTS: RefCell<Vec<(isize, String)>> = const { RefCell::new(Vec::new()) });

/// `hint` is shown while the field is empty. It looks best 36 high.
pub fn search_field(parent: HWND, id: usize, hint: &str) -> HWND {
    let h = ctl(parent, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, id);
    HINTS.with_borrow_mut(|v| v.push((h as isize, hint.into())));
    unsafe {
        SetPropW(h, w("wr-search").as_ptr(), 1 as HANDLE);
        edits::subclass(h, EditOptions {
            flags: EditFlags::FORWARD_ENTER_ESC | EditFlags::FORWARD_TAB | EditFlags::CTRL_A | EditFlags::CTRL_BACKSPACE,
            frame: FrameHooks { calc_size: Some(calc_size), paint: Some(frame) },
            on_msg: Some(on_msg),
            invalidate_on_empty: true,
            ..Default::default()
        });
        SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
    h
}

pub fn is_search(h: HWND) -> bool {
    !unsafe { GetPropW(h, w("wr-search").as_ptr()) }.is_null()
}

/// The box: a step lighter than the window in a dark style, a step darker in a light one.
pub fn search_back() -> u32 {
    let p = pal();
    mix(p.bg, p.text, 0.11)
}

/// The text's place inside a field of `cy`: left, top, height.
fn inset(cy: i32) -> (i32, i32, i32) {
    let line = px(TEXT).min(cy);
    (px(SIDE), (cy - line) / 2, line)
}

unsafe fn calc_size(_h: HWND, r: &mut RECT) {
    let (left, top, line) = inset(r.bottom - r.top);
    *r = RECT { left: r.left + left, top: r.top + top, right: (r.right - px(12)).max(r.left + left), bottom: r.top + top + line };
}

unsafe fn frame(h: HWND) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(h, &mut r);
        OffsetRect(&mut r, -r.left, -r.top);
        let (left, top, line) = inset(r.bottom);
        let dc = GetWindowDC(h);
        // the text itself is the control's: only the frame around it is painted here
        ExcludeClipRect(dc, left, top, r.right - px(12), top + line);
        let p = pal();
        draw::fill(dc, &r, p.bg);
        let edge = mix(p.bg, p.text, if GetFocus() == h { 0.36 } else { 0.18 });
        draw::round(dc, &r, if style::style().square() { 0 } else { px(24) }, search_back(), Some(edge));
        draw::glyph(dc, "\u{E721}", RECT { left: px(8), right: px(SIDE - 4), ..r }, p.dim, 10);
        ReleaseDC(h, dc);
    }
}

fn hint(h: HWND) {
    let Some(s) = HINTS.with_borrow(|v| v.iter().find(|x| x.0 == h as isize).map(|x| x.1.clone())) else { return };
    let (cx, cy) = client(h);
    let left = (super::send(h, EM_GETMARGINS, 0, 0) & 0xffff) as i32; // where typed text starts
    unsafe {
        HideCaret(h);
        let dc = GetDC(h);
        let old = SelectObject(dc, ui_font());
        SetBkMode(dc, TRANSPARENT as i32);
        winrust_common::dwrite::draw_text(dc, &s, RECT { left, top: 0, right: cx, bottom: cy }, pal().dim, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        ShowCaret(h);
    }
}

unsafe fn on_msg(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    unsafe {
        match msg {
            WM_PAINT => {
                let done = DefSubclassProc(h, msg, wp, lp);
                if GetWindowTextLengthW(h) == 0 {
                    hint(h);
                }
                Some(done)
            }
            WM_NCDESTROY => {
                RemovePropW(h, w("wr-search").as_ptr());
                HINTS.with_borrow_mut(|v| v.retain(|x| x.0 != h as isize));
                None
            }
            _ => None,
        }
    }
}

/// Ctrl+F: the keyboard goes there and all its text is selected.
pub fn focus_search(h: HWND) {
    unsafe { SetFocus(h) };
    super::send(h, EM_SETSEL, 0, -1);
}
