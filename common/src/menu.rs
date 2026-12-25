//! The WinRust right-click menu: native, keyboard-accessible popup menus drawn in the WinRust style (rounded, the
//! palette's colours, a glyph per row). rust-explorer's file and desktop menus and veloce's bar, dock and launcher menus
//! all use it. Shell context menus can be themed too, without replacing Shell command IDs or taking over
//! extension-owned items and submenus.
//!
//! Use: build with `item` / `item_off` / `item_icon` / `sep` / `submenu`, show with `track`, and send the owner
//! window's WM_MEASUREITEM and WM_DRAWITEM to `message` (true: handled, return 1).
//!
//! Safety, for every `unsafe fn` here: call it on the thread that owns the menu and its owner window, with a live
//! `HMENU` / `HWND`. The rows' data stays alive until `track` (or the `Popup` drop) destroys the menu.
#![allow(unsafe_op_in_unsafe_fn, clippy::missing_safety_doc)]
use crate::style::{icon_face, mix, pal, style, ui_face};
use std::{cell::{Cell, RefCell}, mem::size_of, ptr, sync::Once};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::*},
    UI::{Controls::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

#[repr(C)]
struct Entry {
    msaa_sig: u32, // MSAAMENUINFO: signature, length, text
    msaa_len: u32,
    msaa_text: *const u16,
    label: Vec<u16>,
    glyph: &'static str,
    checked: bool,
    shell: bool,
    default: bool,
    bitmap: HBITMAP,
    checkmarks: [HBITMAP; 2], // unchecked, checked: borrowed from the Shell menu
    sep: bool,
    sub: bool,
    off: bool, // greyed out: shown, but nothing to do now
}

thread_local! {
    static ITEMS: RefCell<Vec<Box<Entry>>> = const { RefCell::new(Vec::new()) }; // alive until the menu is destroyed
    static SHELL_ROOT: Cell<HMENU> = const { Cell::new(ptr::null_mut()) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) }; // the owner window's DPI / 96
}

/// Pixels at the owner window's DPI.
fn sc(v: i32) -> i32 { (v as f32 * SCALE.get()).round() as i32 }

/// Takes the scale from the window the menu belongs to.
unsafe fn scale_for(h: HWND) {
    let dpi = if h.is_null() { 0 } else { GetDpiForWindow(h) };
    SCALE.set(if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 });
}

fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn font(px: i32, weight: i32, face: &str) -> HFONT {
    unsafe { CreateFontW(-sc(px), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, w(face).as_ptr()) }
}

