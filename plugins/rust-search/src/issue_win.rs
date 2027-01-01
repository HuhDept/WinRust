//! Issue tool: a small dialog that collects a report type, title and description, then opens a pre-filled
//! GitHub issue (or the security advisory page) in the browser. Drawn in the WinRust style.
use super::*;
use winrust_common::{tr, trf};
use windows_sys::Win32::Graphics::Gdi::{DrawTextW, DT_LEFT, DT_SINGLELINE, DT_VCENTER};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, WS_BORDER, WS_CHILD, WS_VISIBLE, GetWindowTextW, GetWindowTextLengthW};

const IW: i32 = 520;
const IH: i32 = 460;
const TITLE_H: i32 = 44;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit { Type(u8), Submit }

#[derive(Default)]
struct St {
    hwnd: isize,
    _main: isize,
    scale: f32,
    fonts: Vec<isize>,
    typ: u8,
}
thread_local!(static S: RefCell<St> = RefCell::new(St::default()));
fn ss<R>(f: impl FnOnce(&mut St) -> R) -> R { S.with(|s| f(&mut s.borrow_mut())) }

static EDIT_TITLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static EDIT_DESC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub unsafe fn open(main: HWND) {
    let old = ss(|s| s.hwnd) as HWND;
    if !old.is_null() && IsWindow(old) != 0 {
        ShowWindow(old, SW_RESTORE); winrust_common::fg::force(old); return;
    }
    static CLASS: std::sync::Once = std::sync::Once::new();
    let cls = wide("rs_issue");
    CLASS.call_once(|| {
        RegisterClassW(&WNDCLASSW { style: 0, lpfnWndProc: Some(proc_), cbClsExtra: 0, cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()), hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW), hbrBackground: null_mut(),
            lpszMenuName: null(), lpszClassName: cls.as_ptr() });
    });
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
    let mut mi: MONITORINFO = zeroed(); mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let wa = mi.rcWork;
    let sc = store_scroll::fit(winrust_common::dpi::monitor_scale(mon), (IW, IH), &wa);
    let (w, h) = (((IW as f32 * sc) as i32).min(wa.right - wa.left), ((IH as f32 * sc) as i32).min(wa.bottom - wa.top));
    let title = wide(tr!("rust_search.report_an_issue_2"));
    let hw = CreateWindowExW(WS_EX_APPWINDOW, cls.as_ptr(), title.as_ptr(), WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
        wa.left + (wa.right - wa.left - w) / 2, wa.top + (wa.bottom - wa.top - h) / 2, w, h,
        null_mut(), null_mut(), GetModuleHandleW(null()), null());
    if hw.is_null() { return; }
    ss(|s| *s = St { hwnd: hw as isize, _main: main as isize, scale: sc, typ: 0, ..Default::default() });
    let et = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), (WS_CHILD | WS_VISIBLE | WS_BORDER) | ES_AUTOHSCROLL as u32,
        0, 0, 0, 0, hw, null_mut(), GetModuleHandleW(null()), null());
    EDIT_TITLE.store(et as isize, std::sync::atomic::Ordering::Relaxed);
    let ed = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), (WS_CHILD | WS_VISIBLE | WS_BORDER) | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
        0, 0, 0, 0, hw, null_mut(), GetModuleHandleW(null()), null());
    EDIT_DESC.store(ed as isize, std::sync::atomic::Ordering::Relaxed);
    layout_edits(sc);
    restyle(hw);
    ShowWindow(hw, SW_SHOW);
    winrust_common::fg::force(hw);
}

unsafe fn layout_edits(sc: f32) {
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let et = EDIT_TITLE.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    let ed = EDIT_DESC.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    if !et.is_null() { SetWindowPos(et, null_mut(), p(24), p(158), p(IW - 48), p(28), SWP_NOZORDER | SWP_NOACTIVATE); }
    if !ed.is_null() { SetWindowPos(ed, null_mut(), p(24), p(212), p(IW - 48), p(146), SWP_NOZORDER | SWP_NOACTIVATE); }
}

