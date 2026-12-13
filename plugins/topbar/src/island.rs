//! topbar: the Dynamic Island, a pill (or a notch hanging from the top edge) in the middle of the top of the
//! primary screen. Three sizes, animated with a spring between them:
//!   - slim:     a thin line, when "fold into a thin line" is on and nothing plays, or after a right click;
//!   - compact:  the clock, or a moving equalizer and the track's title while music plays;
//!   - expanded: time and date, the track with previous / play-pause / next, the battery.
//! It opens while the pointer is over it, a click keeps it open (a second click lets it go), a right click folds it.
//! A new track opens it for a few seconds. It hides while a fullscreen app runs.
//!
//! It is painted in the bar's colours and transparency (the style, custom colours, opacity), re-read every frame.
//! The window is layered with per-pixel alpha (UpdateLayeredWindow): GDI draws the content on an opaque canvas,
//! GDI+ draws the pill's anti-aliased outline as a mask, and the mask becomes the alpha, so the corners stay smooth at
//! any size (a window region would be jagged).
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const CLASS: &str = "topbar_island";
const TIMER: usize = 1;
const FRAME_MS: u32 = 16;
const IDLE_MS: u32 = 1000; // the clock and the media poll when nothing moves

// sizes in logical px (width, height)
const SLIM: (f32, f32) = (96.0, 6.0);
const COMPACT: (f32, f32) = (150.0, 32.0);
const COMPACT_MEDIA: (f32, f32) = (230.0, 32.0);
const EXPANDED: (f32, f32) = (400.0, 96.0);
const TOP_GAP: f32 = 8.0; // above a floating island
const NOTCH_EXTRA: f32 = 4.0; // a notch is a little taller: its top half sits under the screen edge

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Size {
    Slim,
    Compact,
    Expanded,
}

struct State {
    hwnd: HWND,
    // the animated shape: current and velocity of width and height, logical px
    w: f32,
    h: f32,
    vw: f32,
    vh: f32,
    alpha: f32, // fades in and out with the setting / fullscreen
    hover: bool,
    pinned: bool,      // a click keeps it open
    folded: bool,      // a right click folded it to the line until the next click / hover
    peek_until: u64,   // a new track opens it until this tick
    hot: i32,          // the media button under the pointer: 0 previous, 1 play / pause, 2 next, -1 none
    track: String,     // the last title seen, to notice a new one
    phase: f32,        // the equalizer's animation clock
    shown: bool,
}

thread_local! {
    static ST: RefCell<State> = const { RefCell::new(State {
        hwnd: null_mut(), w: 0.0, h: 0.0, vw: 0.0, vh: 0.0, alpha: 0.0, hover: false, pinned: false, folded: false,
        peek_until: 0, hot: -1, track: String::new(), phase: 0.0, shown: false,
    }) };
}
static POLLING: AtomicBool = AtomicBool::new(false);

fn on() -> bool {
    crate::opt(Opt::Island) != 0
}
fn notch() -> bool {
    crate::opt(Opt::IslandNotch) != 0
}
fn slim_allowed() -> bool {
    crate::opt(Opt::IslandSlim) != 0
}
fn media() -> Option<crate::quick::Media> {
    crate::quick::MEDIA.lock().ok().and_then(|m| m.clone())
}
fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// A fullscreen game, video or presentation, as Windows itself reports it (QUNS_BUSY / D3D fullscreen / presentation).
/// Not the bar's own rule: a maximized app must never hide the island.
unsafe fn fullscreen_app() -> bool {
    let mut q = 0;
    windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut q) >= 0 && matches!(q, 2..=4)
}

/// Which size the island wants now. Pure, so the rules have tests.
pub(crate) fn target(hover: bool, pinned: bool, folded: bool, peek: bool, slim_ok: bool, playing: bool) -> Size {
    if hover || pinned || peek {
        Size::Expanded
    } else if folded || (slim_ok && !playing) {
        Size::Slim
    } else {
        Size::Compact
    }
}

