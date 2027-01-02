use super::*;
use super::window::{PinState};

pub(crate) unsafe fn global(command: usize) {
    if command == 6 {
        crate::shared::spawn(|| unsafe { paste() });
        return;
    }
    let windows = WINDOWS.lock().unwrap().clone();
    let show = !windows.iter().any(|&h| IsWindowVisible(h as HWND) != 0);
    let pass = command == 8 && !windows.iter().any(|&h| transparent(h as HWND));
    for h in windows {
        if command == 7 { PostMessageW(h as HWND, SHOW, show as _, 0); }
        else { PostMessageW(h as HWND, PASS, pass as _, 0); }
    }
}

unsafe fn paste() {
    use windows_sys::Win32::System::DataExchange::*;
    let bar = crate::BAR.load(Relaxed) as HWND;
    windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(-4isize as _);
    let mut bmp = null_mut();
    if IsClipboardFormatAvailable(2) != 0 && OpenClipboard(bar) != 0 {
        let raw = GetClipboardData(2);
        if !raw.is_null() { bmp = CopyImage(raw, IMAGE_BITMAP, 0, 0, LR_CREATEDIBSECTION); }
        CloseClipboard();
    }
    if bmp.is_null()
        && let Some(text) = crate::hist::get_text_capped(bar, 8192).filter(|s| !s.trim().is_empty()) {
            bmp = render_text(&text);
        }
    if bmp.is_null() { PostMessageW(bar, crate::SNIP, 9, 0); return; }
    let mut b: BITMAP = zeroed();
    GetObjectW(bmp, size_of::<BITMAP>() as _, (&mut b as *mut BITMAP).cast());
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    spawn_pinned_window(bmp, p.x - b.bmWidth / 2, p.y - b.bmHeight / 2, b.bmWidth, b.bmHeight);
}

unsafe fn render_text(value: &str) -> HBITMAP {
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let px = |n| n * GetDeviceCaps(screen, LOGPIXELSY as i32) / 96;
    let font = CreateFontW(-px(17), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let old_f = SelectObject(dc, font);
    let mut r = RECT { right: px(560), ..zeroed() };
    let mut chars = wide(value);
    let flags = DT_WORDBREAK | DT_NOPREFIX | DT_EXPANDTABS;
    DrawTextW(dc, chars.as_mut_ptr(), -1, &mut r, flags | DT_CALCRECT);
    let pad = px(14);
    let mut bg = RECT { right: r.right.max(px(80)) + pad * 2, bottom: r.bottom + pad * 2, ..zeroed() };
    let bmp = CreateCompatibleBitmap(screen, bg.right, bg.bottom);
    let old = SelectObject(dc, bmp);
    let brush = CreateSolidBrush(rgb(30, 34, 42));
    FillRect(dc, &bg, brush);
    DeleteObject(brush);
    InflateRect(&mut bg, -pad, -pad);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, rgb(245, 246, 249));
    DrawTextW(dc, chars.as_mut_ptr(), -1, &mut bg, flags);
    SelectObject(dc, old);
    SelectObject(dc, old_f);
    DeleteObject(font);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
    bmp
}

unsafe fn transparent(h: HWND) -> bool {
    (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT) != 0
}

pub(super) unsafe fn passthrough(h: HWND, on: bool) {
    let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    let flags = if on { style | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE } else { style & !(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) };
    SetWindowLongW(h, GWL_EXSTYLE, flags as i32);
    SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
}

pub(super) unsafe fn opacity(h: HWND, percent: i32) {
    let mut current = 255;
    GetLayeredWindowAttributes(h, null_mut(), &mut current, null_mut());
    let alpha = if percent == 0 { 255 } else { (current as i32 + percent * 13).clamp(26, 255) };
    SetLayeredWindowAttributes(h, 0, alpha as u8, LWA_ALPHA);
}

pub(super) fn scaled(w: i32, h: i32, factor: f64) -> (i32, i32) {
    let px = |n: i32| (n as f64 * factor).round().max(1.0) as i32;
    (px(w), px(h))
}

pub(super) unsafe fn zoom(h: HWND, code: usize) {
    let st = &mut *(GetWindowLongPtrW(h, GWLP_USERDATA) as *mut PinState);
    let mut r: RECT = zeroed();
    GetWindowRect(h, &mut r);
    let (w, height) = (r.right - r.left, r.bottom - r.top);
    let (sw, sh) = (st.src_w, st.src_h);
    let ratio = w as f64 / sw as f64;
    let (nw, nh) = match code {
        12 => if let Some(size) = st.full.take() { size } else {
            st.full = Some((w, height));
            scaled(sw, sh, (128.0 / sw.max(sh) as f64).min(ratio))
        },
        _ => {
            st.full = None;
            let k = match code { 3 => ratio * 1.1, 4 => ratio / 1.1, _ => 1.0 };
            scaled(sw, sh, k.clamp(16.0 / sw.max(sh) as f64, (16384.0 / sw.max(sh) as f64).max(1.0)))
        }
    };
    SetWindowPos(h, null_mut(), r.left + (w - nw)/2, r.top + (height - nh)/2, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE);
}

