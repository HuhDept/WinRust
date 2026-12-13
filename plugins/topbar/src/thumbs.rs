//! topbar: window cards with live DWM previews: the Alt+Tab grid and the previews above an app button (#92).
//! (split out of main.rs; shares its items through `super::*`)
use super::*;
use windows_sys::Win32::{
    Foundation::SIZE,
    Graphics::Dwm::{DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties},
};

/// Card size and spacing before scaling (sc()).
pub(crate) const CARD_W: i32 = 220;
pub(crate) const CARD_H: i32 = 160;
pub(crate) const GAP: i32 = 10;
const TITLE: i32 = 28;

/// `n` cards of `cw` x `ch` in rows that fit `aw` x `ah`: the rows are balanced, a short last row is centered, and the
/// cards shrink (down to a third) when there are too many. Returns the card rects from (0,0) and the total width / height.
pub(crate) fn grid(n: usize, aw: i32, ah: i32, cw: i32, ch: i32, gap: i32) -> (Vec<RECT>, i32, i32) {
    if n == 0 {
        return (vec![], 0, 0);
    }
    let mut s = 1.0f32;
    let (w, h, rows, cols) = loop {
        let (w, h) = ((cw as f32 * s) as i32, (ch as f32 * s) as i32);
        let fit = ((aw + gap) / (w + gap)).max(1) as usize;
        let rows = n.div_ceil(fit);
        if rows as i32 * (h + gap) - gap <= ah || s < 0.35 {
            break (w, h, rows, n.div_ceil(rows));
        }
        s *= 0.9;
    };
    let (tw, th) = (cols as i32 * (w + gap) - gap, rows as i32 * (h + gap) - gap);
    let mut out = Vec::with_capacity(n);
    for r in 0..rows {
        let count = cols.min(n - r * cols);
        let x0 = (tw - (count as i32 * (w + gap) - gap)) / 2;
        for c in 0..count {
            let (x, y) = (x0 + c as i32 * (w + gap), r as i32 * (h + gap));
            out.push(RECT { left: x, top: y, right: x + w, bottom: y + h });
        }
    }
    (out, tw, th)
}

/// The little × in a card's top right corner.
pub(crate) fn close_rect(r: &RECT) -> RECT {
    let s = sc(TITLE) - sc(8);
    RECT { left: r.right - s - sc(4), top: r.top + sc(4), right: r.right - sc(4), bottom: r.top + sc(4) + s }
}

/// Where the preview goes inside a card: under the title row.
fn preview_area(r: &RECT) -> RECT {
    RECT { left: r.left + sc(8), top: r.top + sc(TITLE), right: r.right - sc(8), bottom: r.bottom - sc(8) }
}

pub(crate) fn card_at(rects: &[RECT], x: i32, y: i32) -> Option<usize> {
    rects.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

thread_local! {
    // Each popup owns copies of its icons until it is relaid out or closed.
    static CARD_ICONS: RefCell<HashMap<usize, Vec<HICON>>> = RefCell::new(HashMap::new());
    static THUMB_FONT: Cell<(HFONT, u64)> = const { Cell::new((null_mut(), 0)) }; // card title font, cached like the bar/flyout fonts (was CreateFontW+DeleteObject every frame)
}

unsafe fn load_card_icon(w: HWND) -> HICON {
    let exe = exe_of(w);
    // Generic hosts represent many unrelated applications; preserve the window's icon.
    let shell_icon = if exe.is_empty() || is_host(&exe) { null_mut() } else { item_icon(&exe, sc(48)) };
    if !shell_icon.is_null() { return shell_icon; }
    let window_icon = icon_of(w);
    if window_icon.is_null() { null_mut() } else { CopyIcon(window_icon) }
}

/// Live previews of `wins` drawn by DWM into `host` over the cards. 0 where there is none (minimized windows show
/// nothing in DWM: their card keeps the big icon painted underneath).
pub(crate) unsafe fn register(host: HWND, wins: &[HWND], rects: &[RECT]) -> Vec<isize> {
    let icons = wins.iter().map(|&w| load_card_icon(w)).collect();
    CARD_ICONS.with_borrow_mut(|all| { all.insert(host as usize, icons); });
    wins.iter().zip(rects).map(|(&w, r)| {
        let mut id = 0isize;
        if IsIconic(w) != 0 || DwmRegisterThumbnail(host, w, &mut id) != 0 {
            return 0;
        }
        let mut src = SIZE { cx: 0, cy: 0 };
        DwmQueryThumbnailSourceSize(id, &mut src);
        let a = preview_area(r);
        let (aw, ah) = ((a.right - a.left) as f32, (a.bottom - a.top) as f32);
        let k = if src.cx > 0 && src.cy > 0 { (aw / src.cx as f32).min(ah / src.cy as f32).min(1.0) } else { 1.0 };
        let (dw, dh) = ((src.cx as f32 * k) as i32, (src.cy as f32 * k) as i32);
        let (dx, dy) = (a.left + (aw as i32 - dw) / 2, a.top + (ah as i32 - dh) / 2);
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT { left: dx, top: dy, right: dx + dw, bottom: dy + dh },
            rcSource: zeroed(),
            opacity: 255,
            fVisible: 1,
            fSourceClientAreaOnly: 0,
        };
        DwmUpdateThumbnailProperties(id, &p);
        id
    }).collect()
}

