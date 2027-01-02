//! All decisions use the Settings palette, typography and native dialog keyboard model.
//! Only an explicit click on a visible answer can authorize an operation.
use crate::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Controls::{EM_LIMITTEXT, EM_GETLINECOUNT, EM_SETMARGINS, DRAWITEMSTRUCT, ODS_SELECTED};
use winrust_common::dialog::{BTN_CANCEL, BTN_PRIMARY, BTN_SECONDARY, ButtonLayout, DialogButton, DialogSpec, Tone};
mod layout;
mod scroll;

fn action() -> &'static str {
    tr!("rust_settings.uninstall")
}

pub(super) fn uninstall(owner: HWND, name: &str) -> bool {
    if name.trim().is_empty() { return false; }
    let ask = trf!("rust_settings.uninstall_ui", name);
    decision(owner, action(), &ask, "", action(), Tone::Danger)
}

pub(super) fn cleanup(owner: HWND, title: &str, question: &str) -> i32 {
    let delete = tr!("rust_settings.delete");
    if decision(owner, title, question, "", delete, Tone::Danger) { IDYES } else { IDCANCEL }
}

pub(super) fn saved_network(owner: HWND, message: &str) -> i32 {
    let replace = tr!("rust_settings.replace_password");
    let saved = tr!("rust_settings.use_saved_network");
    let mut spec = question("Wi-Fi", message, "");
    spec.buttons.insert(0, DialogButton::new(BTN_PRIMARY, saved, Some(Tone::Accent)));
    spec.buttons.insert(1, DialogButton::new(BTN_SECONDARY, replace, None));
    spec.default_id = BTN_PRIMARY; // same non-destructive default as the old No response
    match show_spec(owner, &spec) {
        BTN_PRIMARY => IDNO,
        BTN_SECONDARY => IDYES,
        _ => IDCANCEL,
    }
}

pub(super) fn pin_matches(message: &str) -> bool {
    let pair = tr!("rust_settings.pair_ui");
    decision(null_mut(), "Bluetooth", message, "", pair, Tone::Accent)
}

pub(super) fn license(title: &str, message: &str, terms: &str) -> bool {
    let accept = tr!("rust_settings.accept_and_install");
    !terms.trim().is_empty() && decision(null_mut(), title, message, terms, accept, Tone::Accent)
}

pub(super) fn notice(title: &str, message: &str) {
    let mut spec = question(title, message, "");
    spec.buttons[0].label = tr!("rust_settings.close").into();
    show_spec(null_mut(), &spec);
}

fn question(title: &str, heading: &str, body: &str) -> DialogSpec {
    DialogSpec {
        title: title.into(), brand: String::new(), heading: heading.into(), body: body.into(),
        bullets: Vec::new(), icon: "", icon_tone: Tone::Accent,
        layout: ButtonLayout::Row, default_id: BTN_CANCEL,
        buttons: vec![DialogButton::new(BTN_CANCEL, font_picker::cancel(), None)],
    }
}

fn decision(owner: HWND, title: &str, heading: &str, body: &str, action: &str, tone: Tone) -> bool {
    let mut spec = question(title, heading, body);
    spec.buttons.insert(0, DialogButton::new(BTN_PRIMARY, action, Some(tone)));
    show_spec(owner, &spec) == BTN_PRIMARY
}

struct Data<'a> {
    spec: &'a DialogSpec,
    theme: Theme,
    body: String,
    brush: HBRUSH,
    fonts: Cell<[isize; 7]>,
    dpi: Cell<i32>,
    stacked: Cell<bool>,
    scroll: Cell<Option<scroll::Track>>,
    drag: Cell<Option<i32>>,
}

fn details(spec: &DialogSpec) -> String {
    let mut text = spec.body.replace("\r\n", "\n").replace('\r', "\n");
    for line in &spec.bullets {
        text.push_str("\n\n•  ");
        text.push_str(line);
    }
    text.replace('\n', "\r\n")
}

pub(crate) fn show_spec(owner: HWND, spec: &DialogSpec) -> i32 {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    if spec.heading.contains('\0') || spec.body.contains('\0') { return BTN_CANCEL; }
    unsafe {
        // The update helper and direct shortcut link can run before the main window exists.
        let mut token = 0;
        if MAIN.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            let gdi = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
            GdiplusStartup(&mut token, &gdi, null_mut());
        }
        let t = theme();
        let data = Data {
            spec, theme: t, body: details(spec), brush: CreateSolidBrush(t.bg),
            fonts: Cell::default(), dpi: Cell::new(96), stacked: Cell::new(false), scroll: Cell::new(None), drag: Cell::new(None),
        };
        let answer = DialogBoxParamW(GetModuleHandleW(null()), 202 as _, owner, Some(dialog), (&raw const data) as isize) as i32;
        DeleteObject(data.brush);
        layout::free(data.fonts.take());
        if token != 0 { GdiplusShutdown(token); }
        if spec.buttons.iter().any(|b| b.id == answer) { answer } else { BTN_CANCEL }
    }
}

