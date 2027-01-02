//! The settings window itself: its messages, and saving.
use super::*;

const T_AFTER_RESET: usize = 1;

/// Shows `w` in the settings window, which is made when there is none yet.
pub(super) unsafe fn show(mut w: Win) -> bool {
    let old = ws(|w| w.hwnd) as HWND;
    if !old.is_null() && IsWindow(old) != 0 {
        KillTimer(old, T_AFTER_RESET);
        SetWindowTextW(old, wide(&w.title).as_ptr());
        ws(|s| {
            (w.hwnd, w.scale, w.fonts) = (s.hwnd, s.scale, std::mem::take(&mut s.fonts));
            *s = w;
        });
        ShowWindow(old, SW_RESTORE);
        winrust_common::fg::force(old);
        InvalidateRect(old, null(), 0);
        return true;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    let cls = wide(CLASS);
    ONCE.call_once(|| {
        let mut c: WNDCLASSW = zeroed();
        c.lpfnWndProc = Some(proc_);
        c.hInstance = GetModuleHandleW(null());
        c.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        c.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        c.lpszClassName = cls.as_ptr();
        RegisterClassW(&c);
    });
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY), &mut mi);
    let wa = mi.rcWork;
    w.scale = store_scroll::fit(st(|s| s.scale), (WW, WH), &wa);
    let (cx, cy) = ((WW as f32 * w.scale) as i32, (WH as f32 * w.scale) as i32);
    let (x, y) = (wa.left + (wa.right - wa.left - cx) / 2, wa.top + (wa.bottom - wa.top - cy) / 2);
    let h = CreateWindowExW(WS_EX_APPWINDOW, cls.as_ptr(), wide(&w.title).as_ptr(), WS_POPUP | WS_SYSMENU, x, y, cx, cy, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    if h.is_null() {
        return false;
    }
    w.hwnd = h as isize;
    ws(|s| *s = w);
    restyle(h);
    ShowWindow(h, SW_SHOW);
    winrust_common::fg::force(h);
    true
}

unsafe fn restyle(h: HWND) {
    let scale = ws(|w| w.scale);
    let font = |px: i32, weight: i32| CreateFontW(-((px as f32 * scale).round() as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, wide(ui_face()).as_ptr()) as isize;
    let fonts = vec![font(18, 700), font(13, 400), font(13, 600)];
    for f in ws(|w| std::mem::replace(&mut w.fonts, fonts)) {
        DeleteObject(f as _);
    }
    let (round, dark, border) = (if style().square() { 1i32 } else { 2i32 }, !style().light() as i32, rgb(c_border()) as i32);
    DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    DwmSetWindowAttribute(h, 34, &border as *const _ as _, 4);
    winrust_common::icons::apply(h, 1);
}

/// Writes the ini file and has the mod loaded again; what could not be written stays marked as not saved.
unsafe fn save() {
    let (ini, rows) = ws(|w| {
        w.editing = None;
        w.rows.iter_mut().for_each(Row::tidy);
        (w.ini.clone(), w.rows.iter().filter(|r| !r.key.is_empty() && r.valid()).cloned().collect::<Vec<_>>())
    });
    let text = schema::update(&fs::read_to_string(&ini).unwrap_or_default(), &rows);
    let saved = ini.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) && fs::write(&ini, text).is_ok();
    ws(|w| w.dirty = !saved);
    if saved {
        crate::actions::notify_launcher();
    }
}

/// Back to the mod's own values: without its ini file the mod writes a new one when it loads.
unsafe fn reset(h: HWND) {
    let ini = ws(|w| {
        w.remember();
        (w.editing, w.waits) = (None, 10);
        w.ini.clone()
    });
    if fs::remove_file(&ini).is_ok() {
        crate::actions::notify_launcher();
        SetTimer(h, T_AFTER_RESET, 300, None);
    }
}