pub(crate) unsafe fn unregister(host: HWND, ids: &mut Vec<isize>) {
    if let Some(icons) = CARD_ICONS.with_borrow_mut(|all| all.remove(&(host as usize))) {
        for icon in icons { if !icon.is_null() { DestroyIcon(icon); } }
    }
    ids.drain(..).filter(|&id| id != 0).for_each(|id| {
        DwmUnregisterThumbnail(id);
    });
}

fn lerp_rect(a: RECT, b: RECT, t: f32) -> RECT {
    let m = |x: i32, y: i32| x + ((y - x) as f32 * t).round() as i32;
    RECT { left: m(a.left, b.left), top: m(a.top, b.top), right: m(a.right, b.right), bottom: m(a.bottom, b.bottom) }
}

pub(crate) unsafe fn sel_anim_active(host: HWND) -> bool {
    let dur = if host == PVWND.get() { 83.0 } else { 167.0 };
    SEL_ANIM.with_borrow(|m| m.get(&(host as isize)).is_some_and(|e| e.2 != 0 && (now_ms().saturating_sub(e.2) as f32) < dur))
}

/// Paints the cards (background, title row with icon and close box, big icon where DWM shows no preview) of `host`.
/// `sel` gets the accent ring.
pub(crate) unsafe fn paint(host: HWND, wins: &[HWND], rects: &[RECT], ids: &[isize], sel: Option<usize>) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(host, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(host, &mut r);
    let (mem, bmp) = (CreateCompatibleDC(dc), CreateCompatibleBitmap(dc, r.right, r.bottom));
    let ob = SelectObject(mem, bmp);
    fill(mem, r, pal().line, sc(18));
    fill(mem, RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 }, pal().bg, sc(18));
    let fkey = key_of((SCALE.get().to_bits(), ui_face()));
    let tcached = THUMB_FONT.get();
    let f = if tcached.1 == fkey && !tcached.0.is_null() {
        tcached.0
    } else {
        if !tcached.0.is_null() { DeleteObject(tcached.0); }
        let nf = CreateFontW(-sc(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
        THUMB_FONT.set((nf, fkey));
        nf
    };
    let of = SelectObject(mem, f);
    SetBkMode(mem, TRANSPARENT as i32);
    let ring: Option<RECT> = sel.and_then(|k| rects.get(k)).map(|cur| {
        let now = now_ms();
        SEL_ANIM.with_borrow_mut(|m| {
            let e = m.entry(host as isize).or_insert((None, *cur, 0, *cur));
            if e.0 != sel {
                if e.0.is_some() { e.2 = now; e.3 = e.1; }
                e.0 = sel;
                e.1 = *cur;
            }
            let dur = if host == PVWND.get() { 83.0 } else { 167.0 };
            if e.2 != 0 {
                let age = now.saturating_sub(e.2) as f32;
                if age < dur {
                    SetTimer(host, if host == PVWND.get() { 2 } else { 10 }, 16, None); // previews animate on timer 2, the switcher on 10
                    return lerp_rect(e.3, *cur, point_to_point(age / dur));
                }
                e.2 = 0;
            }
            *cur
        })
    });
    for (k, (&w, c)) in wins.iter().zip(rects).enumerate() {
        let on = sel == Some(k);
        if on {
            fill(mem, ring.unwrap_or(*c), pal().accent, sc(12));
        }
        fill(mem, RECT { left: c.left + sc(2), top: c.top + sc(2), right: c.right - sc(2), bottom: c.bottom - sc(2) }, if on { pal().active } else { pal().hover }, sc(10));
        let ic = CARD_ICONS.with_borrow(|all| all.get(&(host as usize)).and_then(|icons| icons.get(k)).copied().unwrap_or(null_mut()));
        let ic = if ic.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { ic };
        let t = sc(TITLE);
        DrawIconEx(mem, c.left + sc(8), c.top + (t - sc(16)) / 2, ic, sc(16), sc(16), 0, null_mut(), DI_NORMAL);
        let mut b = [0u16; 256];
        let n = GetWindowTextW(w, b.as_mut_ptr(), 256).max(0) as usize;
        let x = close_rect(c);
        text(mem, &String::from_utf16_lossy(&b[..n]), RECT { left: c.left + sc(30), top: c.top, right: x.left - sc(4), bottom: c.top + t }, pal().text, 0);
        if on {
            text(mem, "\u{2715}", x, pal().text, DT_CENTER);
        }
        if ids.get(k).is_none_or(|&id| id == 0) {
            let a = preview_area(c);
            let s = sc(48).min(a.right - a.left).min(a.bottom - a.top).max(sc(16));
            DrawIconEx(mem, (a.left + a.right - s) / 2, (a.top + a.bottom - s) / 2, ic, s, s, 0, null_mut(), DI_NORMAL);
        }
    }
    SelectObject(mem, of); // the font stays cached in THUMB_FONT until scale/face change
    BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
    SelectObject(mem, ob);
    DeleteObject(bmp);
    DeleteDC(mem);
    if !sel_anim_active(host) && PV_OPEN.get() == 0 && PV_CLOSE.get() == 0 { KillTimer(host, if host == PVWND.get() { 2 } else { 10 }); }
    EndPaint(host, &ps);
}

// ---------- previews above an app button ----------

thread_local! {
    pub(crate) static PVWND: Cell<HWND> = const { Cell::new(null_mut()) };
    static PV: RefCell<(Vec<HWND>, Vec<RECT>, Vec<isize>, Option<usize>)> = const { RefCell::new((Vec::new(), Vec::new(), Vec::new(), None)) };
    static PV_BTN: Cell<i32> = const { Cell::new(NONE) };
    static PV_AWAY: Cell<u64> = const { Cell::new(0) };
    static PV_OPEN: Cell<u64> = const { Cell::new(0) }; // entrance fade started at (0 = done)
    static PV_CLOSE: Cell<u64> = const { Cell::new(0) }; // fade-out started at (0 = not closing)
    static PV_FIN: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) }; // final preview window rect (screen)
    static SEL_ANIM: RefCell<HashMap<isize, (Option<usize>, RECT, u64, RECT)>> = RefCell::new(HashMap::new()); // per host: (last sel, last rect, anim start, anim from rect)
}

