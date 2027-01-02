//! Atmosphere's scrollbar, horizontal in List view. A clipped sibling covers just the native scrollbar,
//! so ListView keeps its layout, keyboard navigation, scroll range and wheel speed.
//! No custom margin when the list fits and no background timer while idle.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TRACKMOUSEEVENT, TME_LEAVE, TrackMouseEvent};

mod motion;
pub(super) unsafe fn commit_wheel(list:HWND, horizontal:bool, delta:i32) {
    motion::commit_axis(list,horizontal,delta);
}
use winrust_common::style::atmos::scroll::{Range, Thumb};

const FADE: usize = 0x5743;

#[derive(Clone, Copy, Default)]
struct Bar {
    range: Range,
    horizontal: bool,
    header: i32,
    height: i32,
    drag: Option<(i32, i32)>, // grab offset and requested top, including an overshoot at either end
    pose: Option<motion::Pose>,
    landing: Option<motion::Landing>,
    hot: bool,
    from: f32,
    changed: u64,
}

impl Bar {
    fn thumb(self) -> Option<Thumb> {
        let start = self.header + sc(4);
        self.range.geometry(start, self.height - start - sc(4), sc(26))
    }
    fn level(self) -> f32 {
        let to = if self.hot { 1. } else { 0. };
        let t = (now().saturating_sub(self.changed) as f32 / 116.).min(1.);
        self.from + (to - self.from) * ease(t)
    }
}

// One entry per list, including the alternate grouped view. Do not retain a
// borrow across Win32 calls: a scroll can synchronously hide or resize a list.
thread_local! { static BARS: RefCell<HashMap<usize, Bar>> = RefCell::default(); }
fn state(h: HWND) -> Bar { BARS.with_borrow(|b| b.get(&(h as usize)).copied().unwrap_or_default()) }
fn set(h: HWND, bar: Bar) { BARS.with_borrow_mut(|b| { b.insert(h as usize, bar); }); }
fn active() -> bool { winrust_common::style::atmos::current().is_some() && !desk() }

pub(super) unsafe fn attach(list: HWND) {
    if desk() { return; }
    let mut existing = 0;
    if GetWindowSubclass(list, Some(monitor), FADE, &mut existing) != 0 {
        sync(list, existing as HWND, true);
        return;
    }
    if !active() { return; }
    let h = CreateWindowExW(WS_EX_NOPARENTNOTIFY, w("Static").as_ptr(), ptr::null(), WS_CHILD | WS_CLIPSIBLINGS,
        0, 0, 0, 0, GetParent(list), ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
    if h.is_null() { return; }
    if SetWindowSubclass(h, Some(control), FADE, list as usize) == 0
        || SetWindowSubclass(list, Some(monitor), FADE, h as usize) == 0 {
        DestroyWindow(h);
        return;
    }
    let style = GetWindowLongW(list, GWL_STYLE) as u32;
    SetWindowLongW(list, GWL_STYLE, (style | WS_CLIPSIBLINGS) as i32);
    sync(list, h, true);
}

unsafe extern "system" fn monitor(list: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    let h = data as HWND;
    if matches!(m, WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL | LVM_SCROLL | LVM_ENSUREVISIBLE | WM_KEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN)
        && !motion::committing(list) {
        motion::interrupt(h, list);
    }
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(list, Some(monitor), FADE);
        let mut owner = 0;
        if GetWindowSubclass(h, Some(control), FADE, &mut owner) != 0 && owner == list as usize {
            set(h, Bar::default());
            DestroyWindow(h);
        }
    }
    let result = DefSubclassProc(list, m, wp, lp);
    match m {
        WM_WINDOWPOSCHANGED | WM_SIZE | WM_SHOWWINDOW | WM_STYLECHANGED | LVM_SETVIEW
        | LVM_SETITEMCOUNT | WM_THEMECHANGED | WM_SETFONT => sync(list, h, true),
        WM_SETREDRAW if wp != 0 => sync(list, h, true),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_VSCROLL | WM_HSCROLL | LVM_SCROLL | LVM_ENSUREVISIBLE | WM_PAINT | WM_KEYDOWN => sync(list, h, false),
        _ => {}
    }
    result
}