unsafe fn pick_color(owner: HWND, current: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
    let mut custom = [rgb((255, 255, 255)); 16];
    let mut cc: CHOOSECOLORW = zeroed();
    cc.lStructSize = size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = owner;
    cc.rgbResult = rgb(schema::rgb_of(current).unwrap_or(c_accent()));
    cc.lpCustColors = custom.as_mut_ptr();
    cc.Flags = CC_FULLOPEN | CC_RGBINIT;
    let (r, g, b) = (ChooseColorW(&mut cc) != 0).then(|| cr(cc.rgbResult))?;
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

unsafe fn click(h: HWND, hit: Option<Hit>, back: bool) {
    if !matches!(hit, Some(Hit::Close)) && ws(|w| w.dirty && hit != w.editing.map(|k| Hit::Row(k, Part::Value))) {
        save(); // a typed value is done when something else is clicked
    }
    ws(|w| (w.searching, w.editing) = (hit == Some(Hit::Search), None));
    match hit {
        Some(Hit::Close) => _ = DestroyWindow(h),
        Some(Hit::OpenFile) => store_win::edit(&ws(|w| w.ini.clone()), ""),
        Some(Hit::Reset) => reset(h),
        Some(Hit::Save) => save(),
        Some(Hit::Row(k, Part::Swatch)) => {
            let current = ws(|w| w.rows[k].value.clone());
            if let Some(picked) = pick_color(h, &current) {
                ws(|w| {
                    w.remember();
                    w.rows[k].value = picked;
                });
                save();
            }
        }
        Some(Hit::Row(k, part)) => {
            let typed = part == Part::Value && ws(|w| matches!(w.rows[k].kind, Kind::Int(..) | Kind::Color | Kind::Text));
            ws(|w| w.selected = Some(k));
            if typed {
                ws(|w| {
                    w.remember();
                    w.editing = Some(k);
                });
            } else {
                ws(|w| w.step(k, back || part == Part::Minus));
                save();
            }
        }
        Some(Hit::Search) | None => {}
    }
    if IsWindow(h) != 0 {
        InvalidateRect(h, null(), 0);
    }
}

/// Up and down pick a row, the other keys change it; false for a key that is not for the rows.
unsafe fn key(h: HWND, vk: u16) -> bool {
    if ws(|w| w.searching || w.editing.is_some()) {
        return false;
    }
    match vk {
        VK_UP | VK_DOWN => ws(|w| {
            let rows = w.visible();
            if rows.is_empty() { return; }
            let slot = rows.iter().position(|k| Some(*k) == w.selected);
            let slot = match slot {
                None => 0,
                Some(s) if vk == VK_UP => s.saturating_sub(1),
                Some(s) => (s + 1).min(rows.len() - 1),
            };
            w.selected = Some(rows[slot]);
            let (top, room) = (slot as i32 * (ROW_H + ROW_GAP), WH - FOOT_H - LIST_TOP - 8);
            w.scroll = w.scroll.clamp(top + ROW_H - room, top).clamp(0, max_scroll(rows.len()));
        }),
        VK_LEFT | VK_RIGHT | VK_SPACE => {
            let Some((k, number)) = ws(|w| w.selected.map(|k| (k, matches!(w.rows[k].kind, Kind::Int(..))))) else { return true };
            let part = if !number { Part::Value } else if vk == VK_LEFT { Part::Minus } else { Part::Plus };
            click(h, Some(Hit::Row(k, part)), vk == VK_LEFT);
        }
        _ => return false,
    }
    InvalidateRect(h, null(), 0);
    true
}

unsafe fn character(h: HWND, unit: u32) {
    const CTRL_F: u32 = 6;
    const CTRL_S: u32 = 19;
    const CTRL_Z: u32 = 26;
    const ENTER: u32 = 13;
    const ESC: u32 = 27;
    match unit {
        CTRL_F => ws(|w| (w.searching, w.editing) = (true, None)),
        CTRL_S => save(),
        CTRL_Z => {
            if ws(|w| w.undo.pop().map(|rows| w.rows = rows)).is_some() {
                save();
            }
        }
        ENTER => {
            if !ws(|w| std::mem::take(&mut w.searching)) {
                save();
            }
        }
        ESC => {
            let stop = ws(|w| {
                if w.editing.take().is_some() {
                    if let Some(rows) = w.undo.pop() { w.rows = rows; }
                    w.dirty = false;
                    return true;
                }
                let stop = w.searching || !w.filter.is_empty();
                (w.searching, w.scroll) = (false, if stop { 0 } else { w.scroll });
                w.filter.clear();
                stop
            });
            if !stop {
                DestroyWindow(h);
                return;
            }
        }
        _ => ws(|w| {
            if w.searching {
                store_input::edit(&mut w.filter, &mut w.pending_high, unit);
                w.scroll = 0;
            } else if let Some(k) = w.editing {
                store_input::edit(&mut w.rows[k].value, &mut w.pending_high, unit);
                w.dirty = true;
            }
        }),
    }
    InvalidateRect(h, null(), 0);
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == winrust_common::style::msg() {
        winrust_common::style::reload();
        restyle(h);
        InvalidateRect(h, null(), 0);
        return 0;
    }
    if m == WM_KEYDOWN && key(h, wp as u16) {
        return 0;
    }
    let bar = matches!(m, WM_MOUSEWHEEL | WM_KEYDOWN | WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED).then(|| ws(|w| (w.bar, w.scale, w.visible().len())));
    if let Some((bar, scale, n)) = bar && bar.message(h, &view(n), scale, m, wp, lp, |b, pos| ws(|w| (w.bar, w.scroll) = (b, pos))) {
        return 0;
    }
    let pos = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match m {
        WM_NCHITTEST => {
            let mut p = POINT { x: pos().0, y: pos().1 };
            ScreenToClient(h, &mut p);
            let top = (p.y as f32) < TITLE_H as f32 * ws(|w| w.scale);
            if top && hit_at(p.x, p.y) != Some(Hit::Close) { HTCAPTION as isize } else { HTCLIENT as isize }
        }
        WM_MOUSEMOVE => {
            let over = hit_at(pos().0, pos().1);
            if ws(|w| std::mem::replace(&mut w.hover, over)) != over {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(null_mut(), if ws(|w| w.hover.is_some()) { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let hit = hit_at(pos().0, pos().1);
            if m == WM_LBUTTONUP || matches!(hit, Some(Hit::Row(..))) {
                click(h, hit, m == WM_RBUTTONUP);
            }
            0
        }
        WM_CHAR => {
            character(h, wp as u32);
            0
        }
        WM_TIMER if wp == T_AFTER_RESET => {
            let (loaded, over) = ws(|w| {
                w.waits = w.waits.saturating_sub(1);
                (w.load(), w.waits == 0)
            });
            if loaded || over {
                KillTimer(h, T_AFTER_RESET); // without rs-launcher nothing writes the file: the old values stay on screen
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint::paint(h);
            0
        }
        WM_DESTROY => {
            for f in ws(|w| std::mem::take(w).fonts) {
                DeleteObject(f as _);
            }
            if !store_win::is_open() {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
