//! topbar: the window that shows the dock while its icons are up, a little wider and higher than the dock itself. It covers
//! the dock, which keeps its last look under it. On the glass the pointer goes through to the dock; what stands out over it
//! takes the clicks and hands them on.
use super::*;
use crate::paint::{FrameBuf, frame_buffer};
use windows_sys::Win32::Graphics::GdiPlus::GdipGetImageGraphicsContext;

/// What is drawn over the glass, in the dock's coordinates.
#[derive(Clone, Copy)]
pub(in crate::mac) enum Item {
    Icon(HICON, [f32; 3], f32),       // left, top and size; how dark (`draw_icon`)
    Fill([f32; 4], f32, u32, f32), // left, top, width and height; corner radius, colour, opacity
}

/// Takes what the dock draws where the wave moves it: straight onto the dock at rest, else kept for the window over it.
pub(in crate::mac) struct Stage {
    dc: HDC,
    up: bool,
    items: Vec<Item>,
}

impl Stage {
    pub(in crate::mac) fn new(dc: HDC, up: bool) -> Self {
        Stage { dc, up, items: Vec::new() }
    }

    pub(in crate::mac) unsafe fn fill(&mut self, [x, y, w, h]: [f32; 4], rad: f32, c: u32, a: f32) {
        if self.up {
            self.items.push(Item::Fill([x, y, w, h], rad, c, a));
        } else {
            fill_round(self.dc, x, y, w, h, rad, c, a);
        }
    }

    pub(in crate::mac) unsafe fn icon(&mut self, ic: HICON, [x, y, s]: [f32; 3], dark: f32) {
        if self.up {
            self.items.push(Item::Icon(ic, [x, y, s], dark));
        } else {
            draw_icon(self.dc, ic, x, y, s, dark);
        }
    }

    /// The frame is complete: `cover` shows it, or takes the window away.
    pub(in crate::mac) fn done(self) {
        if !second::lent() {
            STAGED.set(self.up.then_some(self.items));
        }
    }
}

#[derive(Clone, Copy)]
struct Win {
    hwnd: HWND,
    shown: bool,
    leaving: bool, // the dock is whole again: this window goes with the next frame
}

thread_local! {
    static STAGED: RefCell<Option<Vec<Item>>> = const { RefCell::new(None) };
    static WIN: Cell<Win> = const { Cell::new(Win { hwnd: null_mut(), shown: false, leaving: false }) };
    static BUF: Cell<FrameBuf> = const { Cell::new(FrameBuf::EMPTY) };
}

#[cfg(test)]
pub(super) fn staged() -> Vec<Item> {
    STAGED.take().unwrap_or_default()
}

/// Room the grown dock needs at each side and over it. The same for every frame, so the window stands still.
pub(super) fn margins(h: i32) -> (i32, i32) {
    let icon = icon_rest();
    ((cell() as f32 * REACH * (MOST - 1.0) / 2.0).ceil() as i32 + 2, over(h as f32, icon, icon * MOST).ceil() as i32 + sc(10))
}