/// Shows the windows of app button `btn` as live previews above it. False when it has no windows (the caller shows the tip).
pub(crate) unsafe fn show_preview(btn: i32, cx: i32) -> bool {
    let wins: Vec<HWND> = BTNS.with_borrow(|b| b.get(btn as usize).map(|b| b.wins.clone()).unwrap_or_default()).into_iter().filter(|&w| IsWindow(w) != 0).collect();
    let pv = PVWND.get();
    if wins.is_empty() || pv.is_null() || btn <= 0 {
        return false;
    }
    PV_BTN.set(btn);
    PV_AWAY.set(0);
    layout(pv, wins, cx);
    let mut fin: RECT = zeroed();
    GetWindowRect(pv, &mut fin);
    PV_FIN.set(fin);
    PV_CLOSE.set(0);
    if animations_on() {
        PV_OPEN.set(now_ms());
        SetLayeredWindowAttributes(pv, 0, 0, LWA_ALPHA);
        let (dx, dy) = bar_dir();
        SetWindowPos(pv, HWND_TOPMOST, fin.left + dx * sc(6), fin.top + dy * sc(6), 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
        SetTimer(pv, 2, 15, None);
    } else {
        PV_OPEN.set(0);
        SetLayeredWindowAttributes(pv, 0, 255, LWA_ALPHA);
    }
    SetTimer(pv, 1, 150, None); // hides it once the pointer has left both the button and the previews
    true
}

unsafe fn layout(pv: HWND, wins: Vec<HWND>, cx: i32) {
    let pad = sc(GAP);
    let (scw, sch) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let (mut rects, tw, th) = grid(wins.len(), scw - sc(16) - 2 * pad, sch / 2, sc(CARD_W), sc(CARD_H), sc(GAP));
    rects.iter_mut().for_each(|r| *r = RECT { left: r.left + pad, top: r.top + pad, right: r.right + pad, bottom: r.bottom + pad });
    let (w, h) = (tw + 2 * pad, th + 2 * pad);
    let old = PV.take();
    let mut ids = old.2;
    unregister(pv, &mut ids);
    SetWindowRgn(pv, CreateRoundRectRgn(0, 0, w + 1, h + 1, rr(18), rr(18)), 1);
    if vert() {
        let y = (cx - h / 2).min(sch - h - sc(4)).max(sc(4));
        SetWindowPos(pv, HWND_TOPMOST, side_x(w), y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    } else {
        let x = (cx - w / 2).min(scw - w - sc(4)).max(sc(4));
        SetWindowPos(pv, HWND_TOPMOST, x, if at_top() { bar_h() - bar_off() + sc(6) } else { bar_top() + bar_off() - h - sc(6) }, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    let ids = register(pv, &wins, &rects);
    let mut wr: RECT = zeroed();
    GetWindowRect(pv, &mut wr);
    PV_FIN.set(wr);
    PV.set((wins, rects, ids, None));
    InvalidateRect(pv, null(), 0);
}

pub(crate) unsafe fn hide_preview() {
    let pv = PVWND.get();
    if pv.is_null() || IsWindowVisible(pv) == 0 {
        return;
    }
    if animations_on() && PV_CLOSE.get() == 0 {
        PV_CLOSE.set(now_ms());
        SetTimer(pv, 2, 15, None);
        return;
    }
    hide_preview_now();
}

unsafe fn hide_preview_now() {
    let pv = PVWND.get();
    if pv.is_null() {
        return;
    }
    PV_OPEN.set(0);
    PV_CLOSE.set(0);
    KillTimer(pv, 1);
    KillTimer(pv, 2);
    SetLayeredWindowAttributes(pv, 0, 255, LWA_ALPHA);
    ShowWindow(pv, SW_HIDE);
    let (_, _, mut ids, _) = PV.take();
    unregister(pv, &mut ids);
    PV_BTN.set(NONE);
}

unsafe fn pv_anim_step(hwnd: HWND) {
    let fin = PV_FIN.get();
    let (dx, dy) = bar_dir();
    if PV_CLOSE.get() != 0 {
        let q = fast_in(((now_ms().saturating_sub(PV_CLOSE.get())) as f32 / 167.0).clamp(0.0, 1.0));
        SetLayeredWindowAttributes(hwnd, 0, (((1.0 - q) * 255.0) as u8), LWA_ALPHA);
        SetWindowPos(hwnd, null_mut(), fin.left + (dx as f32 * q * sc(6) as f32) as i32, fin.top + (dy as f32 * q * sc(6) as f32) as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        if q >= 1.0 { hide_preview_now(); }
        return;
    }
    if PV_OPEN.get() != 0 {
        let p = fast_in(((now_ms().saturating_sub(PV_OPEN.get())) as f32 / 167.0).clamp(0.0, 1.0));
        SetLayeredWindowAttributes(hwnd, 0, (p * 255.0) as u8, LWA_ALPHA);
        let k = 1.0 - p;
        SetWindowPos(hwnd, null_mut(), fin.left + (dx as f32 * k * sc(6) as f32) as i32, fin.top + (dy as f32 * k * sc(6) as f32) as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        if p >= 1.0 {
            PV_OPEN.set(0);
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            SetWindowPos(hwnd, null_mut(), fin.left, fin.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            if !sel_anim_active(hwnd) { KillTimer(hwnd, 2); }
        }
        InvalidateRect(hwnd, null(), 0); // the selection ring may be travelling too
        return;
    }
    InvalidateRect(hwnd, null(), 0); // only the selection ring is travelling
    if !sel_anim_active(hwnd) { KillTimer(hwnd, 2); }
}

pub(crate) unsafe extern "system" fn pv_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
    match msg {
        WM_PAINT => PV.with_borrow(|(w, r, ids, sel)| paint(hwnd, w, r, ids, *sel)),
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_MOUSEMOVE => {
            let k = PV.with_borrow(|p| card_at(&p.1, x, y));
            if PV.with_borrow_mut(|p| std::mem::replace(&mut p.3, k)) != k {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            let Some((k, w, r)) = PV.with_borrow(|p| card_at(&p.1, x, y).map(|k| (k, p.0[k], p.1[k]))) else { return 0 };
            let c = close_rect(&r);
            if msg == WM_MBUTTONUP || (x >= c.left && x < c.right && y >= c.top && y < c.bottom) {
                PostMessageW(w, WM_CLOSE, 0, 0);
                let mut rest = PV.with_borrow(|p| p.0.clone());
                rest.remove(k);
                if rest.is_empty() {
                    hide_preview_now();
                } else {
                    let mut wr: RECT = zeroed();
                    GetWindowRect(hwnd, &mut wr);
                    layout(hwnd, rest, if vert() { (wr.top + wr.bottom) / 2 } else { (wr.left + wr.right) / 2 });
                }
            } else {
                hide_preview_now();
                bring(w);
            }
        }
        WM_TIMER if wp == 2 => {
            pv_anim_step(hwnd);
        }
        WM_TIMER if wp == 1 => {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let mut wr: RECT = zeroed();
            GetWindowRect(hwnd, &mut wr);
            let inside = pt.x >= wr.left && pt.x < wr.right && pt.y >= wr.top && pt.y < wr.bottom;
            if inside || HOT.get() == PV_BTN.get() {
                if PV_CLOSE.get() != 0 {
                    // the pointer came back mid-fade: reopen from the current alpha
                    let q = fast_in(((now_ms().saturating_sub(PV_CLOSE.get())) as f32 / 167.0).clamp(0.0, 1.0));
                    PV_CLOSE.set(0);
                    PV_OPEN.set(now_ms().saturating_sub((fast_in_inv(1.0 - q) * 167.0) as u64));
                    SetTimer(hwnd, 2, 15, None);
                }
                PV_AWAY.set(0);
            } else if PV_AWAY.get() == 0 {
                PV_AWAY.set(now_ms());
            } else if now_ms().saturating_sub(PV_AWAY.get()) > 300 {
                hide_preview(); // a short grace period: the pointer crosses the gap between the button and the previews
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::grid;

    #[test]
    fn lerp_rect_moves_each_edge() {
        let a = windows_sys::Win32::Foundation::RECT { left: 0, top: 10, right: 100, bottom: 110 };
        let b = windows_sys::Win32::Foundation::RECT { left: 50, top: 30, right: 150, bottom: 130 };
        let e0 = super::lerp_rect(a, b, 0.0);
        assert_eq!((e0.left, e0.top, e0.right, e0.bottom), (0, 10, 100, 110));
        let e1 = super::lerp_rect(a, b, 1.0);
        assert_eq!((e1.left, e1.top, e1.right, e1.bottom), (50, 30, 150, 130));
        let m = super::lerp_rect(a, b, 0.5);
        assert_eq!((m.left, m.top, m.right, m.bottom), (25, 20, 125, 120));
    }

    #[test]
    fn closing_a_popup_releases_its_icon_copies() {
        unsafe {
            use super::*;
            let host = 1usize as HWND;
            let icon = CopyIcon(LoadIconW(null_mut(), IDI_APPLICATION));
            assert!(!icon.is_null());
            CARD_ICONS.with_borrow_mut(|all| { all.insert(host as usize, vec![icon]); });
            unregister(host, &mut Vec::new());
            assert!(CARD_ICONS.with_borrow(|all| !all.contains_key(&(host as usize))));
            let mut info: ICONINFO = zeroed();
            assert_eq!(GetIconInfo(icon, &mut info), 0);
        }
    }

    #[test]
    fn grid_balances_rows_and_centers_the_last_one() {
        // 5 cards of 100 in 350 px: at most 3 fit per row -> 2 rows of 3 + 2, the 2 centered under the 3
        let (r, tw, th) = grid(5, 350, 1000, 100, 50, 10);
        assert_eq!((tw, th), (320, 110));
        assert_eq!(r[0].left, 0);
        assert_eq!(r[3].left, 55);
        assert_eq!(r[4].top, 60);
    }

    #[test]
    fn grid_shrinks_cards_when_they_do_not_fit() {
        let (r, _, th) = grid(40, 500, 200, 100, 50, 10);
        assert_eq!(r.len(), 40);
        assert!(th <= 200, "{th}");
        assert!(r[0].right < 100);
    }

    #[test]
    fn grid_of_nothing_is_empty() {
        assert_eq!(grid(0, 100, 100, 10, 10, 1).0.len(), 0);
    }
}
