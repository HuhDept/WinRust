//! Full-filename and metadata hover tooltip for file-list items (mirrors Windows Explorer InfoTips).
//! Always shows the untruncated name even when thumbnail or column labels are ellipsized, and never
//! obscures the hovered label with an image popup. PE version info for `.exe`/`.dll` files is read on
//! a single latest-wins background worker and cached per `(lowercase path, size, mtime)`.
#![allow(unsafe_op_in_unsafe_fn)]
mod format;
mod pe_info;
mod worker;

use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, ptr};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
use crate::{
    SIZE_UNKNOWN, ST, date_text, display_label, is_home, size_text, this_pc, type_text,
    ui::{self, fill, font, pal, rc, sc},
    w,
    wm::{ITEM_TIP, WM_ITEM_TIP},
};
use format::{BaseTip, format_base, size_label, type_label};
pub(crate) use format::{TipContent, place_tip};
use pe_info::PeVersionInfo;
pub(crate) use worker::PeDone;
use worker::TipKey;
use winrust_common::style::ui_face;

const MAX_W_DIP: i32 = 380;
const PAD_X: i32 = 10;
const PAD_Y: i32 = 6;
const LINE_GAP: i32 = 3;

struct PendingTip {
    seq: usize,
    anchor: (i32, i32),
    base: BaseTip,
}

enum RowTip {
    Ready(TipContent),
    File { base: BaseTip, pending_pe: Option<(PathBuf, TipKey)>, cached_pe: Option<PeVersionInfo> },
}

thread_local! {
    static WND: Cell<isize> = const { Cell::new(0) };
    static CONTENT: RefCell<TipContent> = const { RefCell::new(TipContent { title: String::new(), details: String::new() }) };
    static PENDING: RefCell<Option<PendingTip>> = const { RefCell::new(None) };
}

fn row_tip(row: usize) -> Option<RowTip> {
    enum RawRow {
        Ready(TipContent),
        File {
            title: String,
            name: String,
            dir: bool,
            size: Option<String>,
            modified: String,
            location: Option<String>,
            pending_pe: Option<(PathBuf, TipKey)>,
            cached_pe: Option<PeVersionInfo>,
        },
    }
    let raw = ST.with(|c| {
        let st = c.try_borrow().ok()?;
        let r = st.rows.get(row)?;
        if r.hdr { return None; }
        let drives = this_pc(&st.dir) && !ui::searching();
        if drives {
            let (title, kind, cap) = ui::drive_info(&r.name)?;
            let mut lines = Vec::new();
            if !kind.is_empty() { lines.push(format!("{}: {kind}", type_label())); }
            if let Some((free, total)) = cap {
                lines.push(format!("{}: {}", ui::free_label(), size_text(free)));
                lines.push(format!("{}: {}", size_label(), size_text(total)));
            }
            return Some(RawRow::Ready(TipContent { title, details: lines.join("\n") }));
        }
        let full_paths = ui::searching() || is_home(&st.dir);
        let title = display_label(&r.name, false, full_paths, r.dir);
        let size = (r.size != SIZE_UNKNOWN).then(|| size_text(r.size));
        let modified = date_text(r.shown_time());
        let location = full_paths
            .then(|| Path::new(&r.name).parent().map(|p| p.to_string_lossy().into_owned()))
            .flatten();
        let path = crate::exact::row_path(&st.dir, &r.name);
        let virtual_view = crate::is_bin(&st.dir) || (this_pc(&st.dir) && !ui::searching());
        // Key uses `r.time` (disk mtime), never `shown_time()` (folder display override).
        let pe_req = pe_info::is_pe_candidate(&path, r.dir, r.avail, crate::in_zip(), crate::sh::is_portable(&st.dir), virtual_view)
            .then(|| {
                let key = worker::make_key(&path, r.size, r.time);
                (path, key)
            });
        let (pending_pe, cached_pe) = match pe_req.as_ref().and_then(|(_, k)| worker::cached(k)) {
            Some(info) => (None, info),
            None => (pe_req, None),
        };
        Some(RawRow::File { title, name: r.name.clone(), dir: r.dir, size, modified, location, pending_pe, cached_pe })
    })?;
    match raw {
        RawRow::Ready(c) => Some(RowTip::Ready(c)),
        // Resolve type_text outside ST borrow so a cache miss cannot re-enter ST through SHGetFileInfoW.
        RawRow::File { title, name, dir, size, modified, location, pending_pe, cached_pe } => {
            let kind = type_text(&name, dir);
            Some(RowTip::File {
                base: BaseTip { title, kind, size, modified, location },
                pending_pe,
                cached_pe,
            })
        }
    }
}