unsafe fn text(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    SetTextColor(dc, c);
    DrawTextW(dc, w(s).as_ptr(), -1, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}

/// GDI+ for the anti-aliased round highlight; started once per process (a program that already started it is fine).
fn gdiplus() {
    static START: Once = Once::new();
    START.call_once(|| unsafe {
        let mut tok = 0usize;
        let inp = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        GdiplusStartup(&mut tok, &inp, ptr::null_mut());
    });
}

/// Fills `r` (right / bottom exclusive) in `c`; `rad` > 0 rounds the corners (rad = corner diameter), anti-aliased.
unsafe fn fill(dc: HDC, r: RECT, c: u32, rad: i32) {
    let rad = if style().square() { 0 } else { rad };
    let (wd, ht) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if wd <= 0.0 || ht <= 0.0 { return; }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if rad > 0 { gdiplus(); }
    if rad <= 0 || GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let b = CreateSolidBrush(c);
        if rad <= 0 {
            FillRect(dc, &r, b);
        } else {
            let (ob, op) = (SelectObject(dc, b), SelectObject(dc, GetStockObject(NULL_PEN)));
            RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
            SelectObject(dc, ob);
            SelectObject(dc, op);
        }
        DeleteObject(b);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // pixel i spans [i, i+1): straight edges stay crisp
    let (x, y, d) = (r.left as f32, r.top as f32, (rad as f32).min(wd).min(ht));
    let mut path: *mut GpPath = ptr::null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y + ht - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + ht - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = ptr::null_mut();
    GdipCreateSolidFill(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255), &mut br); // COLORREF -> ARGB
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

unsafe fn insert(m: HMENU, id: usize, label: &str, glyph: &'static str, checked: bool, sep: bool, sub: HMENU) {
    insert_as(m, id, label, glyph, checked, sep, sub, false);
}

#[allow(clippy::too_many_arguments)]
unsafe fn insert_as(m: HMENU, id: usize, label: &str, glyph: &'static str, checked: bool, sep: bool, sub: HMENU, off: bool) {
    let label: Vec<u16> = label.encode_utf16().chain([0]).collect();
    let mut e = Box::new(Entry { msaa_sig: 0xAA0D_F00D, msaa_len: label.len() as u32 - 1, msaa_text: ptr::null(), label, glyph, checked, shell: false, default: false, bitmap: ptr::null_mut(), checkmarks: [ptr::null_mut(); 2], sep, sub: !sub.is_null(), off });
    e.msaa_text = e.label.as_ptr();
    let mut mi: MENUITEMINFOW = std::mem::zeroed();
    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
    mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_DATA | MIIM_STATE | if sub.is_null() { 0 } else { MIIM_SUBMENU };
    // Menu extensions such as Nilesoft Shell can redraw rows without calling our WM_DRAWITEM.
    // Expose the same label through the native menu API so those rows still have text.
    if !sep {
        mi.fMask |= MIIM_STRING;
        mi.dwTypeData = e.msaa_text.cast_mut();
        mi.cch = e.msaa_len;
    }
    mi.fType = MFT_OWNERDRAW | if sep { MFT_SEPARATOR } else { 0 };
    mi.fState = if checked { MFS_CHECKED } else { 0 } | if off { MFS_DISABLED } else { 0 };
    mi.wID = id as u32;
    mi.hSubMenu = sub;
    mi.dwItemData = &*e as *const Entry as usize;
    InsertMenuItemW(m, GetMenuItemCount(m) as u32, 1, &mi);
    ITEMS.with_borrow_mut(|v| v.push(e));
}

pub unsafe fn item(m: HMENU, id: usize, glyph: &'static str, label: &str, checked: bool) {
    insert(m, id, label, glyph, checked, false, std::ptr::null_mut());
}

/// An item with a picture of its own (a 32-bit bitmap, e.g. a program's icon) in the place of the glyph. The caller deletes the bitmap
/// after `track`.
pub unsafe fn item_icon(m: HMENU, id: usize, label: &str, bitmap: HBITMAP) {
    insert(m, id, label, "", false, false, std::ptr::null_mut());
    ITEMS.with_borrow_mut(|v| if let Some(e) = v.last_mut() { e.bitmap = bitmap; });
}

/// An item that is there but greyed out, as Windows shows Paste with nothing to paste (#438).
pub unsafe fn item_off(m: HMENU, id: usize, glyph: &'static str, label: &str) {
    insert_as(m, id, label, glyph, false, false, std::ptr::null_mut(), true);
}

pub unsafe fn sep(m: HMENU) {
    insert(m, 0, "", "", false, true, std::ptr::null_mut());
}

pub unsafe fn submenu(m: HMENU, glyph: &'static str, label: &str, sub: HMENU) {
    insert(m, 0, label, glyph, false, false, sub);
}

/// Shows the menu at the pointer and returns the picked id (0: none). Destroys the menu.
pub unsafe fn track(h: HWND, m: HMENU) -> i32 {
    track_at(h, m, None)
}

pub unsafe fn track_at(h: HWND, m: HMENU, at: Option<POINT>) -> i32 {
    scale_for(h);
    let bg = CreateSolidBrush(pal().bg);
    let mut info: MENUINFO = std::mem::zeroed();
    info.cbSize = size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND | MIM_APPLYTOSUBMENUS;
    info.hbrBack = bg;
    SetMenuInfo(m, &info);
    let pt = at.unwrap_or_else(|| {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        pt
    });
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, std::ptr::null());
    DestroyMenu(m);
    DeleteObject(bg as _);
    ITEMS.with_borrow_mut(|v| v.clear());
    id
}