unsafe fn init(h: HWND, d: &Data) -> bool {
    unsafe {
        winrust_common::style::set_dark_title_bar(h, !d.theme.light);
        let border = frame_color(&d.theme);
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, 34, (&raw const border).cast(), 4);
        SetWindowTextW(h, wide(&d.spec.title).as_ptr());
        if SetDlgItemTextW(h, 10, wide(&d.spec.heading).as_ptr()) == 0 { return false; }
        let body = GetDlgItem(h, 11);
        if d.body.is_empty() {
            ShowWindow(body, SW_HIDE);
        } else {
            scroll::watch(body);
            SendMessageW(body, EM_LIMITTEXT, d.body.encode_utf16().count(), 0);
            if SetWindowTextW(body, wide(&d.body).as_ptr()) == 0 || GetWindowTextLengthW(body) as usize != d.body.encode_utf16().count() {
                return false;
            }
        }
        for id in [BTN_PRIMARY, BTN_SECONDARY, BTN_CANCEL] {
            if let Some(button) = d.spec.buttons.iter().find(|b| b.id == id) {
                let mut label = button.label.clone();
                if !button.subtitle.is_empty() { label.push('\n'); label.push_str(&button.subtitle); }
                if SetDlgItemTextW(h, id, wide(&label).as_ptr()) == 0 { return false; }
            } else {
                ShowWindow(GetDlgItem(h, id), SW_HIDE);
            }
        }
        layout::place(h, d, None);
        if GetWindow(h, GW_OWNER).is_null() && d.spec.buttons.len() > 1 {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        SetFocus(GetDlgItem(h, d.spec.default_id));
        true
    }
}

unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(h, GWLP_USERDATA, lp);
            if !init(h, &*(lp as *const Data)) { EndDialog(h, BTN_CANCEL as isize); }
            return 0;
        }
        let Some(d) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Data).as_ref() else { return 0 };
        match msg {
            WM_CLOSE => { EndDialog(h, BTN_CANCEL as isize); }
            WM_COMMAND => {
                let id = (wp & 0xffff) as i32;
                if id == IDCANCEL {
                    EndDialog(h, BTN_CANCEL as isize);
                } else if id == IDOK {
                    let focus = GetFocus();
                    if d.spec.buttons.iter().any(|b| GetDlgItem(h, b.id) == focus) { SendMessageW(focus, BM_CLICK, 0, 0); }
                } else if wp >> 16 == 0 && lp != 0 && d.spec.buttons.iter().any(|b| b.id == id) && lp == GetDlgItem(h, id) as isize {
                    EndDialog(h, id as isize);
                } else { return 0; }
            }
            WM_DPICHANGED if lp != 0 => layout::place(h, d, Some((*(lp as *const RECT), (wp & 0xffff) as i32))),
            WM_PAINT if d.scroll.get().is_some() => scroll::paint(h, d),
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_MOUSEWHEEL => {
                if !scroll::pointer(h, d, msg, wp, lp) { return 0; }
            }
            WM_CTLCOLORDLG => return d.brush as _,
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                SetTextColor(wp as _, d.theme.fg);
                SetBkColor(wp as _, d.theme.bg);
                return d.brush as _;
            }
            WM_DRAWITEM if lp != 0 => layout::draw(d, &*(lp as *const DRAWITEMSTRUCT)),
            _ => return 0,
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_the_end_of_long_terms_and_normalize_native_edit_line_breaks() {
        let long = format!("{}\nEnd of licence\r\nLast line", "A".repeat(12_000));
        let spec = question("Update", "Accept?", &long);
        let body = details(&spec);
        assert!(body.ends_with("\r\nEnd of licence\r\nLast line"));
        assert!(body.starts_with(&"A".repeat(12_000)));
        assert_eq!(spec.default_id, BTN_CANCEL);
    }

    #[test]
    fn developer_warnings_are_all_included_and_cancel_is_always_available() {
        use winrust_common::dev_updates::*;
        for spec in [enable_dev_spec(), gcm_signin_spec(), gcm_missing_spec(true), gcm_missing_spec(false), stable_restore_spec("1.0")] {
            let text = details(&spec);
            assert!(spec.bullets.iter().all(|s| text.contains(s)));
            assert_eq!(spec.default_id, BTN_CANCEL);
            assert!(spec.buttons.iter().any(|b| b.id == BTN_CANCEL));
            assert!(spec.buttons.iter().all(|b| matches!(b.id, BTN_CANCEL | BTN_PRIMARY | BTN_SECONDARY)));
        }
    }

    #[test]
    fn invalid_dialog_data_does_not_authorize_anything() {
        assert!(!license("Test", "Accept?", ""));
        assert!(!license("Test", "Accept?", "first\0second"));
        assert!(!uninstall(null_mut(), "  "));
        assert!(!uninstall(null_mut(), "name\0suffix"));
    }
}
