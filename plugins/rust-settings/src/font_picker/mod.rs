//! A modal family chooser. Browsing never writes a preference or changes the
//! typeface used to operate the controls themselves.
use crate::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED};
mod paint;
mod layout;
pub(crate) use paint::{action_button, apply, cancel};

const SEARCH: i32 = 11;
const LIST: i32 = 12;
const SAMPLE: i32 = 13;

struct Picker {
    names: Vec<String>,
    current: String,
    theme: Theme,
    background: HBRUSH,
    surface: HBRUSH,
    field: HBRUSH,
    fonts: std::cell::Cell<[isize; 7]>,
    dpi: std::cell::Cell<i32>,
    rows: std::cell::Cell<i32>,
    drag: std::cell::Cell<Option<i32>>,
}

impl Drop for Picker {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.background);
            DeleteObject(self.surface);
            DeleteObject(self.field);
            for font in self.fonts.take() { if font != 0 { DeleteObject(font as _); } }
        }
    }
}

fn families(current: &str) -> Vec<String> {
    unsafe extern "system" fn collect(lf: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, data: LPARAM) -> i32 {
        let face = unsafe { &(*lf).lfFaceName };
        let n = face.iter().position(|&x| x == 0).unwrap_or(face.len());
        if let Ok(name) = String::from_utf16(&face[..n]) && unsafe { (*lf).lfCharSet } != SYMBOL_CHARSET {
            unsafe { (*(data as *mut Vec<String>)).push(name); }
        }
        1
    }
    let mut names = vec![current.to_owned()];
    unsafe {
        let dc = GetDC(null_mut());
        if !dc.is_null() {
            let lf = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
            EnumFontFamiliesExW(dc, &lf, Some(collect), (&raw mut names) as isize, 0);
            ReleaseDC(null_mut(), dc);
        }
    }
    // The shared font preference treats a comma as a charset delimiter.
    // Segoe UI is the shared reset sentinel. Offer it only as the active face.
    names.retain(|s| (s == current || !s.eq_ignore_ascii_case("Segoe UI")) && !s.is_empty() && !s.starts_with('@') && !s.contains(','));
    names.sort_by_cached_key(|s| s.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

fn matches(names: &[String], query: &str, current: &str) -> (Vec<usize>, Option<usize>) {
    let q = query.trim().to_lowercase();
    let mut rows = Vec::new();
    let (mut exact, mut prefix) = (None, None);
    for (i, name) in names.iter().enumerate() {
        let lower = name.to_lowercase();
        if !lower.contains(&q) { continue; }
        if lower == q || (q.is_empty() && name == current) { exact = Some(rows.len()); }
        if prefix.is_none() && lower.starts_with(&q) { prefix = Some(rows.len()); }
        rows.push(i);
    }
    let selected = exact.or(prefix).or_else(|| (!rows.is_empty()).then_some(0));
    (rows, selected)
}

pub(super) fn choose(owner: HWND, current: &str) -> Option<String> {
    let theme = theme();
    unsafe {
        let picker = Picker {
            names: families(current), current: current.into(), theme,
            background: CreateSolidBrush(theme.bg), surface: CreateSolidBrush(theme.group()), field: CreateSolidBrush(theme.field()),
            fonts: Default::default(), dpi: std::cell::Cell::new(96), rows: std::cell::Cell::new(6), drag: Default::default(),
        };
        // EndDialog returns a one-based family id, or zero for Cancel.
        let id = DialogBoxParamW(GetModuleHandleW(null()), 201 as _, owner, Some(dialog), (&raw const picker) as isize);
        picker.names.get(id.checked_sub(1)? as usize).filter(|s| *s != current).cloned()
    }
}

unsafe fn selection(h: HWND, row: usize) -> isize {
    unsafe {
        if row == usize::MAX { return -1; }
        SendDlgItemMessageW(h, LIST, LB_GETITEMDATA, row, 0)
    }
}

unsafe fn selected(h: HWND) -> isize {
    unsafe { selection(h, SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0) as usize) }
}

unsafe fn preview(h: HWND, picker: &Picker) {
    unsafe {
        let name = picker.names.get(selected(h) as usize);
        EnableWindow(GetDlgItem(h, IDOK), i32::from(name.is_some_and(|n| *n != picker.current)));
        SetDlgItemTextW(h, SAMPLE, wide(name.map_or(paint::empty(), String::as_str)).as_ptr());
        InvalidateRect(GetDlgItem(h, SAMPLE), null(), 0);
        InvalidateRect(h, null(), 0);
    }
}

unsafe fn filter(h: HWND, picker: &Picker) {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(winrust_common::ui::edit_field(h, SEARCH), buf.as_mut_ptr(), buf.len() as i32);
        let (rows, choice) = matches(&picker.names, &String::from_utf16_lossy(&buf[..n as usize]), &picker.current);
        let list = GetDlgItem(h, LIST);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for i in rows {
            let pos = SendMessageW(list, LB_ADDSTRING, 0, wide(&picker.names[i]).as_ptr() as isize);
            if pos >= 0 { SendMessageW(list, LB_SETITEMDATA, pos as usize, i as isize); }
        }
        let rows = SendMessageW(list, LB_GETCOUNT, 0, 0) as i32;
        if picker.fonts.get()[0] == 0 || rows.clamp(2,tokens::font_picker::ROWS) != picker.rows.get() {
            layout::place(h, picker, None);
        }
        if let Some(index) = choice {
            SendMessageW(list, LB_SETCURSEL, index, 0);
            SendMessageW(list, LB_SETTOPINDEX, index.saturating_sub(picker.rows.get() as usize / 2), 0);
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        ShowWindow(list, if rows == 0 { SW_HIDE } else { SW_SHOWNA });
        InvalidateRect(list, null(), 1);
        preview(h, picker);
    }
}

unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(h, GWLP_USERDATA, lp);
            let picker = &*(lp as *const Picker);
            winrust_common::style::set_dark_title_bar(h, !picker.theme.light);
            paint::labels(h);
            layout::subclass(h);
            SendDlgItemMessageW(h, SEARCH, EM_LIMITTEXT, 127, 0);
            filter(h, picker);
            return 1;
        }
        let Some(picker) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Picker).as_ref() else { return 0 };
        match msg {
            WM_COMMAND => match ((wp & 0xffff) as i32, (wp >> 16) as u32) {
                (SEARCH, EN_CHANGE) => filter(h, picker),
                (LIST, LBN_SELCHANGE) => preview(h, picker),
                (SEARCH, EN_SETFOCUS | EN_KILLFOCUS) | (LIST, LBN_SETFOCUS | LBN_KILLFOCUS) => {
                    InvalidateRect(h, null(), 0);
                    InvalidateRect(GetDlgItem(h, LIST), null(), 0);
                }
                (IDOK, _) => {
                    let index = selected(h);
                    if index >= 0 { EndDialog(h, index + 1); }
                }
                (IDCANCEL, _) => { EndDialog(h, 0); }
                _ => return 0,
            },
            WM_DPICHANGED if lp != 0 => layout::place(h, picker, Some((&*(lp as *const RECT), (wp & 0xffff) as i32))),
            WM_PAINT => paint::background(h, picker),
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if !layout::pointer(h, picker, msg, lp) { return 0; }
            }
            WM_CLOSE => { EndDialog(h, 0); }
            WM_DRAWITEM if lp != 0 => paint::draw(h, picker, &*(lp as *const DRAWITEMSTRUCT)),
            WM_CTLCOLORDLG => return picker.background as _,
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
                let label = msg == WM_CTLCOLORSTATIC;
                SetTextColor(wp as _, picker.theme.fg);
                let edit = msg == WM_CTLCOLOREDIT;
                SetBkColor(wp as _, if label { picker.theme.bg } else if edit { picker.theme.field() } else { picker.theme.group() });
                return if label { picker.background } else if edit { picker.field } else { picker.surface } as _;
            }
            _ => return 0,
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_prefers_current_then_exact_then_prefix_and_handles_no_matches() {
        let names = ["A Sans", "Sans", "Sans Extended", "Écran"].map(String::from);
        assert_eq!(matches(&names, "", "Sans Extended").1, Some(2));
        assert_eq!(matches(&names, " SANS ", "A Sans"), (vec![0,1,2], Some(1)));
        assert_eq!(matches(&names, "sa", "A Sans").1, Some(1));
        assert_eq!(matches(&names, "éC", ""), (vec![3], Some(0)));
        assert_eq!(matches(&names, "missing", "Sans"), (vec![], None));
    }
}