/// The HMENU stays alive while the Shell invokes its verb. Keep every item payload and brush alive with it.
pub struct Popup {
    menu: HMENU,
    brush: Option<HBRUSH>,
}

impl Popup {
    pub fn new(menu: HMENU) -> Self { Self { menu, brush: None } }

    pub unsafe fn apply_shell_theme(&mut self) {
        let bg = CreateSolidBrush(pal().bg);
        if bg.is_null() { return; }
        let info = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            hbrBack: bg,
            ..Default::default()
        };
        if SetMenuInfo(self.menu, &info) != 0 {
            self.brush = Some(bg);
            SHELL_ROOT.set(self.menu);
        } else {
            DeleteObject(bg);
        }
    }
}

pub fn themed_shell_active() -> bool { !SHELL_ROOT.get().is_null() }

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.menu);
            if let Some(bg) = self.brush {
                DeleteObject(bg);
                ITEMS.with_borrow_mut(Vec::clear);
            }
        }
        if SHELL_ROOT.get() == self.menu { SHELL_ROOT.set(ptr::null_mut()); }
    }
}

/// Called after the Shell's WM_INITMENUPOPUP so it can finish the menu before we restyle its ordinary rows. `glyph`
/// gives the program's own commands (by id) their glyph; "" for none.
pub unsafe fn init_shell_popup(m: HMENU, glyph: fn(u32) -> &'static str) {
    if m.is_null() || m != SHELL_ROOT.get() { return; }
    for pos in 0..GetMenuItemCount(m).max(0) as u32 {
        let mut mi = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_ID | MIIM_DATA | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP | MIIM_CHECKMARKS,
            ..Default::default()
        };
        if GetMenuItemInfoW(m, pos, 1, &mut mi) == 0 { continue; }
        // Only restyle standard rows. Owner-draw, extension data, and callback bitmaps stay with their owner.
        if mi.fType & (MFT_OWNERDRAW | MFT_BITMAP) != 0 || mi.dwItemData != 0 { continue; }
        let bitmaps = [mi.hbmpItem, mi.hbmpChecked, mi.hbmpUnchecked];
        if bitmaps.into_iter().any(|b| !b.is_null() && bitmap_info(b).is_none()) { continue; }
        let sep = mi.fType & MFT_SEPARATOR != 0;
        if !sep && mi.cch == 0 { continue; }
        let mut label = vec![0; mi.cch as usize + 1];
        if !sep && GetMenuStringW(m, pos, label.as_mut_ptr(), label.len() as i32, MF_BYPOSITION) == 0 { continue; }
        let e = Box::new(Entry { off: false,
            msaa_sig: 0xAA0D_F00D, msaa_len: label.len() as u32 - 1, msaa_text: label.as_ptr(), label,
            glyph: glyph(mi.wID),
            checked: false, shell: true, default: mi.fState & MFS_DEFAULT != 0,
            bitmap: mi.hbmpItem,
            checkmarks: [mi.hbmpUnchecked, mi.hbmpChecked],
            sep, sub: !mi.hSubMenu.is_null(),
        });
        mi.fMask = MIIM_FTYPE | MIIM_DATA | MIIM_BITMAP;
        mi.fType |= MFT_OWNERDRAW;
        mi.dwItemData = &*e as *const Entry as usize;
        mi.hbmpItem = ptr::null_mut(); // our painter draws the original bitmap, not a second system copy
        if SetMenuItemInfoW(m, pos, 1, &mi) != 0 {
            ITEMS.with_borrow_mut(|v| v.push(e));
        }
    }
}

/// The entry behind a menu message's item data, if it is one of ours (the shell's context menu draws its own).
fn ours<'a>(ctl: u32, data: usize) -> Option<&'a Entry> {
    if ctl != ODT_MENU {
        return None;
    }
    let p = ITEMS.with_borrow(|v| v.iter().map(|e| &**e as *const Entry).find(|&p| p as usize == data))?;
    Some(unsafe { &*p }) // boxed: stays put until `track` clears the list, after the menu is gone
}