unsafe fn ensure_window(list: HWND) -> HWND {
    let cur = WND.get() as HWND;
    if !cur.is_null() { return cur; }
    let inst = GetModuleHandleW(ptr::null());
    let class = w("RxItemTip");
    let wc = WNDCLASSW { lpfnWndProc: Some(tip_proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
    RegisterClassW(&wc);
    let tw = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        class.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 1, 1,
        GetAncestor(list, GA_ROOT), ptr::null_mut(), inst, ptr::null(),
    );
    WND.set(tw as isize);
    tw
}

unsafe fn measure_box(dc: HDC, text: &str, f: HFONT, max_w: i32) -> (i32, i32) {
    let of = SelectObject(dc, f);
    let mut r = rc(0, 0, max_w, 0);
    let u = w(text);
    DrawTextW(dc, u.as_ptr(), -1, &mut r, DT_CALCRECT | DT_LEFT | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL);
    SelectObject(dc, of);
    (r.right.min(max_w), r.bottom)
}

unsafe fn render_tip(tw: HWND, content: TipContent, anchor: (i32, i32)) {
    let dc = GetDC(tw);
    let max_w = sc(MAX_W_DIP);
    let f_title = font(12, 600, ui_face()) as HFONT;
    let f_body = font(12, 400, ui_face()) as HFONT;
    let (tw1, th1) = measure_box(dc, &content.title, f_title, max_w);
    let (tw2, th2) = if content.details.is_empty() { (0, 0) } else { measure_box(dc, &content.details, f_body, max_w) };
    DeleteObject(f_title);
    DeleteObject(f_body);
    ReleaseDC(tw, dc);
    let bw = tw1.max(tw2) + sc(PAD_X * 2) + 2;
    let bh = th1 + (if th2 > 0 { sc(LINE_GAP) + th2 } else { 0 }) + sc(PAD_Y * 2) + 2;
    let pt = POINT { x: anchor.0, y: anchor.1 };
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let area = if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
        mi.rcWork
    } else {
        rc(0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    let (x, y) = place_tip(anchor, (bw, bh), area, (sc(14), sc(22)));
    CONTENT.replace(content);
    SetWindowRgn(tw, CreateRoundRectRgn(0, 0, bw + 1, bh + 1, sc(8), sc(8)), 1);
    SetWindowPos(tw, HWND_TOPMOST, x, y, bw, bh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(tw, ptr::null(), 1);
}

pub(crate) unsafe fn hide() {
    worker::next_seq();
    PENDING.set(None);
    let tw = WND.get() as HWND;
    if !tw.is_null() && IsWindowVisible(tw) != 0 { ShowWindow(tw, SW_HIDE); }
}

pub(crate) unsafe fn show_for_row(list: HWND, row: usize) {
    let Some(tip) = row_tip(row) else { hide(); return; };
    let (content, pending_req) = match tip {
        RowTip::Ready(c) => (c, None),
        RowTip::File { base, pending_pe, cached_pe } => {
            let Some(c) = format_base(&base, cached_pe.as_ref()) else { hide(); return; };
            (c, pending_pe.map(|(path, key)| (base, path, key)))
        }
    };
    let tw = ensure_window(list);
    if tw.is_null() { return; }
    let seq = worker::next_seq();
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    let anchor = (pt.x, pt.y);
    PENDING.set(pending_req.as_ref().map(|(base, _, _)| PendingTip { seq, anchor, base: base.clone() }));
    render_tip(tw, content, anchor);
    if let Some((_, path, key)) = pending_req {
        worker::request(seq, tw as isize, path, key);
    }
}

unsafe extern "system" fn tip_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ITEM_TIP => {
            let done = ITEM_TIP.take(wp);
            let pe = done.info.clone();
            worker::store_cached(done.key, done.info);
            let pending_seq = PENDING.with_borrow(|p| p.as_ref().map(|p| p.seq));
            if worker::should_apply_done(done.seq, worker::current_seq(), IsWindowVisible(h) != 0, pending_seq)
                && let Some(p) = PENDING.take()
                && let Some(ref info) = pe
                && let Some(content) = format_base(&p.base, Some(info))
            {
                render_tip(h, content, p.anchor);
            }
            return 0;
        }
        WM_DESTROY => {
            if WND.get() == h as isize {
                worker::next_seq();
                WND.set(0);
                PENDING.set(None);
            }
            return 0;
        }
        WM_PAINT => {}
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    fill(dc, r, pal().line, sc(8));
    fill(dc, rc(1, 1, r.right - 1, r.bottom - 1), pal().bg, sc(7));
    let f_title = font(12, 600, ui_face()) as HFONT;
    let f_body = font(12, 400, ui_face()) as HFONT;
    SetBkMode(dc, TRANSPARENT as i32);
    let left = sc(PAD_X) + 1;
    let right = (r.right - sc(PAD_X) - 1).max(left);
    let top = sc(PAD_Y) + 1;
    CONTENT.with_borrow(|c| {
        let of = SelectObject(dc, f_title);
        SetTextColor(dc, pal().text);
        let mut tr = rc(left, top, right, r.bottom);
        let title_w = w(&c.title);
        let th = DrawTextW(dc, title_w.as_ptr(), -1, &mut tr, DT_LEFT | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL);
        if !c.details.is_empty() {
            SelectObject(dc, f_body);
            SetTextColor(dc, pal().dim);
            let mut br = rc(left, top + th + sc(LINE_GAP), right, r.bottom);
            let body_w = w(&c.details);
            DrawTextW(dc, body_w.as_ptr(), -1, &mut br, DT_LEFT | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL);
        }
        SelectObject(dc, of);
    });
    DeleteObject(f_title);
    DeleteObject(f_body);
    EndPaint(h, &ps);
    0
}