unsafe fn sync(list: HWND, h: HWND, layout: bool) {
    if motion::committing(list) { return; }
    let style = GetWindowLongW(list, GWL_STYLE) as u32;
    let visible = GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
    let horizontal = style & WS_HSCROLL != 0 && SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_LIST as isize;
    let axis = if horizontal { SB_HORZ } else { SB_VERT };
    let show = style & WS_VISIBLE != 0 && (horizontal || style & WS_VSCROLL != 0) && active();
    let Some(range) = (if show { Range::from_bar(list, axis) } else { None }) else {
        if visible {
            set(h, Bar::default());
            if GetCapture() == h { ReleaseCapture(); }
            KillTimer(h, FADE);
            ShowWindow(h, SW_HIDE);
        }
        return;
    };
    let mut b = state(h);
    let layout = layout || b.horizontal != horizontal;
    if b.horizontal != horizontal {
        b = Bar { horizontal, ..Bar::default() };
        set(h, b);
        if GetCapture() == h { ReleaseCapture(); }
    }
    if !layout && visible && b.range == range { return; }
    if layout || range != b.range {
        b.landing = None;
        if b.drag.is_none() { b.pose = None; }
    }
    b.range = range;
    if layout || !visible {
        let mut a = RECT::default();
        let mut c = RECT::default();
        if GetWindowRect(list, &mut a) == 0 || GetClientRect(list, &mut c) == 0 { return; }
        let mut at = if horizontal { POINT { x: 0, y: c.bottom } } else { POINT { x: c.right, y: 0 } };
        ClientToScreen(list, &mut at);
        let (width, height) = if horizontal { (c.right, a.bottom - at.y) } else { (a.right - at.x, c.bottom) };
        if width <= 0 || height <= 0 { ShowWindow(h, SW_HIDE); return; }
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        let mut r = RECT::default();
        b.header = if !horizontal && !hdr.is_null() && GetWindowLongW(hdr, GWL_STYLE) as u32 & WS_VISIBLE != 0
            && GetWindowRect(hdr, &mut r) != 0 { (r.bottom - at.y).clamp(0, c.bottom) } else { 0 };
        b.height = if horizontal { width } else { height };
        ScreenToClient(GetParent(list), &mut at);
        set(h, b);
        SetWindowPos(h, HWND_TOP, at.x, at.y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    } else { set(h, b); }
    InvalidateRect(h, ptr::null(), 0);
}

pub(super) unsafe fn invalidate_thumb(list:HWND) {
    let mut h=0;
    if GetWindowSubclass(list,Some(monitor),FADE,&mut h)!=0 && h!=0 {
        InvalidateRect(h as HWND,ptr::null(),0);
    }
}

unsafe fn paint_bar(h: HWND, dc: HDC, list:HWND) {
    let mut area = RECT::default();
    if GetClientRect(h, &mut area) == 0 || area.right <= 0 || area.bottom <= 0 { return; }
    let b = state(h);
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, area.right, area.bottom);
    let buffered = !mem.is_null() && !bmp.is_null();
    let buf = if buffered { mem } else { dc };
    let old = if buffered { SelectObject(mem, bmp) } else { ptr::null_mut() };
    paint::fill_flat(buf, area, listbg(), 0);
    if b.header > 0 {
        let head = rc(0, 0, area.right, b.header);
        paint::fill_flat(buf,head,pal().bg,0);
        paint::fill_flat(buf,RECT {top:head.bottom-1,..head},pal().line,0);
    }
    if let Some(t) = b.thumb() {
        let level = b.level();
        let width = ((4. + 4. * level) * scale()).round() as i32;
        let cross = if b.horizontal { area.bottom } else { area.right };
        let left = ((cross - width) / 2).max(0);
        let y = if let Some(p)=b.pose {p.top.clamp(t.start,t.start+t.travel)}
            else {smooth_scroll::thumb(list,t.travel).map_or(t.top,|px|t.start+px)};
        let color = winrust_common::style::atmos::scroll::ink(*pal(), level);
        let rect = if b.horizontal { rc(y, left, y + t.length, cross - left) } else { rc(left, y, cross - left, y + t.length) };
        paint::fill_flat(buf, rect, color, cross - 2 * left);
    }
    if buffered {
        BitBlt(dc, 0, 0, area.right, area.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
    }
    if !bmp.is_null() { DeleteObject(bmp); }
    if !mem.is_null() { DeleteDC(mem); }
}

unsafe fn heat(h: HWND, hot: bool) {
    let mut b = state(h);
    if b.hot == hot { return; }
    b.from = b.level();
    b.hot = hot;
    b.changed = now();
    set(h, b);
    if hot {
        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
        TrackMouseEvent(&mut track);
    }
    winrust_common::frames::next(h, FADE);
    InvalidateRect(h, ptr::null(), 0);
}

unsafe fn unit(list: HWND) -> i32 {
    match SendMessageW(list, LVM_GETVIEW, 0, 0) as u32 {
        LV_VIEW_LIST => return (SendMessageW(list, LVM_GETITEMSPACING, 1, 0) as u16 as i32).max(1),
        LV_VIEW_DETAILS => {}
        _ => return 1,
    }
    let row = SendMessageW(list, LVM_GETTOPINDEX, 0, 0);
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..Default::default() };
    if SendMessageW(list, LVM_GETITEMRECT, row as usize, &mut r as *mut _ as isize) != 0 { (r.bottom - r.top).max(1) }
    else { sc(DETAILS_ROW_H) }
}