fn parts(e: &Entry) -> (&[u16], &[u16]) {
    let text = &e.label[..e.msaa_len as usize];
    if let Some(i) = text.iter().position(|&ch| e.shell && ch == b'\t' as u16) {
        (&text[..i], &text[i + 1..])
    } else {
        (text, &[])
    }
}

fn accelerator(label: &[u16]) -> Option<u16> {
    let mut chars = label.iter().copied();
    while let Some(c) = chars.next() {
        if c == b'&' as u16 {
            let key = chars.next()?;
            if key != b'&' as u16 { return Some(key); }
        }
    }
    None
}

/// Native menus otherwise leave WM_MENUCHAR to the owner for themed rows with an & accelerator.
pub unsafe fn menu_char(m: HMENU, pressed: u16) -> Option<LRESULT> {
    let key = char::from_u32(pressed as u32)?.to_lowercase().next()?;
    let mut hi = None;
    let mut hits = Vec::new();
    for pos in 0..GetMenuItemCount(m).max(0) as u32 {
        let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_DATA | MIIM_STATE, ..Default::default() };
        if GetMenuItemInfoW(m, pos, 1, &mut mi) == 0 { continue; }
        if mi.fState & MFS_HILITE != 0 { hi = Some(pos); }
        if mi.fState & MFS_DISABLED != 0 { continue; }
        let Some(e) = ours(ODT_MENU, mi.dwItemData) else { continue };
        if e.shell && accelerator(parts(e).0).and_then(|c| char::from_u32(c as u32)).and_then(|c| c.to_lowercase().next()) == Some(key) {
            hits.push(pos);
        }
    }
    match hits.as_slice() {
        [] => None,
        [pos] => Some((pos | MNC_EXECUTE << 16) as LRESULT),
        _ => { let p = hits.iter().find(|&&p| hi.is_none_or(|hi| p > hi)).unwrap_or(&hits[0]); Some((p | MNC_SELECT << 16) as LRESULT) }
    }
}

unsafe fn bitmap_info(bitmap: HBITMAP) -> Option<BITMAP> {
    let mut b = BITMAP::default();
    (GetObjectW(bitmap, size_of::<BITMAP>() as i32, (&mut b as *mut BITMAP).cast()) != 0).then_some(b)
}

unsafe fn bitmap_icon(dc: HDC, bitmap: HBITMAP, r: RECT) {
    let Some(b) = bitmap_info(bitmap) else { return };
    let src = CreateCompatibleDC(dc);
    let old = SelectObject(src, bitmap);
    let (w, h) = (b.bmWidth.min(sc(18)), b.bmHeight.min(sc(18)));
    let (x, y) = ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2);
    if b.bmBitsPixel == 32 {
        AlphaBlend(dc, x, y, w, h, src, 0, 0, b.bmWidth, b.bmHeight, BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8,
        });
    } else {
        StretchBlt(dc, x, y, w, h, src, 0, 0, b.bmWidth, b.bmHeight, SRCCOPY);
    }
    SelectObject(src, old);
    DeleteDC(src);
}

unsafe fn label_width(dc: HDC, chars: &[u16]) -> i32 {
    let mut bounds = RECT::default();
    DrawTextW(dc, chars.as_ptr(), chars.len() as i32, &mut bounds, DT_CALCRECT | DT_SINGLELINE);
    bounds.right
}

const MENU_CLASS: [u16; 6] = [0x23, 0x33, 0x32, 0x37, 0x36, 0x38]; // "#32768", the popup menu window class

#[derive(Clone, Copy)]
struct Shaped {
    hwnd: usize,
    w: i32,
    h: i32,
}

thread_local! {
    static SHAPED: Cell<[Shaped; 8]> = const { Cell::new([Shaped { hwnd: 0, w: 0, h: 0 }; 8]) };
}

