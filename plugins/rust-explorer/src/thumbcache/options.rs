//! View > Thumbnail caches. One number and unit per cache, with usage measured off the UI thread.
#![allow(unsafe_op_in_unsafe_fn)]
use super::Cache;
use super::budget::{self, Limit, Limits, MIB, UNITS};
use super::labels::*;
use crate::{menu, ui, w, warn, wm::WM_CACHE_USAGE};
use std::{cell::Cell, mem, ptr};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::{EnableWindow, SetFocus}, WindowsAndMessaging::*},
};

pub(crate) const COMMAND: usize = crate::models::LAST + 1;
const _: () = assert!(COMMAND < crate::viewmode::CHECKS);
const AMOUNT: i32 = 101;
const UNIT: i32 = 102;
const SPIN: i32 = 103;
const USAGE: i32 = 104;
const BAR: i32 = 105;
const LABEL: i32 = 106;
fn id(cache: Cache, control: i32) -> i32 { control + 10 * cache as i32 }
thread_local! { static ORIGINAL: Cell<Limits> = Cell::new([Limit::default(); Cache::ALL.len()]); }

fn size_label(bytes: u64) -> String {
    for (unit, suffix) in [(1024 * MIB, "GiB"), (MIB, "MiB"), (1024, "KiB")] {
        if bytes < unit { continue; }
        let amount = format!("{:.1}", bytes as f64 / unit as f64);
        return format!("{} {suffix}", amount.trim_end_matches(".0"));
    }
    format!("{bytes} B")
}

pub(crate) unsafe fn append(parent: HMENU) {
    menu::item(parent, COMMAND, "\u{EDA2}", &format!("{}…", title()), false);
}

pub(crate) fn command(h: HWND, id: usize) -> bool {
    if id != COMMAND { return false; }
    // Empty, DWORD-aligned standard dialog template. The controls use the owner's DPI and theme.
    #[repr(C, align(4))]
    struct Template { header: DLGTEMPLATE, menu: u16, class: u16, title: u16 }
    unsafe {
        let mut dlg: Template = mem::zeroed();
        dlg.header.style = WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_MODALFRAME | DS_CENTER) as u32;
        dlg.header.cx = 200;
        dlg.header.cy = 120;
        let font = ui::font(15, 400, ui::ui_face());
        let result = DialogBoxIndirectParamW(GetModuleHandleW(ptr::null()), &dlg.header, h, Some(proc), font);
        DeleteObject(font as _);
        if result == -1 { warn(h, &std::io::Error::last_os_error().to_string()); }
    }
    true
}