fn dims(s: Size, playing: bool) -> (f32, f32) {
    let (w, h) = match s {
        Size::Slim => SLIM,
        Size::Compact if playing => COMPACT_MEDIA,
        Size::Compact => COMPACT,
        Size::Expanded => EXPANDED,
    };
    (w, h + if notch() { NOTCH_EXTRA } else { 0.0 })
}

/// One step of a critically-damped-ish spring toward `to` (Apple's island overshoots a touch: so does this).
pub(crate) fn spring(x: f32, v: f32, to: f32, dt: f32) -> (f32, f32) {
    const K: f32 = 260.0; // stiffness
    const D: f32 = 26.0; // damping
    let a = K * (to - x) - D * v;
    let v = v + a * dt;
    (x + v * dt, v)
}

/// The window's top-left y in screen px: under a bar at the top, else at the screen edge (a notch touches it).
unsafe fn top_y() -> i32 {
    let base = if at_top() { bar_h() } else { 0 };
    base + if notch() { 0 } else { sc(TOP_GAP as i32) }
}

/// Media buttons in the expanded island, in window px for a window `w` x `h`.
fn media_buttons(w: i32, h: i32) -> [RECT; 3] {
    let (bs, gap) = (sc(34), sc(4));
    let right = w - sc(70); // the battery stays right of them
    let y = h - sc(12) - bs;
    let mut out = [RECT { left: 0, top: 0, right: 0, bottom: 0 }; 3];
    for (i, r) in out.iter_mut().enumerate() {
        let x = right - (3 - i as i32) * (bs + gap);
        *r = RECT { left: x, top: y, right: x + bs, bottom: y + bs };
    }
    out
}

fn hit(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// Creates the window once (on the bar's thread) and shows or hides it for the setting. Safe to call any time.
pub(crate) unsafe fn update() {
    if ST.with_borrow(|s| s.hwnd.is_null()) {
        if !on() {
            return; // nothing to make until it is switched on
        }
        let hi = GetModuleHandleW(null());
        let class = wide(CLASS);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_HAND), lpszClassName: class.as_ptr(), ..zeroed() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED, class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null());
        if h.is_null() {
            return;
        }
        let playing = media().is_some_and(|m| m.playing);
        let (w0, h0) = dims(target(false, false, false, false, slim_allowed(), playing), playing);
        ST.with_borrow_mut(|s| {
            s.hwnd = h;
            (s.w, s.h) = (w0 * 0.4, h0 * 0.6); // grows in from a smaller pill
        });
    }
    poll_media();
    let h = ST.with_borrow(|s| s.hwnd);
    SetTimer(h, TIMER, FRAME_MS, None); // step() fades it in or out and slows the timer when it rests
}

/// Reads the media session on a worker thread (WinRT calls wait); one at a time.
fn poll_media() {
    if POLLING.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        crate::quick::read_media();
        POLLING.store(false, Relaxed);
    });
}