struct Found {
    hwnds: [HWND; 8],
    n: usize,
}

unsafe extern "system" fn visit(hwnd: HWND, lp: LPARAM) -> i32 {
    let f = &mut *(lp as *mut Found);
    if f.n == f.hwnds.len() { return 1 }
    let mut class = [0u16; 8];
    let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
    if len == 6 && class[..6] == MENU_CLASS {
        f.hwnds[f.n] = hwnd;
        f.n += 1;
    }
    1
}

/// The dark theme frames a menu with a thin rectangle and square corners, and the theme paints it, so the only way to be
/// rid of it is to take those pixels off the window: a round rectangle two pixels in, which swallows the frame and
/// leaves the corners round. DWM also gets told the window has no border, in case the frame is its own.
/// `DRAWITEMSTRUCT::hwndItem` holds the menu's `HMENU`, not a window, which is why the popups are looked up by class:
/// every menu, submenus included, is a `#32768` window of this thread.
unsafe fn shape() {
    use windows_sys::Win32::{Graphics::Dwm::DwmSetWindowAttribute, System::Threading::GetCurrentThreadId};
    const BORDER_COLOR: u32 = 34; // DWMWA_BORDER_COLOR
    const COLOR_NONE: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
    let mut f = Found { hwnds: [ptr::null_mut(); 8], n: 0 };
    EnumThreadWindows(GetCurrentThreadId(), Some(visit), &mut f as *mut Found as LPARAM);
    for hwnd in f.hwnds[..f.n].iter().copied() {
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 8 || h < 8 { continue }
        if SHAPED.with(|c| c.get()).iter().any(|s| s.hwnd == hwnd as usize && s.w == w && s.h == h) { continue }
        DwmSetWindowAttribute(hwnd, BORDER_COLOR, &COLOR_NONE as *const _ as *const _, size_of::<u32>() as u32);
        let d = sc(16); // the corner diameter Windows 11 gives its own menus
        let rgn = CreateRoundRectRgn(2, 2, w - 1, h - 1, d, d);
        SetWindowRgn(hwnd, rgn, TRUE); // the window owns the region from then on, so it is not deleted
        SHAPED.with(|c| {
            let mut a = c.get();
            a.rotate_left(1);
            a[7] = Shaped { hwnd: hwnd as usize, w, h };
            c.set(a);
        });
    }
}