unsafe fn set_edit_fonts(font: isize) {
    for slot in [&EDIT_TITLE, &EDIT_DESC] {
        let ed = slot.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        if !ed.is_null() { SendMessageW(ed, WM_SETFONT, font as WPARAM, 1); }
    }
}

unsafe fn restyle(h: HWND) {
    let scale = ss(|s| s.scale);
    apply_popup_frame(h, scale);
    winrust_common::icons::apply(h, 1);
    let f = |px: i32, w: i32, face: &str| CreateFontW(-((px as f32 * scale).round() as i32), 0,0,0, w,0,0,0, DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0, wide(face).as_ptr()) as isize;
    let (face, _) = (ui_face(), winrust_common::style::icon_face());
    let fonts = vec![f(14, 700, face), f(12, 400, face)];
    let edit_font = fonts[1];
    let old = ss(|s| std::mem::replace(&mut s.fonts, fonts));
    set_edit_fonts(edit_font);
    for font in old { DeleteObject(font as _); }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == winrust_common::style::msg() { winrust_common::style::reload(); restyle(h); InvalidateRect(h, null(), 0); return 0; }
    let pos = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match m {
        WM_NCHITTEST => {
            let mut p = POINT { x: pos().0, y: pos().1 }; ScreenToClient(h, &mut p);
            let top = (p.y as f32) < TITLE_H as f32 * ss(|s| s.scale);
            if top { HTCAPTION as isize } else { HTCLIENT as isize }
        }
        WM_ENTERSIZEMOVE => { popup_enter_size_move(h); 0 }
        WM_EXITSIZEMOVE => { popup_exit_size_move(h); 0 }
        WM_DPICHANGED => {
            let (sc, mv) = plan_dpi_change(h, wp, lp, (IW, IH));
            ss(|s| s.scale = sc);
            apply_dpi_move(h, mv);
            layout_edits(sc);
            restyle(h);
            InvalidateRect(h, null(), 0);
            0
        }
        WM_SIZE => {
            if popup_on_size(h, wp) { apply_popup_frame(h, ss(|s| s.scale)); }
            0
        }
        WM_LBUTTONUP => { click(h, hit_at(pos().0, pos().1)); 0 }
        WM_PAINT => { paint(h); 0 }
        WM_DESTROY => {
            popup_destroyed(h);
            set_edit_fonts(0);
            EDIT_TITLE.store(0, std::sync::atomic::Ordering::Relaxed);
            EDIT_DESC.store(0, std::sync::atomic::Ordering::Relaxed);
            for f in ss(|s| std::mem::take(&mut s.fonts)) { DeleteObject(f as _); }
            ss(|s| { s.hwnd = 0; s.scale = 0.0; });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

fn hit_at(x: i32, y: i32) -> Option<Hit> {
    let sc = ss(|s| s.scale);
    let (x, y) = ((x as f32 / sc) as i32, (y as f32 / sc) as i32);
    for i in 0..4u8 {
        let l = 24 + i as i32 * 120;
        if (l..l + 110).contains(&x) && (100..132).contains(&y) { return Some(Hit::Type(i)); }
    }
    if (24..160).contains(&x) && (370..402).contains(&y) { return Some(Hit::Submit); }
    None
}

unsafe fn click(h: HWND, hit: Option<Hit>) {
    match hit {
        Some(Hit::Type(i)) => { ss(|s| s.typ = i); InvalidateRect(h, null(), 0); }
        Some(Hit::Submit) => {
            let typ = ss(|s| s.typ);
            let kind = match typ { 1 => "Idea", 2 => "Question", 3 => "Security", _ => "Bug" };
            let title = get_edit(EDIT_TITLE.load(std::sync::atomic::Ordering::Relaxed) as HWND);
            let desc = get_edit(EDIT_DESC.load(std::sync::atomic::Ordering::Relaxed) as HWND);
            if typ == 3 {
                let _ = winrust_common::store::open_in_browser(&winrust_common::store::advisory_url("HuhDept/WinRust"));
                let _ = DestroyWindow(h); return;
            }
            let version = winrust_common::install::installed_version().unwrap_or_else(|| "unknown".to_string());
            let body = winrust_common::store::issue_tool_body(kind, &desc, &version, winrust_common::windows_build(), None);
            let t = if title.is_empty() { trf!("rust_search.from_winrust", kind = kind) } else { title };
            let url = winrust_common::store::issue_url("HuhDept/WinRust", &t, &body);
            let _ = winrust_common::store::open_in_browser(&url);
            let _ = DestroyWindow(h);
        }
        _ => {}
    }
}

fn get_edit(hw: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hw);
        if n <= 0 { return String::new(); }
        let mut buf = vec![0u16; (n + 1) as usize];
        GetWindowTextW(hw, buf.as_mut_ptr(), n + 1);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc0 = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = FRAME.with(|f| f.get(dc0, rc.right, rc.bottom));
    if dc.is_null() {
        EndPaint(h, &ps);
        return;
    }
    let sc = ss(|s| s.scale);
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let (bg, txt, dim, acc) = (c_bg(), c_text(), c_dim(), c_accent());
    fill(dc, 0, 0, rc.right, rc.bottom, bg);
    fill(dc, 0, 0, rc.right, p(TITLE_H), HEAD);
    draw_text(dc, tr!("rust_search.report_an_issue_2"), p(24), p(12), txt, 14, 700, sc);
    let types = [
        tr!("rust_search.bug"),
        tr!("rust_search.idea"),
        tr!("rust_search.question"),
        tr!("rust_search.security"),
    ];
    let typ = ss(|s| s.typ);
    for i in 0..4u8 {
        let l = p(24 + i as i32 * 120); let t_ = p(100); let r = l + p(110); let b = t_ + p(32);
        let fillc = if typ == i { acc } else { c_menu_bg() };
        let br = CreateSolidBrush(rgb(fillc)); let rr = RECT { left: l, top: t_, right: r, bottom: b }; FillRect(dc, &rr, br); DeleteObject(br);
        let fg = if typ == i { bg } else { txt };
        draw_text(dc, types[i as usize], l + p(8), t_ + p(6), fg, 12, 600, sc);
    }
    draw_text(dc, tr!("rust_search.title"), p(24), p(137), dim, 11, 400, sc);
    draw_text(dc, tr!("rust_search.description"), p(24), p(191), dim, 11, 400, sc);
    let sb = (p(24), p(370), p(160), p(402));
    let br = CreateSolidBrush(rgb(acc)); let rr = RECT { left: sb.0, top: sb.1, right: sb.2, bottom: sb.3 }; FillRect(dc, &rr, br); DeleteObject(br);
    draw_text(dc, tr!("rust_search.submit"), sb.0 + p(8), sb.1 + p(6), bg, 12, 700, sc);
    draw_text(dc, tr!("rust_search.opens_github_in_your_browser"), p(24), p(410), dim, 10, 400, sc);
    FRAME.with(|f| f.show(dc0, &rc));
    EndPaint(h, &ps);
}

thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });

unsafe fn draw_text(dc: HDC, s: &str, x: i32, y: i32, fg: Rgb, size: i32, weight: i32, sc: f32) {
    let f = CreateFontW(-((size as f32 * sc).round() as i32), 0,0,0, weight,0,0,0, DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0, wide(winrust_common::style::sans_face()).as_ptr());
    let of = SelectObject(dc, f);
    SetTextColor(dc, rgb(fg));
    SetBkMode(dc, 1); // TRANSPARENT
    let mut r = RECT { left: x, top: y, right: x + (400.0 * sc) as i32, bottom: y + (20.0 * sc) as i32 };
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
    SelectObject(dc, of);
    DeleteObject(f);
}

const HEAD: Rgb = (16, 16, 16);