unsafe fn init(h: HWND, font: isize) {
    use ui::sc;
    InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_UPDOWN_CLASS });
    SetWindowTextW(h, w(title()).as_ptr());
    ui::dark_title(h);
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    GetWindowRect(h, &mut outer);
    GetClientRect(h, &mut inner);
    let row_y = |row: i32| 49 + 61 * row;
    let buttons_y = row_y(Cache::ALL.len() as i32);
    let (dx, dy) = (sc(608) - inner.right, sc(buttons_y + 54) - inner.bottom);
    SetWindowPos(h, ptr::null_mut(), outer.left - dx / 2, outer.top - dy / 2, outer.right - outer.left + dx, outer.bottom - outer.top + dy, SWP_NOZORDER);
    let child = |class: &str, label: &str, id: i32, style: u32, x, y, width, height| {
        let hwnd = CreateWindowExW(0, w(class).as_ptr(), w(label).as_ptr(), WS_CHILD | WS_VISIBLE | style,
            sc(x), sc(y), sc(width), sc(height), h, id as _, GetModuleHandleW(ptr::null()), ptr::null());
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
        hwnd
    };
    let limits = budget::limits();
    ORIGINAL.set(limits);
    child("STATIC", file_type(), -1, 0, 20, 17, 178, 22);
    child("STATIC", used(), -1, 2, 205, 17, 133, 22); // SS_RIGHT
    child("STATIC", size_title(), -1, 0, 362, 17, 122, 22);
    child("STATIC", unit_title(), -1, 0, 496, 17, 92, 22);
    for cache in Cache::ALL {
        let limit = limits[cache as usize];
        let y = row_y(cache as i32);
        let row = |control| id(cache, control);
        child("STATIC", category(cache), row(LABEL), 0, 20, y, 183, 22);
        child("STATIC", loading(), row(USAGE), 2, 205, y, 133, 22);
        child("STATIC", "", row(BAR), 13, 20, y + 26, 318, 5); // SS_OWNERDRAW
        let edit = child("EDIT", "", row(AMOUNT), WS_TABSTOP | WS_BORDER | (ES_NUMBER | ES_AUTOHSCROLL) as u32, 362, y, 122, 30);
        SendMessageW(edit, EM_SETLIMITTEXT, 10, 0);
        let spin = child("msctls_updown32", "", row(SPIN), UDS_SETBUDDYINT | UDS_ARROWKEYS | UDS_ALIGNRIGHT | UDS_NOTHOUSANDS | UDS_HOTTRACK, 0, 0, 24, 30);
        SendMessageW(spin, UDM_SETRANGE32, 1, i32::MAX as isize);
        SendMessageW(spin, UDM_SETBUDDY, edit as usize, 0);
        SendMessageW(spin, UDM_SETPOS32, 0, limit.amount as isize);
        SendMessageW(edit, EM_SETMARGINS, EC_LEFTMARGIN as usize, sc(8) as isize);
        let units = child("COMBOBOX", "", row(UNIT), WS_TABSTOP | CBS_DROPDOWNLIST as u32, 496, y, 92, 165);
        for (label, _) in UNITS { SendMessageW(units, CB_ADDSTRING, 0, w(label).as_ptr() as isize); }
        SendMessageW(units, CB_SETCURSEL, limit.unit, 0);
        SendMessageW(units, CB_SETITEMHEIGHT, usize::MAX, sc(24) as isize);
        if !winrust_common::style::style().light() {
            SetWindowTheme(units, w("DarkMode_CFD").as_ptr(), ptr::null());
            SetWindowTheme(spin, w("DarkMode_Explorer").as_ptr(), ptr::null());
        }
    }
    child("BUTTON", cancel(), IDCANCEL, WS_TABSTOP | BS_OWNERDRAW as u32, 356, buttons_y, 111, 34);
    child("BUTTON", save(), IDOK, WS_TABSTOP | BS_OWNERDRAW as u32, 477, buttons_y, 111, 34);
    SendMessageW(h, DM_SETDEFID, IDOK as usize, 0);
    let edit = GetDlgItem(h, AMOUNT);
    SetFocus(edit);
    SendMessageW(edit, EM_SETSEL, 0, -1);
    if !budget::usage(h) {
        for cache in Cache::ALL { SetDlgItemTextW(h, id(cache, USAGE), w("—").as_ptr()); }
    }
}

unsafe fn value(h: HWND, cache: Cache) -> Option<Limit> {
    let mut buf = [0u16; 12];
    let len = GetDlgItemTextW(h, id(cache, AMOUNT), buf.as_mut_ptr(), buf.len() as i32);
    let amount = String::from_utf16_lossy(&buf[..len as usize]).parse().ok()?;
    let unit = SendDlgItemMessageW(h, id(cache, UNIT), CB_GETCURSEL, 0, 0) as usize;
    Limit::new(amount, unit)
}

unsafe fn values(h: HWND) -> Option<Limits> {
    let [media, models] = Cache::ALL.map(|c| value(h, c));
    Some([media?, models?])
}

/// A typed intermediate value remains valid. Only arrow actions snap to a strict neighbour.
fn step(amount: i32, up: bool) -> i32 {
    if amount <= 0 { return 1; }
    if up {
        let next = (amount as u32 + 1).next_power_of_two();
        i32::try_from(next).unwrap_or(amount)
    } else {
        1 << (amount - 1).max(1).ilog2()
    }
}

unsafe fn usage(h: HWND, cache: Cache) {
    let bytes = budget::used(cache);
    let label = if bytes == u64::MAX { "—".to_string() } else { size_label(bytes) };
    SetDlgItemTextW(h, id(cache, USAGE), w(&label).as_ptr());
    update_bar(h, cache);
}

unsafe fn update_bar(h: HWND, cache: Cache) {
    let bar = GetDlgItem(h, id(cache, BAR));
    if bar.is_null() { return; }
    let bytes = budget::used(cache);
    let fraction = match value(h, cache) {
        Some(limit) if bytes != u64::MAX => (bytes as f64 / limit.bytes() as f64).min(1.0),
        _ => 0.0,
    };
    SetWindowLongPtrW(bar, GWLP_USERDATA, (fraction * 10000.0).round() as isize);
    InvalidateRect(bar, ptr::null(), 0);
}

