//! Fit the theme face within the native dialog units, leaving the sheet's hit targets intact.
use super::*;

// A tab uses this font only during paint. Sending WM_SETFONT to the tab strip
// would let comctl32 reflow tabs without moving the property pages with them.
pub(super) unsafe fn fit(h: HWND, dc: HDC, label: &[u16], width: i32, height: i32, compact: bool) -> HFONT {
    if dc.is_null() || width <= 0 || height <= 0 { return ptr::null_mut(); }
    let dpi = GetDpiForWindow(h) as i32;
    // Hardware's type column and read-only values only have room for a
    // short line. Try the face at its natural width before compressing it.
    let hardware = matches!(GetDlgCtrlID(h), 1412 | 1415 | 1417 | 1419)
        && panel::hardware(GetParent(h), GetAncestor(h, GA_ROOT));
    let px = (((if hardware { 10 } else { 11 }) * dpi + 48) / 96).max(10);
    let face = w(ui::ui_face());
    let narrow = (px-1, px * 7 / 17);
    for (size, advance) in [(px, 0), (px, px * 8 / 17), narrow].into_iter().skip(if compact { 2 } else { 0 }) {
        let font = CreateFontW(-size, advance, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, face.as_ptr());
        if font.is_null() { break; }
        let old = SelectObject(dc, font);
        let mut r = RECT::default();
        let ok = !old.is_null() && DrawTextW(dc, label.as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE) != 0
            && r.right <= width && r.bottom <= height;
        if !old.is_null() { SelectObject(dc, old); }
        if ok { return font; }
        DeleteObject(font);
    }
    // Keep the original font for long translations and script fallback.
    ptr::null_mut()
}

struct Font {
    old: HFONT,
    new: HFONT,
}

impl Drop for Font {
    fn drop(&mut self) { unsafe { DeleteObject(self.new); } }
}

unsafe extern "system" fn release(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, data: usize) -> LRESULT {
    // The sheet can replace our font itself on a DPI change.
    if m == WM_NCDESTROY || (m == WM_SETFONT && wp != (*(data as *const Font)).new as usize) {
        RemoveWindowSubclass(h, Some(release), id);
        let _owned = Box::from_raw(data as *mut Font);
        return DefSubclassProc(h, m, wp, lp);
    }
    DefSubclassProc(h, m, wp, lp)
}

pub(super) unsafe fn control(h: HWND, kind: &str, style: u32, restore: bool) {
    let id = GetDlgCtrlID(h);
    let devices = matches!(id, 1412 | 1415 | 1417 | 1419) && panel::hardware(GetParent(h), GetAncestor(h, GA_ROOT));
    if !(matches!(kind, "Static" | "Button" | "Edit") || devices && kind == "SysListView32") { return; }
    let mut data = 0;
    if GetWindowSubclass(h, Some(release), THEME_ID, &mut data) != 0 {
        RemoveWindowSubclass(h, Some(release), THEME_ID);
        let font = Box::from_raw(data as *mut Font);
        SendMessageW(h, WM_SETFONT, font.old as _, 0);
    }
    if restore { return; }
    let bits = style & 15;
    let extra = match kind {
        "SysListView32" if devices => 4,
        "Edit" if devices => 3,
        "Static" if matches!(style & 31, 0..=2 | 12) => 0,
        "Button" if bits <= 9 && bits != 7 && style & (BS_MULTILINE | BS_BITMAP | BS_ICON) as u32 == 0 =>
            if bits < 2 { 10 } else { 20 },
        "Edit" if style & (ES_MULTILINE | ES_PASSWORD) as u32 == 0 => 2,
        _ => return,
    };
    let mut label = [0; 512];
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let count = GetWindowTextW(h, label.as_mut_ptr(), label.len() as i32);
    // The shell fills in folder sizes asynchronously. Single-line scrollable
    // edits already support long filenames and paths (including literal '&').
    if devices && kind == "SysListView32" {
        // Measure the actual type column so "Disk drives" remains readable
        // without changing user-controlled column widths or row hit targets.
        let mut cell = LVITEMW { iSubItem: 1, pszText: label.as_mut_ptr(), cchTextMax: label.len() as i32, ..Default::default() };
        let n = SendMessageW(h, LVM_GETITEMTEXTW, 0, &mut cell as *mut _ as _);
        if n <= 0 {
            label[..11].fill(b'M' as u16);
            label[11] = 0;
        }
        let col = SendMessageW(h, LVM_GETCOLUMNWIDTH, 1, 0) as i32;
        if col > 0 { r.right = col - GetDpiForWindow(h) as i32 / 18; }
    } else if devices && kind == "Edit" {
        // The hardware provider populates and replaces values during selection.
        // Reserve a consistent measure before the first WM_SETTEXT arrives.
        if count < 32 {
            label[..32].fill(b'M' as u16);
            label[32] = 0;
        }
    } else if kind=="Static" && matches!(GetDlgCtrlID(h),14405|14408|14410) && count<=0 {
        // The small right-aligned counters can still be blank on the first show.
        label[..7].copy_from_slice(&w("999 GB"));
    } else if kind == "Edit" && style & ES_AUTOHSCROLL as u32 != 0 {
        label[..2].copy_from_slice(&[b'M' as u16, 0]);
    } else if count <= 0 || count == label.len() as i32-1 || label.contains(&10)
        || ((kind == "Edit" || (kind == "Static" && style & 0x80 != 0)) && label.contains(&38)) { return; }
    let dc = GetDC(h);
    let dpi = GetDpiForWindow(h) as i32;
    let width = r.right - extra * dpi / 96;
    // Give short metadata (including volume sizes) its natural width when it fits.
    let compact = kind == "Button" && bits >= 2 && r.right <= dpi;
    let new = fit(h, dc, &label, width, r.bottom, compact);
    ReleaseDC(h, dc);
    if new.is_null() { return; }
    let old = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
    let data = Box::into_raw(Box::new(Font { old, new }));
    if SetWindowSubclass(h, Some(release), THEME_ID, data as _) == 0 {
        drop(Box::from_raw(data));
    } else {
        SendMessageW(h, WM_SETFONT, new as _, 0);
    }
}