/// One frame: the spring, the fade, the window's place, the drawing; returns whether anything still moves.
unsafe fn step() -> bool {
    let fs = fullscreen_app();
    let want_on = on() && !fs;
    let m = media();
    let playing = m.as_ref().is_some_and(|m| m.playing);
    let t = now();
    let (hwnd, moving) = ST.with_borrow_mut(|s| {
        // a new track peeks for 3 s
        let title = m.as_ref().map(|m| m.title.clone()).unwrap_or_default();
        if !title.is_empty() && title != s.track && !s.track.is_empty() {
            s.peek_until = t + 3000;
        }
        s.track = title;
        let size = target(s.hover, s.pinned, s.folded, t < s.peek_until, slim_allowed(), playing);
        let (tw, th) = dims(size, playing);
        let dt = FRAME_MS as f32 / 1000.0;
        (s.w, s.vw) = spring(s.w, s.vw, tw, dt);
        (s.h, s.vh) = spring(s.h, s.vh, th, dt);
        let ta = if want_on { 1.0 } else { 0.0 };
        s.alpha += (ta - s.alpha) * 0.25;
        if (s.alpha - ta).abs() < 0.01 {
            s.alpha = ta;
        }
        if playing {
            s.phase += dt;
        }
        let settled = (s.w - tw).abs() < 0.3 && (s.h - th).abs() < 0.3 && s.vw.abs() < 1.0 && s.vh.abs() < 1.0 && s.alpha == ta;
        if settled {
            (s.w, s.h, s.vw, s.vh) = (tw, th, 0.0, 0.0);
        }
        // the equalizer moves while music plays in the compact size; an expanded island shows the play state instead
        let animating = !settled || (playing && size == Size::Compact && s.alpha > 0.0);
        (s.hwnd, animating)
    });
    let alpha = ST.with_borrow(|s| s.alpha);
    if alpha <= 0.0 {
        if ST.with_borrow(|s| s.shown) {
            ShowWindow(hwnd, SW_HIDE);
            ST.with_borrow_mut(|s| s.shown = false);
        }
        return moving;
    }
    render(hwnd, m.as_ref());
    // another app may have pushed itself to the top band: take the top again (no move, no size, no activation)
    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    moving
}