/// WM_MEASUREITEM / WM_DRAWITEM for our items; false: an extension or the default window proc owns it.
pub unsafe fn message(h: HWND, msg: u32, lp: LPARAM) -> bool {
    if msg != WM_MEASUREITEM && msg != WM_DRAWITEM { return false; }
    scale_for(h);
    if msg == WM_MEASUREITEM {
        let mi = &mut *(lp as *mut MEASUREITEMSTRUCT);
        let Some(e) = ours(mi.CtlType, mi.itemData) else { return false };
        if e.sep {
            (mi.itemWidth, mi.itemHeight) = (0, sc(9) as u32);
            return true;
        }
        let dc = GetDC(h);
        let f = font(14, if e.default { 600 } else { 400 }, ui_face());
        let old = SelectObject(dc, f);
        let (label, shortcut) = parts(e);
        let width = if e.shell {
            label_width(dc, label) + if shortcut.is_empty() { 0 } else { sc(24) + label_width(dc, shortcut) }
        } else {
            let mut extent = SIZE::default();
            GetTextExtentPoint32W(dc, label.as_ptr(), label.len() as i32, &mut extent);
            extent.cx
        };
        SelectObject(dc, old);
        DeleteObject(f);
        ReleaseDC(h, dc);
        (mi.itemWidth, mi.itemHeight) = ((width + sc(76)) as u32, sc(34) as u32);
        return true;
    }
    let di = &*(lp as *const DRAWITEMSTRUCT);
    shape(); // every popup loses its frame, extension items included
    let Some(e) = ours(di.CtlType, di.itemData) else { return false };
    let (dc, r) = (di.hDC, di.rcItem);
    fill(dc, r, pal().bg, 0);
    if e.sep {
        let y = (r.top + r.bottom) / 2;
        fill(dc, RECT { left: r.left + sc(12), top: y, right: r.right - sc(12), bottom: y + 1 }, pal().line, 0);
        return true;
    }
    if di.itemState & ODS_SELECTED != 0 && !e.off {
        fill(dc, RECT { left: r.left + sc(4), top: r.top + sc(1), right: r.right - sc(4), bottom: r.bottom - sc(1) }, pal().hover, sc(8));
    }
    let disabled = di.itemState & (ODS_GRAYED | ODS_DISABLED) != 0;
    let (label, shortcut) = parts(e);
    SetBkMode(dc, TRANSPARENT as i32);
    let (f_txt, f_glyph) = (font(14, if e.default { 600 } else { 400 }, ui_face()), font(15, 400, icon_face()));
    let old = SelectObject(dc, f_glyph);
    let ink = if e.off { mix(pal().bg, pal().dim, 0.55) } else { pal().text };
    let icon = RECT { left: r.left + sc(12), right: r.left + sc(36), ..r };
    if !e.bitmap.is_null() { bitmap_icon(dc, e.bitmap, icon); }
    else { text(dc, e.glyph, icon, if e.off { ink } else { pal().dim }, DT_CENTER); }
    let right = RECT { left: r.right - sc(32), right: r.right - sc(8), ..r };
    let checked = e.checked || di.itemState & ODS_CHECKED != 0;
    let checkmark = e.checkmarks[checked as usize];
    if !checkmark.is_null() {
        let r = if !e.bitmap.is_null() && !e.sub && shortcut.is_empty() { right } else { icon };
        bitmap_icon(dc, checkmark, r);
    } else if checked {
        text(dc, "\u{E73E}", if e.sub || !shortcut.is_empty() { icon } else { right }, pal().accent, DT_CENTER);
    }
    if e.sub { text(dc, "\u{E76C}", right, pal().dim, DT_CENTER); }

    SelectObject(dc, f_txt);
    let mut bounds = RECT { left: r.left + sc(44), right: r.right - sc(30), ..r };
    if !shortcut.is_empty() {
        let mut sr = bounds;
        SetTextColor(dc, pal().dim);
        DrawTextW(dc, shortcut.as_ptr(), shortcut.len() as i32, &mut sr, DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        bounds.right -= label_width(dc, shortcut) + sc(12);
    }
    SetTextColor(dc, if e.off { ink } else if disabled { pal().dim } else { pal().text });
    let prefix = if !e.shell { DT_NOPREFIX } else if di.itemState & ODS_NOACCEL != 0 { DT_HIDEPREFIX } else { 0 };
    DrawTextW(dc, label.as_ptr(), label.len() as i32, &mut bounds, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | prefix);
    SelectObject(dc, old);
    DeleteObject(f_txt);
    DeleteObject(f_glyph);
    if e.sub {
        ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom); // keeps the system from painting its own arrow over ours
    }
    true
}


