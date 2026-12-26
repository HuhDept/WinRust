#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::nav_pins::NAV;
use windows_sys::Win32::UI::Shell::SIID_DESKTOPPC;
use super::WM_MOUSELEAVE;
use std::path::Path;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{TRACKMOUSEEVENT, TME_LEAVE, TrackMouseEvent}};
use winrust_common::backbuf::BackBuffer;
use crate::wm::WM_UI;

pub(crate) unsafe fn paint_nav(hwnd: HWND) {
    nav_scroll(hwnd, 0); // the window grew or a drive left: back inside the list
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
    if dc.is_null() { EndPaint(hwnd, &ps); return; }
    BUSY.set(false);
    let panel=if dark11() {0x262220} else {pal().bg};
    let bg = CreateSolidBrush(panel);
    FillRect(dc, &cr, bg);
    DeleteObject(bg);
    winrust_common::style::backdrop(dc, cr, sc(100) as f32 / 100.0);
    SetBkMode(dc, TRANSPARENT as i32);
    let (f_txt, f_head, f_glyph, f_small) = (kept_font(13, 400, ui_face()) as HFONT, kept_font(12, 600, ui_face()) as HFONT, kept_font(16, 400, winrust_common::style::icon_face()) as HFONT, kept_font(11, 400, ui_face()) as HFONT);
    let f_pin = kept_font(11, 400, winrust_common::style::icon_face()) as HFONT;
    let of = SelectObject(dc, f_txt);
    // where we are = the deepest item that contains the current folder
    let cur = if recent() { RECENT.into() } else { ST.with(|c| c.try_borrow().ok().map(|s| s.dir.to_string_lossy().to_lowercase())).unwrap_or_default() };
    let dragged = NAVDRAG.get().filter(|d| d.2).map(|d| d.0);
    let hot = dragged.map_or(NAVHOT.get(), |d| d as i32); // the dragged pin stays lit
    let pin_hot = NAVPINHOT.get();
    // where a dragged pin would land: a line in that gap
    let gap = NAVGAP.get().filter(|_| dragged.is_some());
    let gap_line = |dc: HDC, y: i32| fill(dc, rc(sc(24), y - sc(1), cr.right - sc(24), y + sc(1)), pal().accent, sc(1));
    let spacing = compact::cur();
    let narrow = cr.right < sc(116);
    let right = cr.right - sc(8) - nav_bar::room(&cr);
    NAV.with_borrow(|n| {
        let here = n.iter().enumerate().filter(|(_, it)| !it.path.as_os_str().is_empty() && is_inside(&cur, &it.path.to_string_lossy().to_lowercase())).max_by_key(|(_, it)| (it.path.as_os_str().len(), it.glyph != FAVORITE_GLYPH)).map(|(i, _)| i);
        let mut y = sc(8) - NAVSCROLL.get();
        for (i, it) in n.iter().enumerate() {
            if it.path.as_os_str().is_empty() {
                let drop = pin_hot && i == 0; // the Quick access heading is the drop target for pinning
                if drop { fill(dc, rc(sc(8), y, cr.right - sc(8), y + sc(spacing.nav_head)), pal().hover, sc(8)); }
                if !drop || i!=0 {
                    if i!=0 { fill(dc,rc(sc(16),y+sc(4),cr.right-sc(16),y+sc(4)+1),pal().line,0); }
                    y+=sc(spacing.nav_head);
                    continue;
                }
                SelectObject(dc, f_head);
                text(dc, &it.title, rc(sc(18), y + sc(6), cr.right - sc(8), y + sc(spacing.nav_head)), if drop { pal().accent } else { pal().dim }, DT_LEFT);
                y += sc(spacing.nav_head);
                continue;
            }
            let hgt = nav_h(it);
            let r = rc(sc(8), y, right, y + hgt);
            let (th, ta) = (hv(5000 + i as i32, hot == i as i32), hv(6000 + i as i32, here == Some(i)));
            let p = press_t(5000 + i as i32);
            if th.max(ta) > 0.01 || p > 0.0 { fill(dc, r, mix(mix(mix(panel, pal().hover, th), if dark11() {0x38312e} else {pal().active}, ta), pal().accent, 0.3 * p), sc(4)); }
            if ta > 0.01 { fill(dc, rc(r.left, y + sc(10), r.left + sc(3), y + hgt - sc(10)), mix(pal().active, pal().accent, ta), sc(3)); }
            if it.path == std::path::Path::new(crate::BIN) {
                fill(dc,rc(sc(16),y,cr.right-sc(16),y+1),pal().line,0);
            }
            let label = labels::color(&it.path);
            let inset = if !narrow && it.glyph == FAVORITE_GLYPH { sc(12) } else { 0 }; // below "Favorites"
            let line = rc(r.left + inset, y, r.right, y + sc(spacing.nav_row)); // the title line (a drive has its usage bar below it)
            // a drive shows its own coloured icon, as in Explorer; other rows keep their glyph
            let icon = if it.path == std::path::Path::new(crate::BIN) { crate::icon_of(&it.path,true) } else if this_pc(&it.path) { stock_icon(SIID_DESKTOPPC) } else { DRIVES.with_borrow(|d| d.iter().find(|d| Path::new(&d.root) == it.path).map_or(-1, drive_icon)) };
            let himl = if icon >= 0 { small_icons() } else { 0 };
            if i==1 {
                SelectObject(dc,f_glyph);
                text(dc,"\u{E80F}",rc(line.left+sc(10),line.top,line.left+sc(40),line.bottom),pal().accent,DT_CENTER);
            } else if icon<0 && it.path.is_absolute() && !command_row(&it.path) && sys_icon(dc,&it.path,line.left+sc(25),(line.top+line.bottom)/2) {
                // Known folders use their Windows shell icons.
            } else if himl != 0 {
                let (mut iw, mut ih) = (0, 0);
                ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
                ImageList_Draw(himl as _, icon, dc, line.left + sc(25) - iw / 2, (line.top + line.bottom - ih) / 2, ILD_TRANSPARENT);
            } else {
                SelectObject(dc, f_glyph);
                let ink = label.filter(|_| inset > 0).unwrap_or_else(|| if i == 1 {0x659cff} else {pal().accent});
                text(dc, it.glyph, rc(line.left + sc(10), line.top, line.left + sc(40), line.bottom), ink, DT_CENTER);
            }
            SelectObject(dc, f_txt);
            if !narrow {
            let dot = label.filter(|_| inset == 0);
            if let Some(c) = dot { spot(dc, r.right - sc(16), (line.top + line.bottom) / 2, c); }
            text(dc, &it.title, rc(line.left + sc(48), line.top, r.right - sc(if dot.is_some() || (is_pin(i) && cr.right>=sc(174)) { 22 } else { 8 }), line.bottom), pal().text, DT_LEFT);
            if is_pin(i) && dot.is_none() && cr.right>=sc(174) {
                SelectObject(dc,kept_font(11,400,winrust_common::style::icon_face()) as HFONT);
                text(dc,"\u{E718}",rc(r.right-sc(20),line.top,r.right,line.bottom),pal().dim,DT_CENTER);
            }
            }
            if let Some(drive) = it.cap {
                let bar = rc(r.left + sc(if narrow { 5 } else { 48 }), y + sc(spacing.nav_bar), r.right - sc(14), y + sc(spacing.nav_bar + 4));
                usage_bar(dc, bar, panel, drive);
                SelectObject(dc, f_small);
                if !narrow { text(dc, &free_text(drive), rc(bar.left, bar.bottom + sc(1), r.right - sc(4), y + hgt - sc(2)), mix(pal().dim,pal().text,0.40), DT_LEFT); }
            }
            if is_pin(i) && gap == Some(i - FIRST_PIN) { gap_line(dc, y); }
            if is_pin(i) && gap == Some(i + 1 - FIRST_PIN) && !is_pin(i + 1) { gap_line(dc, y + hgt); } // below the last pin
            y += hgt;
        }
    });
    let content = NAV.with_borrow(|n| n.iter().map(nav_h).sum::<i32>()) + sc(16);
    if content>cr.bottom && cr.bottom>sc(40) {
        let track=cr.bottom-sc(12);
        let len=((track as i64 * cr.bottom as i64 / content as i64) as i32).max(sc(22));
        let start=sc(6)+((track-len) as i64*NAVSCROLL.get() as i64/(content-cr.bottom) as i64) as i32;
        fill(dc,rc(cr.right-sc(6),start,cr.right-sc(4),start+len),pal().dim,sc(2));
    }
    let grip = hv(4999, NAV_DRAG.get().is_some() || NAV_GRIP_HOT.get());
    let gw = if grip > 0.05 { sc(3).max(2) } else { 1 };
    fill(dc, rc(cr.right - gw, 0, cr.right, cr.bottom), mix(pal().line, pal().accent, grip), 0); // hairline/splitter between the pane and the list
    FRAME.with(|f| f.show(wdc, &cr));
    SelectObject(dc, of);
    if BUSY.get() { winrust_common::frames::next(hwnd, 4); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}

thread_local! {
    static NAV_GUIDE: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
}

unsafe fn release_nav_guide() {
    let guide = NAV_GUIDE.replace(ptr::null_mut());
    if !guide.is_null() { DestroyWindow(guide); }
}

fn drag_width(start_x: i32, start_w: i32, x: i32, parent_w: i32) -> i32 {
    let scale = SCALE.get().max(0.01);
    let width = ((start_w + x - start_x) as f32 / scale).round() as i32;
    clamp_nav_w(width, parent_w, scale)
}

pub unsafe extern "system" fn nav_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    match m {
        WM_PAINT => paint_nav(h),
        WM_ERASEBKGND => return 1,
        WM_DESTROY => { NAV_DRAG.take(); release_nav_guide(); }
        WM_TIMER if wp == 4 => { InvalidateRect(h, ptr::null(), 0); }
        WM_SETCURSOR => {
            if (lp & 0xFFFF) as u32 == HTCLIENT {
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                ScreenToClient(h, &mut pt);
                if NAV_DRAG.get().is_some() || nav_on_grip(h, pt.x) {
                    SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
                    return 1;
                }
            }
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_MOUSEMOVE => {
            if let Some((start_x, start_w)) = NAV_DRAG.get() {
                let parent = GetParent(h);
                let mut bounds: RECT = std::mem::zeroed();
                GetClientRect(parent, &mut bounds);
                let width = drag_width(start_x, start_w, x, bounds.right);
                let guide = NAV_GUIDE.get();
                if !guide.is_null() {
                    let top = chrome_height(bounds.right);
                    SetWindowPos(guide, HWND_TOP, sc(width) - sc(2), top, sc(2).max(1),
                        (bounds.bottom - top - sc(STATUS_H)).max(0), SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                return 0;
            }
            if nav_bar::drag(h, y) { return 0; }
            let grip = NAVDRAG.get().is_none() && nav_on_grip(h, x);
            let bar = nav_bar::point(h, NAVDRAG.get().is_none() && nav_bar::hit(h, x));
            let k = if grip || bar { -1 } else { nav_row_at(y).map_or(-1, |i| i as i32) };
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            if NAVHOT.replace(k) != k || NAV_GRIP_HOT.replace(grip) != grip { InvalidateRect(h, ptr::null(), 0); }
            // a pressed pin that moves past the drag distance is being dragged to another place in the list
            if let Some((i, y0, moving)) = NAVDRAG.get() {
                if moving || (y - y0).abs() >= GetSystemMetrics(SM_CYDRAG) {
                    NAVDRAG.set(Some((i, y0, true)));
                    let gap = in_pane(h, x).then(|| pin_gap(y)); // off the pane: no gap, a release there cancels
                    if NAVGAP.replace(gap) != gap || !moving { InvalidateRect(h, ptr::null(), 0); }
                }
            }
        }
        WM_MOUSELEAVE => {
            NAVHOT.set(-1);
            NAV_GRIP_HOT.set(false);
            nav_bar::point(h, false);
            InvalidateRect(h, ptr::null(), 0);
        }
        // one wheel notch (120) = two rows
        WM_MOUSEWHEEL => {
            nav_scroll(h, -i32::from((wp >> 16) as u16 as i16) * sc(compact::cur().nav_row * 2) / 120);
            if NAVDRAG.get().is_some_and(|d| d.2) {
                // the rows moved under a dragged pin: its gap follows (the wheel gives screen coordinates)
                let mut pt = POINT { x, y };
                ScreenToClient(h, &mut pt);
                NAVGAP.set(in_pane(h, pt.x).then(|| pin_gap(pt.y)));
                InvalidateRect(h, ptr::null(), 0);
            }
        }
        winrust_common::touch::WM_GESTURENOTIFY => {
            winrust_common::touch::allow_vertical_pan(h);
            return DefWindowProcW(h, m, wp, lp);
        }
        winrust_common::touch::WM_GESTURE => {
            if let Some(dy) = winrust_common::touch::vertical_pan(h, lp) {
                if dy != 0 { nav_scroll(h, dy); }
                return 0;
            }
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_RBUTTONUP => {
            if NAV_DRAG.get().is_none() && !nav_on_grip(h, x) && !nav_bar::hit(h, x) {
                if let Some((i, path)) = nav_at(y).filter(|(_, p)| !command_row(p)) {
                    let mut at = POINT { x, y };
                    ClientToScreen(h, &mut at);
                    crate::nav_menu(GetParent(h), path, (FIRST_PIN..FIRST_PIN + PIN_COUNT.get()).contains(&i), i, at);
                }
            }
        }
        WM_MBUTTONDOWN => {
            if NAV_DRAG.get().is_none() && NAVDRAG.get().is_none() && !nav_on_grip(h, x) && !nav_bar::hit(h, x) {
                if let Some((i, _)) = nav_at(y).filter(|(_, p)| can_open_nav_in_tab(p)) {
                    PRESS.set((5000 + i as i32, now()));
                    InvalidateRect(h, ptr::null(), 0);
                    PostMessageW(GetParent(h), WM_UI, 30, i as isize);
                }
            }
        }
        WM_LBUTTONDOWN => {
            if nav_on_grip(h, x) {
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(h, &mut cr);
                NAV_DRAG.set(Some((x, cr.right)));
                SetCapture(h);
                // SS_GRAYRECT paints a narrow guide without moving the pane or list.
                let guide = CreateWindowExW(WS_EX_NOPARENTNOTIFY, w("STATIC").as_ptr(), ptr::null(),
                    WS_CHILD | WS_DISABLED | 5, 0, 0, 0, 0, GetParent(h), ptr::null_mut(),
                    windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null()), ptr::null());
                NAV_GUIDE.set(guide);
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
                InvalidateRect(h, ptr::null(), 0);
            } else if nav_bar::hit(h, x) {
                nav_bar::press(h, y);
            } else if let Some(i) = nav_row_at(y) {
                if let Some(sec) = NAV.with_borrow(|n| n.get(i).and_then(|it| it.sec)) {
                    set_section_folded(sec, !section_folded(sec));
                    NAVHOT.set(-1);
                    nav_refresh();
                } else {
                    PRESS.set((5000 + i as i32, now()));
                    InvalidateRect(h, ptr::null(), 0);
                    if is_pin(i) && PIN_COUNT.get() > 1 {
                        // a pin can be dragged to another place: it opens on the release unless it moved
                        NAVDRAG.set(Some((i, y, false)));
                        SetCapture(h);
                    } else {
                        PostMessageW(GetParent(h), WM_UI, 20, i as isize);
                    }
                }
            }
        }
        WM_LBUTTONUP => {
            if nav_bar::release(h) { return 0; }
            if let Some((start_x, start_w)) = NAV_DRAG.take() {
                release_nav_guide();
                ReleaseCapture();
                let mut bounds: RECT = std::mem::zeroed();
                GetClientRect(GetParent(h), &mut bounds);
                let width = drag_width(start_x, start_w, x, bounds.right);
                NAV_W_CUR.set(width);
                NAV_W_VIS.set(width as f32);
                layout_nav_and_list(bounds.right, bounds.bottom);
                places::save_nav_w(width);
                InvalidateRect(h, ptr::null(), 0);
            } else if let Some((i, _, moving)) = NAVDRAG.take() {
                let gap = NAVGAP.take().filter(|_| in_pane(h, x));
                ReleaseCapture();
                InvalidateRect(h, ptr::null(), 0);
                if !moving {
                    // a click: the pin opens, as other rows do on the press
                    if nav_hit(y) == Some(i) { PostMessageW(GetParent(h), WM_UI, 20, i as isize); }
                } else if let (Some(gap), Some(path)) = (gap, nav_path(i)) {
                    let (from, to) = (i - FIRST_PIN, pins::drop_place(i - FIRST_PIN, gap));
                    if to != from { crate::move_pin(GetParent(h), &path, to); }
                }
            }
        }
        // the capture went elsewhere (Alt+Tab, a popup): the drag is called off
        WM_CAPTURECHANGED => {
            nav_bar::forget();
            if NAV_DRAG.take().is_some() {
                release_nav_guide();
                InvalidateRect(h, ptr::null(), 0);
            }
            if NAVDRAG.take().is_some() {
                NAVGAP.set(None);
                InvalidateRect(h, ptr::null(), 0);
            }
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

/// `dir` is `root` or a folder below it (both in lower case): `c:\work2` is not inside `c:\work`.
pub(crate) fn is_inside(dir: &str, root: &str) -> bool {
    dir.strip_prefix(root).is_some_and(|rest| rest.is_empty() || root.ends_with('\\') || rest.starts_with('\\'))
}