unsafe fn transform(h: HWND, op: usize) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let st = &mut *(GetWindowLongPtrW(h, GWLP_USERDATA) as *mut PinState);
    let mut image = null_mut();
    if GdipCreateBitmapFromHBITMAP(st.bmp, null_mut(), &mut image) != 0 { return; }
    let kind = match op { 7 => Rotate270FlipNone, 8 => Rotate90FlipNone, 9 => RotateNoneFlipX, _ => RotateNoneFlipY };
    let mut bmp = null_mut();
    if GdipImageRotateFlip(image as _, kind) == 0 { GdipCreateHBITMAPFromBitmap(image, &mut bmp, 0); }
    GdipDisposeImage(image as _);
    if bmp.is_null() { return; }
    DeleteObject(st.bmp);
    st.bmp = bmp;
    if op <= 8 {
        std::mem::swap(&mut st.src_w, &mut st.src_h);
        st.full = st.full.map(|(w, h)| (h, w));
        let mut r: RECT = zeroed();
        GetWindowRect(h, &mut r);
        let (w, height) = (r.right - r.left, r.bottom - r.top);
        SetWindowPos(h, null_mut(), r.left + (w-height)/2, r.top + (height-w)/2, height, w, SWP_NOACTIVATE | SWP_NOZORDER);
    }
    InvalidateRect(h, null(), 0);
}

pub(super) unsafe fn menu(h: HWND) {
    let menu = CreatePopupMenu();
    let thumb = (*(GetWindowLongPtrW(h, GWLP_USERDATA) as *const PinState)).full.is_some();
    AppendMenuW(menu, MF_STRING, 17, wide(tr!("topbar.annotate_space")).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let lines = [
        tr!("topbar.copy_image"),
        tr!("topbar.save_as"),
        tr!("topbar.zoom_in"),
        tr!("topbar.zoom_out"),
        tr!("topbar.actual_size"),
        tr!("topbar.reset_opacity"),
        tr!("topbar.rotate_left_90"),
        tr!("topbar.rotate_right_90"),
        tr!("topbar.flip_horizontally"),
        tr!("topbar.flip_vertically"),
        tr!("topbar.click_through"),
        if thumb { tr!("topbar.restore_size") } else { tr!("topbar.thumbnail") },
        tr!("topbar.close_pin"),
    ];
    for (n, label) in lines.iter().enumerate() {
        if n == 5 {
            AppendMenuW(menu, MF_STRING, 14, wide(tr!("topbar.decrease_opacity")).as_ptr());
            AppendMenuW(menu, MF_STRING, 15, wide(tr!("topbar.increase_opacity")).as_ptr());
        }
        if matches!(n, 2 | 6 | 10 | 12) { AppendMenuW(menu, MF_SEPARATOR, 0, null()); }
        if n == 10 { frame::option(menu, 16); }
        AppendMenuW(menu, MF_STRING, n + 1, wide(label).as_ptr());
    }
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(h);
    crate::i18n::style::menus();
    let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null()) as usize;
    DestroyMenu(menu);
    command(h, id);
}

pub(super) unsafe fn command(h: HWND, id: usize) {
    if GetWindowLongPtrW(h, GWLP_USERDATA) == 0 { return; }
    match id {
        17 => super::edit::begin(h),
        1 => {
            let copy = CopyImage((*(GetWindowLongPtrW(h, GWLP_USERDATA) as *const PinState)).bmp, IMAGE_BITMAP, 0, 0, LR_CREATEDIBSECTION);
            if !copy.is_null() && crate::copy_bitmap(copy) { crate::shot::success(""); }
        }
        2 => {
            let (filter, def_ext, def_name) = crate::shot::save_dialog_spec(crate::opt(crate::Opt::ShotFormat));
            if let Some(path) = crate::settings::pick_file(h, true, filter, def_ext, def_name) {
                let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const PinState;
                let target = std::path::Path::new(&path);
                let ext = crate::shot::encode_ext_for_path(target, def_ext);
                if !ptr.is_null() && crate::shot::encode((*ptr).bmp, target, ext) { crate::shot::success(&path); }
            }
        }
        3..=5 | 12 => zoom(h, id),
        6 => opacity(h, 0),
        14 => opacity(h, -1),
        15 => opacity(h, 1),
        7..=10 => transform(h, id),
        11 => {
            passthrough(h, true);
            PostMessageW(crate::BAR.load(Relaxed) as HWND, crate::SNIP, 10, 0);
        }
        13 => { DestroyWindow(h); }
        16 => frame::toggle(h),
        _ => {}
    }
}