unsafe fn paint(di: &DRAWITEMSTRUCT) {
    let (dc, mut r, p) = (di.hDC, di.rcItem, ui::pal());
    // Owner-drawn buttons can start with a system-coloured surface behind their rounded corners.
    ui::fill(dc, r, p.bg, 0);
    if Cache::ALL.iter().any(|&c| di.CtlID == id(c, BAR) as u32) {
        ui::fill(dc, r, p.line, ui::sc(5));
        let part = GetWindowLongPtrW(di.hwndItem, GWLP_USERDATA) as i32;
        r.right = r.left + (r.right - r.left) * part / 10000;
        if r.right > r.left { ui::fill(dc, r, p.accent, ui::sc(5)); }
        return;
    }
    let primary = di.CtlID == IDOK as u32;
    let disabled = di.itemState & ODS_DISABLED != 0;
    let mix = winrust_common::style::mix;
    let base = if primary && !disabled { p.accent } else { mix(p.bg, p.text, 0.10) };
    let bg = if di.itemState & ODS_SELECTED != 0 { mix(base, p.bg, 0.25) } else { base };
    let (r8, g8, b8) = (bg & 255, (bg >> 8) & 255, (bg >> 16) & 255);
    let ink = if disabled { p.dim } else if r8 * 299 + g8 * 587 + b8 * 114 > 134000 { 0 } else { 0xffffff };
    ui::fill(dc, r, bg, ui::sc(10));
    let old = SelectObject(dc, SendMessageW(di.hwndItem, WM_GETFONT, 0, 0) as _);
    SetBkMode(dc, TRANSPARENT as i32);
    ui::text(dc, if primary { save() } else { cancel() }, r, ink, DT_CENTER);
    SelectObject(dc, old);
    if di.itemState & ODS_FOCUS != 0 { InflateRect(&mut r, -4, -4); DrawFocusRect(dc, &r); }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => { init(h, lp); return 0; }
        WM_CACHE_USAGE => if let Some(&cache) = Cache::ALL.get(wp) { usage(h, cache); },
        WM_NOTIFY if lp != 0 && Cache::ALL.iter().any(|&c| wp == id(c, SPIN) as usize) => {
            if (*(lp as *const NMHDR)).code == UDN_DELTAPOS {
                // Keep native buddy updates and notifications for mouse clicks, holds and arrow keys.
                let change = &mut *(lp as *mut NMUPDOWN);
                change.iDelta = step(change.iPos, change.iDelta > 0) - change.iPos;
            }
            return 0;
        }
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = wp as HDC;
            let color = if matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) { ui::pill() } else { ui::pal().bg };
            let header = msg == WM_CTLCOLORSTATIC && GetDlgCtrlID(lp as HWND) == -1;
            SetTextColor(dc, if header { ui::pal().dim } else { ui::pal().text });
            SetBkColor(dc, color);
            SetDCBrushColor(dc, color);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_DRAWITEM => paint(&*(lp as *const DRAWITEMSTRUCT)),
        WM_COMMAND => match (wp & 0xffff) as i32 {
            IDOK => if let Some(limits) = values(h) {
                match budget::choose(ORIGINAL.get(), limits) {
                    Ok(()) => { EndDialog(h, 1); }
                    Err(e) => warn(h, &e.to_string()),
                }
            },
            IDCANCEL => { EndDialog(h, 0); }
            control if matches!((wp >> 16) as u32, EN_CHANGE | CBN_SELCHANGE) => {
                let button = GetDlgItem(h, IDOK);
                if !button.is_null() {
                    EnableWindow(button, values(h).is_some() as i32);
                    for cache in Cache::ALL {
                        if control == id(cache, AMOUNT) || control == id(cache, UNIT) { update_bar(h, cache); }
                    }
                }
            }
            _ => return 0,
        },
        _ => return 0,
    }
    1
}

#[cfg(test)]
#[test]
fn arrows_step_in_powers_of_two_without_wrapping() {
    let mut n = 1;
    assert_eq!(step(n, false), 1);
    for power in 1..=30 {
        let next = step(n, true);
        assert_eq!(next, 1 << power);
        assert_eq!(step(next, false), n);
        n = next;
    }
    assert_eq!(step(n, true), n);
    assert_eq!(step(i32::MAX, true), i32::MAX);
    assert_eq!(step(i32::MAX, false), 1 << 30);
    assert_eq!((step(100, false), step(100, true)), (64, 128));
    assert_eq!((step(3, false), step(3, true)), (2, 4));
}

#[cfg(test)]
#[test]
fn usage_shows_binary_sizes_including_counts_above_four_gib() {
    assert_eq!(size_label(128 * MIB), "128 MiB");
    assert_eq!(size_label(16 << 30), "16 GiB");
    assert_eq!(size_label(0), "0 B");
    assert_eq!(size_label(1024), "1 KiB");
    assert_eq!(size_label(9 * (1 << 29)), "4.5 GiB");
}