#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn owner_drawn_rows_also_expose_native_menu_text() {
        unsafe {
            let m = CreatePopupMenu();
            let sub = CreatePopupMenu();
            item(sub, 1, "", "新しいフォルダー", true);
            submenu(m, "", "New", sub);
            sep(m);
            item_off(m, 3, "", "Вставить");

            for (menu, pos, label, state) in [
                (m, 0, "New", 0), (m, 2, "Вставить", MFS_DISABLED), (sub, 0, "新しいフォルダー", MFS_CHECKED),
            ] {
                let mut buf = [0u16; 64];
                let mut mi = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_FTYPE | MIIM_STATE | MIIM_DATA | MIIM_STRING,
                    dwTypeData: buf.as_mut_ptr(), cch: buf.len() as u32, ..Default::default()
                };
                assert_ne!(GetMenuItemInfoW(menu, pos, 1, &mut mi), 0);
                let text = &buf[..mi.cch as usize];
                assert_eq!(String::from_utf16_lossy(text), label);
                assert_eq!((mi.fType, mi.fState), (MFT_OWNERDRAW, state));
                assert_eq!(parts(ours(ODT_MENU, mi.dwItemData).unwrap()).0, text);
            }
            assert_eq!(GetSubMenu(m, 0), sub);
            assert_ne!(GetMenuState(m, 1, MF_BYPOSITION) & MF_SEPARATOR, 0);
            assert_eq!(GetMenuItemID(sub, 0), 1);
            DestroyMenu(m);
            ITEMS.with_borrow_mut(Vec::clear);
        }
    }

    #[test]
    fn themes_standard_rows_without_replacing_shell_data_or_submenus() {
        unsafe {
            let m = CreatePopupMenu();
            let sub = CreatePopupMenu();
            let mut popup = Popup::new(m);
            let mut label = w("打开(&O)\tCtrl+O");
            let mut flags = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_STRING,
                fState: MFS_DEFAULT | MFS_CHECKED,
                wID: 12, dwTypeData: label.as_mut_ptr(), ..Default::default()
            };
            assert_ne!(InsertMenuItemW(m, 0, 1, &flags), 0);

            flags.fMask |= MIIM_DATA | MIIM_SUBMENU;
            flags.fState = 0;
            flags.wID = 15;
            flags.dwItemData = 17;
            flags.hSubMenu = sub;
            assert_ne!(InsertMenuItemW(m, 1, 1, &flags), 0);
            let child = w("Dynamic extension item");
            assert_ne!(AppendMenuW(sub, MF_STRING, 21, child.as_ptr()), 0);
            let callback = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_ID | MIIM_BITMAP | MIIM_STRING,
                wID: 16, hbmpItem: HBMMENU_CALLBACK, dwTypeData: label.as_mut_ptr(),
                ..Default::default()
            };
            assert_ne!(InsertMenuItemW(m, 2, 1, &callback), 0);
            assert_ne!(AppendMenuW(m, MF_OWNERDRAW, 17, 42 as *const u16), 0);

            let mut item = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_DATA | MIIM_SUBMENU | MIIM_BITMAP,
                ..Default::default()
            };
            let none: fn(u32) -> &'static str = |_| "";
            init_shell_popup(m, none); // Unstyled by default
            assert_ne!(GetMenuItemInfoW(m, 0, 1, &mut item), 0);
            assert_eq!((item.fType, item.dwItemData), (MFT_STRING, 0));
            popup.apply_shell_theme();
            init_shell_popup(m, none);
            assert_ne!(GetMenuItemInfoW(m, 0, 1, &mut item), 0);
            assert_eq!(item.wID, 12);
            assert_eq!(item.fType, MFT_OWNERDRAW);
            assert_eq!(item.fState, MFS_DEFAULT | MFS_CHECKED);
            let owned = ours(ODT_MENU, item.dwItemData).unwrap();
            assert_eq!(String::from_utf16_lossy(parts(owned).1), "Ctrl+O");
            assert_eq!(menu_char(m, b'o' as u16), Some((MNC_EXECUTE << 16) as isize));

            assert_ne!(GetMenuItemInfoW(m, 1, 1, &mut item), 0);
            assert_eq!((item.wID, item.fType, item.dwItemData, item.hSubMenu), (15, MFT_STRING, 17, sub));
            assert_ne!(GetMenuItemInfoW(m, 2, 1, &mut item), 0);
            assert_eq!((item.wID, item.fType, item.dwItemData, item.hbmpItem), (16, MFT_STRING, 0, HBMMENU_CALLBACK));
            assert_ne!(GetMenuItemInfoW(m, 3, 1, &mut item), 0);
            assert_eq!((item.wID, item.fType, item.dwItemData), (17, MFT_OWNERDRAW, 42));
            init_shell_popup(sub, none);
            assert_ne!(GetMenuItemInfoW(sub, 0, 1, &mut item), 0);
            assert_eq!((item.wID, item.fType, item.dwItemData), (21, MFT_STRING, 0));
        }
    }
}