/// Shows the frame of the main dock `hwnd` (`bits`: `w` x `h` pixels) with its icons up, in place of showing the dock.
/// False when they are down: the dock shows itself.
pub(crate) unsafe fn cover(hwnd: HWND, bits: *mut u32, w: i32, h: i32) -> bool {
    if liquid::live::taking() {
        return true;
    }
    let win = WIN.get();
    let Some(items) = STAGED.take().filter(|_| !bits.is_null()) else {
        if win.leaving {
            hide_window();
        } else if win.shown {
            // one frame later, so that the icons are never missing in between
            WIN.set(Win { leaving: true, ..win });
            BUSY.set(true);
        }
        return false;
    };
    let over = window();
    if over.is_null() {
        return false;
    }
    liquid::finish(hwnd, bits, w, h);
    let wave = ST.with_borrow(|s| s.wave);
    let (side, up) = margins(h);
    let (ow, oh) = (w + 2 * side, h + up);
    let screen = GetDC(null_mut());
    let (dc, out) = BUF.with(|b| frame_buffer(b, screen, ow, oh, true));
    ReleaseDC(null_mut(), screen);
    if out.is_null() {
        return false;
    }
    compose(std::slice::from_raw_parts(bits, (w * h) as usize), (w, h), &wave, &items, out);
    let (bx, by) = bar_pos();
    let (dst, size, src) = (POINT { x: bx - side, y: by - up }, SIZE { cx: ow, cy: oh }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(over, null_mut(), &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    WIN.set(Win { hwnd: over, shown: true, leaving: false });
    if !win.shown {
        SetWindowPos(over, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    let hot = HOT.get();
    if hot >= 0 {
        crate::popups::tip_follow(tip_cx(&layout(w), hot));
    }
    true
}

/// The dock `frame` (`w` x `h`, premultiplied) spread by `wave` and `items` over it, into `out` with `margins` around.
pub(super) unsafe fn compose(frame: &[u32], (w, h): (i32, i32), wave: &Wave, items: &[Item], out: *mut u32) {
    let (side, up) = margins(h);
    let (ow, oh) = (w + 2 * side, h + up);
    let px = std::slice::from_raw_parts_mut(out, (ow * oh) as usize);
    px.fill(0);
    let (cols, high) = (columns(wave, w, side), h as f32);
    // the glass rises a little where the wave is, soft as jelly: each column is that much higher
    let rise: Vec<f32> = cols.iter().map(|c| c.map_or(0.0, |c| wave.rise(c as f32) * sc(6) as f32)).collect();
    for y in -up..h {
        let dst = &mut px[((y + up) * ow) as usize..((y + 1 + up) * ow) as usize];
        for ((d, c), &r) in dst.iter_mut().zip(&cols).zip(&rise) {
            let Some(c) = *c else { continue };
            if r < 0.02 {
                if y >= 0 { *d = frame[(y * w + c) as usize]; }
                continue;
            }
            let sy = (y as f32 + 0.5 + r) * high / (high + r) - 0.5;
            if sy <= -1.0 { continue; }
            let (i, f) = (sy.floor() as i32, (sy.rem_euclid(1.0) * 256.0) as u32);
            let at = |i: i32| if i < 0 { 0 } else { frame[(i.min(h - 1) * w + c) as usize] };
            *d = mix(at(i), at(i + 1), f);
        }
    }
    let (mut bmp, mut g): (*mut GpBitmap, *mut GpGraphics) = (null_mut(), null_mut());
    if GdipCreateBitmapFromScan0(ow, oh, ow * 4, PARGB, out as *mut u8, &mut bmp) != 0 || bmp.is_null() {
        return;
    }
    if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
        icons::smooth(g);
        let (dx, dy) = (side as f32, up as f32);
        for i in items {
            match *i {
                Item::Icon(ic, [x, y, s], dark) => icons::draw_icon_on(g, ic, x + dx, y + dy, s, dark),
                Item::Fill([x, y, w, h], rad, c, a) if a > 0.004 && w > 0.0 && h > 0.0 => shapes::fill_on(g, [x + dx, y + dy, w, h], rad, c, a),
                Item::Fill(..) => {}
            }
        }
        GdipDeleteGraphics(g);
    }
    GdipDisposeImage(bmp as *mut GpImage);
    // the see-through corners of an icon belong to it too: Windows gives clicks on empty pixels to what is behind
    for i in items {
        let Item::Icon(_, [x, y, s], _) = *i else { continue };
        let (l, r) = ((x as i32 + side).clamp(0, ow), ((x + s) as i32 + side).clamp(0, ow));
        for yy in (y as i32 + up).clamp(0, up)..up {
            px[(yy * ow + l) as usize..(yy * ow + r) as usize].iter_mut().filter(|p| **p == 0).for_each(|p| *p = 0x0100_0000);
        }
    }
}

/// `f` 256ths of the way from the pixel `p` to `q`.
fn mix(p: u32, q: u32, f: u32) -> u32 {
    let ch = |m: u32| (((p & m) as u64 * (256 - f) as u64 + (q & m) as u64 * f as u64) >> 8) as u32 & m;
    ch(0xFF) | ch(0xFF00) | ch(0xFF_0000) | ch(0xFF00_0000)
}

/// For each column of the window, the column of the dock at rest it shows (None: past the dock's ends).
pub(super) fn columns(wave: &Wave, w: i32, side: i32) -> Vec<Option<i32>> {
    let mut u = 0;
    let edge = |u: i32| wave.x(u as f32).round() as i32;
    (-side..w + side)
        .map(|x| {
            while u < w && edge(u + 1) <= x {
                u += 1;
            }
            (u < w && edge(u) <= x).then_some(u)
        })
        .collect()
}

/// The pointer is on an icon where it stands out over the dock.
pub(crate) unsafe fn holds() -> bool {
    let win = WIN.get();
    let mut p: POINT = zeroed();
    win.shown && GetCursorPos(&mut p) != 0 && p.y < bar_pos().1 && WindowFromPoint(p) == win.hwnd
}

/// The row `y` of the dock `hwnd` a pointer stands for: over the dock, on a grown icon, it is on that icon's cell.
pub(crate) fn onto(hwnd: HWND, y: i32) -> i32 {
    if y < 0 && WIN.get().shown && hwnd as isize == BAR.load(Relaxed) && y >= -margins(bar_height()).1 { 0 } else { y }
}

unsafe fn hide_window() {
    let win = WIN.get();
    WIN.set(Win { shown: false, leaving: false, ..win });
    if !win.hwnd.is_null() {
        ShowWindow(win.hwnd, SW_HIDE);
    }
}

/// The dock leaves, or is no dock any more: what is over it goes at once.
pub(crate) unsafe fn hide() {
    left();
    ST.with_borrow_mut(|s| s.up = (0.0, 0.0));
    STAGED.set(None);
    hide_window();
}

unsafe fn window() -> HWND {
    let old = WIN.get().hwnd;
    if !old.is_null() && IsWindow(old) != 0 {
        return old;
    }
    let h = create(BAR.load(Relaxed) as HWND);
    if !h.is_null() {
        liquid::aside(h, true); // the dock's glass does not see it
        WIN.set(Win { hwnd: h, ..WIN.get() });
    }
    h
}

/// The window over `dock`, which owns it: so Windows keeps it over the dock, also when that comes up over other windows.
pub(super) unsafe fn create(dock: HWND) -> HWND {
    let (hi, class) = (GetModuleHandleW(null()), wide("topbar_zoom"));
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed() });
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED;
    CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, dock, null_mut(), hi, null())
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let bar = BAR.load(Relaxed) as HWND;
    match msg {
        // on the glass the dock itself has the pointer
        WM_NCHITTEST => return if ((lp >> 16) as i16 as i32) < bar_pos().1 { HTCLIENT as LRESULT } else { HTTRANSPARENT as LRESULT },
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP => {
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            let mut p = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            MapWindowPoints(hwnd, bar, &mut p, 1);
            SendMessageW(bar, msg, wp, (p.y as LPARAM) << 16 | (p.x as LPARAM & 0xffff));
        }
        WM_MOUSEWHEEL => _ = SendMessageW(bar, msg, wp, lp),
        WM_MOUSELEAVE => {
            let (mut p, mut r): (POINT, RECT) = (zeroed(), zeroed());
            GetCursorPos(&mut p);
            GetWindowRect(bar, &mut r);
            if PtInRect(&r, p) == 0 {
                SendMessageW(bar, msg, wp, lp);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