pub(super) unsafe fn viewport(list: HWND) -> Option<(i32, i64)> {
    let mut h = 0;
    if GetWindowSubclass(list, Some(monitor), FADE, &mut h) == 0 { return None; }
    let b = state(h as HWND);
    Some((b.header, b.pose?.offset?))
}

unsafe extern "system" fn control(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    let list = data as HWND;
    let y = if state(h).horizontal { lp as i16 as i32 } else { (lp >> 16) as i16 as i32 };
    match m {
        WM_ERASEBKGND => return 1,
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            paint_bar(h, dc, list);
            EndPaint(h, &ps);
            return 0;
        }
        WM_PRINTCLIENT | WM_PRINT => { paint_bar(h, wp as HDC, list); return 0; }
        WM_TIMER if wp == FADE => {
            motion::frame(h, list);
            return 0;
        }
        WM_MOUSEMOVE => {
            heat(h, y >= state(h).header || GetCapture() == h);
            if GetCapture() == h { motion::pointer(h, y, false); }
            return 0;
        }
        WM_MOUSELEAVE => { if GetCapture() != h { heat(h, false); } return 0; }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if y >= state(h).header => {
            smooth_scroll::cancel(list);
            SetFocus(list);
            SetCapture(h);
            heat(h, true);
            motion::pointer(h, y, true);
            return 0;
        }
        WM_LBUTTONUP if GetCapture() == h => { motion::pointer(h, y, false); ReleaseCapture(); return 0; }
        WM_CANCELMODE if GetCapture() == h => { ReleaseCapture(); return 0; }
        WM_CAPTURECHANGED => {
            motion::finish(h, list);
            let mut p = POINT::default();
            heat(h, GetCursorPos(&mut p) != 0 && WindowFromPoint(p) == h);
            InvalidateRect(h, ptr::null(), 0);
            return 0;
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => return SendMessageW(list, m, wp, lp),
        WM_NCDESTROY => {
            KillTimer(h, FADE);
            BARS.with_borrow_mut(|bars| { bars.remove(&(h as usize)); });
            RemoveWindowSubclass(h, Some(control), FADE);
        }
        _ => {}
    }
    DefSubclassProc(h, m, wp, lp)
}