/// Draws the island into a 32-bit top-down DIB and hands it to the layered window.
unsafe fn render(hwnd: HWND, m: Option<&crate::quick::Media>) {
    let (lw, lh, alpha, phase, hot, expanded_ish) = ST.with_borrow(|s| (s.w, s.h, s.alpha, s.phase, s.hot, s.h > (COMPACT.1 + EXPANDED.1) / 2.0));
    let (w, h) = (sc(lw.round() as i32).max(2), sc(lh.round() as i32).max(2));
    let sx = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
    let sy = top_y();

    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB as u32, ..zeroed() };
    let mut bits: *mut std::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        return;
    }
    let old = SelectObject(dc, bmp);
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);

    // 1. the mask: the pill (or the notch, its top corners square under the screen edge) in white, anti-aliased
    px.fill(0);
    let radius = if notch() { (h as f32).min(sc(26) as f32) } else { h as f32 }; // a capsule: diameter = height
    pill_mask(dc, w, h, radius, notch());
    let mask: Vec<u8> = px.iter().map(|p| (p >> 8 & 0xFF) as u8).collect(); // green channel = coverage

    // 2. the content on the bar's own colours, a hairline of its line colour around it
    let p = pal();
    let dib = |c: u32| (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255); // COLORREF -> DIB pixel
    px.fill(dib(p.line));
    let inset = sc(1).max(1) as f32;
    let (iy, ih) = if notch() { (0.0, h as f32 - inset) } else { (inset, h as f32 - 2.0 * inset) };
    gp_rounded(dc, inset, iy, w as f32 - 2.0 * inset, ih, (radius - 2.0 * inset).max(1.0), notch(), 0xFF00_0000 | dib(p.bg));
    SetBkMode(dc, TRANSPARENT as i32);
    let fonts = island_fonts();
    let (white, dim, accent) = (p.text, p.dim, p.accent);
    let top_pad = if notch() { sc(NOTCH_EXTRA as i32) } else { 0 };
    let (time, date) = clock_texts();
    if h > sc(14) {
        if expanded_ish {
            // left: big time over the date
            SelectObject(dc, fonts.big);
            text(dc, &time, RECT { left: sc(22), top: top_pad + sc(10), right: sc(150), bottom: top_pad + sc(46) }, white, DT_LEFT);
            SelectObject(dc, fonts.small);
            text(dc, &date, RECT { left: sc(22), top: top_pad + sc(44), right: sc(150), bottom: top_pad + sc(62) }, dim, DT_LEFT);
            // middle: the track
            let tx = sc(150);
            let btn = media_buttons(w, h);
            match m {
                Some(m) => {
                    SelectObject(dc, fonts.semi);
                    let title = if m.title.is_empty() { t!("Без названия", "Untitled", ja: "タイトルなし", pt: "Sem título", zh: "无标题") } else { m.title.as_str() };
                    text(dc, title, RECT { left: tx, top: top_pad + sc(10), right: w - sc(20), bottom: top_pad + sc(30) }, white, DT_LEFT);
                    SelectObject(dc, fonts.small);
                    text(dc, &m.artist, RECT { left: tx, top: top_pad + sc(30), right: w - sc(20), bottom: top_pad + sc(48) }, dim, DT_LEFT);
                    SelectObject(dc, fonts.glyph);
                    for (i, r) in btn.iter().enumerate() {
                        if r.bottom > h {
                            continue; // still growing: the buttons appear once they fit
                        }
                        if hot == i as i32 {
                            round_fill(dc, *r, p.hover, (r.bottom - r.top) as f32);
                        }
                        let g = match i { 0 => "\u{E892}", 2 => "\u{E893}", _ if m.playing => "\u{E769}", _ => "\u{E768}" };
                        text(dc, g, *r, white, DT_CENTER);
                    }
                }
                None => {
                    SelectObject(dc, fonts.small);
                    text(dc, t!("Ничего не воспроизводится", "Nothing playing", ja: "再生中のメディアはありません", pt: "Nada em reprodução", zh: "没有正在播放的内容"), RECT { left: tx, top: top_pad + sc(10), right: w - sc(80), bottom: top_pad + sc(30) }, dim, DT_LEFT);
                }
            }
            // right: the battery
            let (pct, ac) = BAT.get();
            if pct >= 0 {
                let br = RECT { left: w - sc(66), top: h - sc(46), right: w - sc(16), bottom: h - sc(12) };
                SelectObject(dc, fonts.glyph);
                let c = if ac { rgb(48, 209, 88) } else if pct <= 15 { rgb(255, 69, 58) } else { white };
                text(dc, if ac { "\u{E83E}" } else { "\u{E83F}" }, RECT { right: br.left + sc(20), ..br }, c, DT_CENTER);
                SelectObject(dc, fonts.small);
                text(dc, &format!("{pct}%"), RECT { left: br.left + sc(20), ..br }, white, DT_RIGHT);
            }
        } else if let Some(m) = m.filter(|m| m.playing) {
            // compact with music: the equalizer on the left, the title on the right
            let mid = top_pad + (h - top_pad) / 2;
            equalizer(dc, sc(16), mid, phase, accent);
            SelectObject(dc, fonts.small);
            text(dc, &m.title, RECT { left: sc(44), top: top_pad, right: w - sc(16), bottom: h }, white, DT_LEFT);
        } else {
            // compact: the clock
            SelectObject(dc, fonts.semi);
            text(dc, &time, RECT { left: 0, top: top_pad, right: w, bottom: h }, white, DT_CENTER);
        }
    }

    // 3. coverage -> premultiplied alpha; GDI left alpha 0 everywhere, so it is set from the mask alone
    let a_all = (alpha.clamp(0.0, 1.0) * 255.0 * i18n::style::bar_opacity() as f32 / 100.0) as u32; // the bar's transparency too
    for (p, &c) in px.iter_mut().zip(mask.iter()) {
        let a = c as u32 * a_all / 255;
        let (r, g, b) = ((*p >> 16 & 255) * a / 255, (*p >> 8 & 255) * a / 255, (*p & 255) * a / 255);
        *p = a << 24 | r << 16 | g << 8 | b;
    }

    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let (dst, size, src) = (POINT { x: sx, y: sy }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    UpdateLayeredWindow(hwnd, screen, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    if !ST.with_borrow(|s| s.shown) {
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        ST.with_borrow_mut(|s| s.shown = true);
    }
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
}

/// Four bars that bounce out of step, centred on `mid`, starting at `x`.
unsafe fn equalizer(dc: HDC, x: i32, mid: i32, phase: f32, c: u32) {
    let (bw, gap, maxh) = (sc(3).max(2), sc(2).max(1), sc(14) as f32);
    for i in 0..4 {
        let k = (phase * (5.0 + i as f32 * 1.7) + i as f32 * 1.3).sin() * 0.5 + 0.5;
        let bh = (maxh * (0.3 + 0.7 * k)).round() as i32;
        let bx = x + i * (bw + gap);
        round_fill(dc, RECT { left: bx, top: mid - bh / 2, right: bx + bw, bottom: mid - bh / 2 + bh }, c, bw as f32);
    }
}

/// An anti-aliased rounded rectangle in `c` (GDI+), whatever the style: the island is always round.
unsafe fn round_fill(dc: HDC, r: RECT, c: u32, d: f32) {
    let argb = 0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
    gp_rounded(dc, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, d, false, argb);
}

/// The pill's shape in white on black: `d` is the corner diameter; a notch keeps square top corners.
unsafe fn pill_mask(dc: HDC, w: i32, h: i32, d: f32, square_top: bool) {
    gp_rounded(dc, 0.0, 0.0, w as f32, h as f32, d, square_top, 0xFFFF_FFFF);
}

unsafe fn gp_rounded(dc: HDC, x: f32, y: f32, w: f32, h: f32, d: f32, square_top: bool, argb: u32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        // no GDI+: a plain GDI round rect (jagged, but there)
        let b = CreateSolidBrush((argb >> 16 & 255) | (argb & 0xFF00) | (argb & 255) << 16);
        let (ob, op) = (SelectObject(dc, b), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, x as i32, y as i32, (x + w) as i32 + 1, (y + h) as i32 + 1, d as i32, d as i32);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        DeleteObject(b);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let d = d.min(w).min(h).max(0.5);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if square_top {
        // straight across the top edge, round at the bottom
        windows_sys::Win32::Graphics::GdiPlus::GdipAddPathLine(path, x, y, x + w, y);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    } else {
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    }
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb, &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

struct Fonts {
    big: HFONT,
    semi: HFONT,
    small: HFONT,
    glyph: HFONT,
}

thread_local! {
    static FONTS: RefCell<Option<(Fonts, u32)>> = const { RefCell::new(None) };
}

/// The island's fonts, made again when the scale changes.
unsafe fn island_fonts() -> Fonts {
    let key = SCALE.get().to_bits();
    FONTS.with_borrow_mut(|f| {
        if f.as_ref().is_none_or(|(_, k)| *k != key) {
            if let Some((old, _)) = f.take() {
                for h in [old.big, old.semi, old.small, old.glyph] {
                    DeleteObject(h);
                }
            }
            let (face, gface) = (wide(ui_face()), wide(winrust_common::style::icon_face()));
            let font = |f: &[u16], px: i32, wt: i32| CreateFontW(-sc(px), 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 5, 0, f.as_ptr());
            *f = Some((Fonts { big: font(&face, 28, 600), semi: font(&face, 14, 600), small: font(&face, 12, 400), glyph: font(&gface, 16, 400) }, key));
        }
        let (x, _) = f.as_ref().unwrap();
        Fonts { big: x.big, semi: x.semi, small: x.small, glyph: x.glyph }
    })
}

/// The pointer in window px, if it is over the island's rectangle.
unsafe fn pointer_in(hwnd: HWND) -> Option<(i32, i32)> {
    let mut p: POINT = zeroed();
    let mut r: RECT = zeroed();
    GetCursorPos(&mut p);
    GetWindowRect(hwnd, &mut r);
    (p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom).then(|| (p.x - r.left, p.y - r.top))
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TIMER => {
            // the hover follows the pointer itself: WM_MOUSELEAVE misses a pointer that leaves while the window shrinks
            let over = pointer_in(h);
            let (w, hh) = ST.with_borrow(|s| (sc(s.w as i32), sc(s.h as i32)));
            let hot = over.filter(|_| hh > sc(60)).and_then(|(x, y)| media_buttons(w, hh).iter().position(|r| hit(r, x, y))).map_or(-1, |i| i as i32);
            let changed = ST.with_borrow_mut(|s| {
                let hover = over.is_some() && s.alpha > 0.5;
                let c = s.hover != hover || s.hot != hot;
                if hover && !s.hover {
                    s.folded = false; // hovering a folded line opens it again
                }
                (s.hover, s.hot) = (hover, hot);
                c
            });
            let moving = step() || changed;
            // full frame rate only while the shape moves; the equalizer alone gets 20 fps; at rest once a second
            let (hover, alpha) = ST.with_borrow(|s| (s.hover, s.alpha));
            let shape_moves = ST.with_borrow(|s| s.vw.abs() > 1.0 || s.vh.abs() > 1.0 || (s.alpha > 0.0 && s.alpha < 1.0));
            let ms = if shape_moves || changed {
                FRAME_MS
            } else if moving {
                50 // only the equalizer moves
            } else if hover {
                FRAME_MS * 4 // watching the pointer over the buttons
            } else {
                poll_media();
                IDLE_MS
            };
            if !on() && alpha == 0.0 {
                KillTimer(h, TIMER); // switched off: nothing runs until update() is called again
            } else {
                SetTimer(h, TIMER, ms, None);
            }
            0
        }
        WM_MOUSEMOVE => {
            SetTimer(h, TIMER, FRAME_MS, None); // react at once
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32);
            let (w, hh) = ST.with_borrow(|s| (sc(s.w as i32), sc(s.h as i32)));
            let button = (hh > sc(60) && media().is_some()).then(|| media_buttons(w, hh).iter().position(|r| hit(r, x, y))).flatten();
            match button {
                Some(i) => crate::quick::media(i as u8),
                None => ST.with_borrow_mut(|s| {
                    s.pinned = !s.pinned;
                    s.folded = false;
                }),
            }
            SetTimer(h, TIMER, FRAME_MS, None);
            0
        }
        WM_RBUTTONUP => {
            ST.with_borrow_mut(|s| {
                s.folded = true;
                s.pinned = false;
                s.peek_until = 0;
                s.hover = false;
            });
            SetTimer(h, TIMER, FRAME_MS, None);
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

/// Wakes the island for a change it should show at once (fullscreen came or went); does nothing while it is off.
pub(crate) unsafe fn wake() {
    let h = ST.with_borrow(|s| s.hwnd);
    if !h.is_null() {
        SetTimer(h, TIMER, FRAME_MS, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_pin_and_peek_open_it() {
        for (hover, pinned, peek) in [(true, false, false), (false, true, false), (false, false, true)] {
            assert_eq!(target(hover, pinned, false, peek, true, false), Size::Expanded);
        }
        // a hover wins over a fold (the proc clears the fold on hover anyway)
        assert_eq!(target(true, false, true, false, false, true), Size::Expanded);
    }

    #[test]
    fn folds_when_asked_or_idle_with_slim_on() {
        assert_eq!(target(false, false, true, false, false, true), Size::Slim);
        assert_eq!(target(false, false, false, false, true, false), Size::Slim);
        // music keeps it compact even with slim on
        assert_eq!(target(false, false, false, false, true, true), Size::Compact);
        assert_eq!(target(false, false, false, false, false, false), Size::Compact);
    }

    #[test]
    fn spring_settles_on_the_target() {
        let (mut x, mut v) = (0.0f32, 0.0f32);
        let mut peak = 0.0f32;
        for _ in 0..120 {
            (x, v) = spring(x, v, 100.0, 1.0 / 60.0);
            peak = peak.max(x);
        }
        assert!((x - 100.0).abs() < 0.5, "x = {x}");
        assert!(peak < 110.0, "overshoots too much: {peak}");
    }

    #[test]
    fn media_buttons_sit_inside_the_expanded_island() {
        let (w, h) = (400, 96);
        let b = media_buttons(w, h);
        assert!(b[0].right <= b[1].left && b[1].right <= b[2].left);
        assert!(b.iter().all(|r| r.left >= 0 && r.right <= w && r.top >= 0 && r.bottom <= h));
    }
}
