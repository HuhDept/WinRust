//! Hit testing, clicks, scrolling and the window procedure.
use super::*;
use winrust_common::scrollbar::Press;

pub(crate) fn logical_x(x: f32, width: f32, rtl: bool) -> f32 {
    if rtl { width - 1.0 - x } else { x }
}

/// Clickable thing under the cursor (ID_*). While a panel is up only its buttons count; while a job runs nothing does.
pub(crate) unsafe fn hit(hwnd: HWND, lp: isize) -> Option<usize> {
    let (x, y) = ((lp & 0xFFFF) as i16 as f32, ((lp >> 16) & 0xFFFF) as i16 as f32);
    let mut rc: RECT = zeroed();
    let s = scale();
    GetClientRect(hwnd, &mut rc);
    let x = logical_x(x, rc.right as f32, winrust_common::lang().is_rtl());
    let w = rc.right as f32 / s;
    let inside = |b: Box4| x >= b[0] * s && x <= b[2] * s && y >= b[1] * s && y <= b[3] * s;
    if let Some(i) = SETTINGS.get() {
        return hit_settings_panel(w, i, inside);
    }
    if DIALOG.with_borrow(|d| d.is_some()) {
        let (_, cancel, ok) = dialog_boxes(w);
        return if inside(ok) { Some(ID_OK) } else if inside(cancel) { Some(ID_CANCEL) } else { None };
    }
    if BUSY.load(Relaxed) {
        return None;
    }
    if VIEW_MODE.get() == ViewMode::Desktop {
        if let Some(pi) = INFO_OPEN.get() {
            if let Some(h) = hit_popover(pi, inside) {
                return Some(h);
            }
        }
    }
    if inside(lang_box()) {
        return Some(ID_LANG);
    }
    if update::NEWER.lock().unwrap().is_some() && inside(update_box()) {
        return Some(ID_UPDATE);
    }
    let st = State::read();
    if let Some(h) = hit_topbar(&st, inside) {
        return Some(h);
    }
    let n_inst = rows().any(|i| INSTALLED[i].load(Relaxed));
    match st.page {
        0 => {
            if VIEW_MODE.get() == ViewMode::List {
                if let Some(h) = list_view::hit_list(&st, inside) {
                    return Some(h);
                }
            } else {
                if let Some(i) = desk::help_at(inside) {
                    return Some(ID_HELP + i);
                }
                if let Some(i) = desk::gear_at(inside).filter(|_| !st.upd) {
                    return Some(ID_GEAR + i);
                }
                if !st.upd && inside(wt_pill_box()) {
                    return Some(ID_WT_PILL);
                }
                if let Some(i) = desk::part_at(inside) {
                    return (!st.upd || STALE[i].load(Relaxed)).then_some(ID_CHECK + i);
                }
            }
            if !st.upd && n_inst && inside(rollback_box()) {
                return Some(ID_ROLLBACK);
            }
            if !st.upd && n_inst && winrust_common::shortcuts::tool_exe().is_some() && inside(shortcuts_box()) {
                return Some(ID_SHORTCUTS);
            }
            if !st.upd && !n_inst && inside(wide_link_box()) {
                return Some(ID_TRY);
            }
            if inside(back_box()) {
                return desk::secondary().map(|(id, _)| id);
            }
            (inside(primary_box()) && desk::primary().1 != 3).then_some(ID_MAIN)
        }
        3 => {
            if VIEW_MODE.get() == ViewMode::List {
                if let Some(h) = list_view::hit_list(&st, inside) {
                    return Some(h);
                }
            } else if let Some(i) = desk::part_at(inside) {
                return RESULTS.lock().unwrap().iter().any(|r| r.0 == i && r.2.is_some()).then_some(ID_CHECK + i);
            }
            if show_default_link() && inside(wide_link_box()) {
                return Some(ID_DEFAULT_APPS);
            }
            if inside(back_box()) {
                return Some(ID_BACK);
            }
            inside(primary_box()).then_some(ID_MAIN)
        }
        _ => None,
    }
}

fn toggle_component(i: usize) {
    if locked(i) {
        return;
    }
    MSG.lock().unwrap().0.clear();
    let on = if PLUGINS[i].name == "wintools" { wt_toggle_bundle() } else { !SELECTED[i].fetch_xor(true, Relaxed) };
    if on {
        if let Some(other) = exclusive_with(PLUGINS[i].name).and_then(|n| PLUGINS.iter().position(|p| p.name == n)) {
            if SELECTED[other].swap(false, Relaxed) && DRAGGED.get().is_some_and(|(_, dragged, _)| dragged == other) {
                DRAGGED.set(None);
            }
        }
    }
    let link = linked(PLUGINS[i].name, on).and_then(|(other, v)| Some((PLUGINS.iter().position(|p| p.name == other)?, v)));
    let (set, memory) = drag(DRAGGED.get(), i, link, |o| SELECTED[o].load(Relaxed));
    if let Some((o, v)) = set {
        SELECTED[o].store(v, Relaxed);
    }
    DRAGGED.set(memory);
    if current_preset() != Some(Preset::Ltsc) {
        LTSC_NOTE.set(false);
    }
}

pub(crate) unsafe fn click(hwnd: HWND, id: usize) {
    if let Some(i) = SETTINGS.get() {
        click_settings_panel(hwnd, i, id);
        return;
    }
    if id == ID_OK || id == ID_CANCEL {
        return close_dialog(hwnd, id == ID_OK);
    }
    if BUSY.load(Relaxed) {
        return;
    }
    let repaint = || InvalidateRect(hwnd, null(), 0);
    if id == ID_POP_BODY {
        return;
    }
    if id == ID_POP_CLOSE {
        INFO_OPEN.set(None);
        HOVER.set(None);
        repaint();
        return;
    }
    if id == ID_POP_SETTINGS {
        if let Some(i) = INFO_OPEN.take() {
            SETTINGS.set(Some(i));
            HOVER.set(None);
            repaint();
        }
        return;
    }
    match (PAGE.get(), id) {
        (_, ID_LANG) => { INFO_OPEN.set(None); open_lang_list(hwnd); HOVER.set(None); repaint(); }
        (_, ID_UPDATE) => { let _ = Command::new(winrust_common::launch::system_program("explorer.exe")).arg(format!("{}/latest", update::BASE)).spawn(); }
        (_, ID_SHORTCUTS) => { let _ = winrust_common::shortcuts::open_tool(None); }
        (0, ID_VIEW_DESK) => { VIEW_MODE.set(ViewMode::Desktop); INFO_OPEN.set(None); LIST_DRAG.set(None); HOVER.set(None); repaint(); }
        (0, ID_VIEW_LIST) => { VIEW_MODE.set(ViewMode::List); INFO_OPEN.set(None); list_view::clamp_scroll(0, UPD_ONLY.get()); HOVER.set(None); repaint(); }
        (0, i) if (ID_PRESET..ID_PRESET + Preset::ALL.len()).contains(&i) => {
            apply_preset(Preset::ALL[i - ID_PRESET]);
            repaint();
        }
        (0, ID_UPD_PAGE) => { open_update_page(); repaint(); }
        (0, ID_MAIN) if !UPD_ONLY.get() && diff() == (vec![], vec![]) && any_stale() => { open_update_page(); repaint(); }
        (0, ID_TRY) => {
            match env::current_exe().and_then(|e| Command::new(e).arg("try").spawn()) {
                Ok(_) => { ShowWindow(hwnd, SW_MINIMIZE); }
                Err(e) => *MSG.lock().unwrap() = (tf!("Ошибка: {e}", "Error: {e}", fa: "خطا: {e}", ar: "خطأ: {e}", ja: "エラー: {e}", pt: "Erro: {e}", zh: "错误：{e}", es: "Error: {e}", de: "Fehler: {e}", fr: "Erreur : {e}", tr: "Hata: {e}", tw: "錯誤：{e}", uk: "Помилка: {e}", pl: "Błąd: {e}"), false),
            }
            repaint();
        }
        (0, ID_ROLLBACK) => { INFO_OPEN.set(None); confirm_rollback(hwnd); }
        (0, ID_BACK) => { UPD_ONLY.set(false); INFO_OPEN.set(None); HOVER.set(None); repaint(); }
        (0, ID_WT_PILL) => { if let Some(wt) = wt_index() { INFO_OPEN.set(None); SETTINGS.set(Some(wt)); HOVER.set(None); repaint(); } }
        (0, i) if (ID_GEAR..ID_HELP).contains(&i) => { INFO_OPEN.set(None); SETTINGS.set(Some(i - ID_GEAR)); HOVER.set(None); repaint(); }
        (0, i) if (ID_HELP..ID_CHECK).contains(&i) => {
            let idx = i - ID_HELP;
            INFO_OPEN.set(if INFO_OPEN.get() == Some(idx) { None } else { Some(idx) });
            repaint();
        }
        (_, i) if (ID_LIST_EXPAND..ID_LIST_EXPAND + PLUGINS.len()).contains(&i) => {
            toggle_list_expand(i - ID_LIST_EXPAND);
            list_view::clamp_scroll(PAGE.get(), UPD_ONLY.get());
            repaint();
        }
        (0, i) if (ID_CHECK..ID_CHECK + PLUGINS.len()).contains(&i) && UPD_ONLY.get() => {
            let idx = i - ID_CHECK;
            if STALE[idx].load(Relaxed) {
                PICK[idx].fetch_xor(true, Relaxed);
            }
            repaint();
        }
        (0, ID_MAIN) if UPD_ONLY.get() => { INFO_OPEN.set(None); confirm_update(hwnd); }
        (0, i) if (ID_CHECK..ID_CHECK + PLUGINS.len()).contains(&i) => {
            INFO_OPEN.set(None);
            toggle_component(i - ID_CHECK);
            repaint();
        }
        (0, ID_MAIN) => { INFO_OPEN.set(None); confirm_apply(hwnd); }
        (3, ID_DEFAULT_APPS) => {
            let uri = winrust_common::settings::default_apps_uri("WinRust Notepad");
            let _ = Command::new(winrust_common::launch::system_program("explorer.exe")).arg(uri).spawn();
        }
        (3, ID_BACK) => { reset_selection(); MSG.lock().unwrap().0.clear(); PAGE.set(0); HOVER.set(None); repaint(); }
        (3, ID_MAIN) => { DestroyWindow(hwnd); }
        _ => {}
    }
}

fn scroll_list_by(hwnd: HWND, delta: i32) {
    LIST_SCROLL.set(LIST_SCROLL.get().saturating_add(delta));
    list_view::clamp_scroll(PAGE.get(), UPD_ONLY.get());
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_LBUTTONDOWN if VIEW_MODE.get() == ViewMode::List && SETTINGS.get().is_none() && DIALOG.with_borrow(|d| d.is_none()) => {
            let (x, y) = ((lp & 0xFFFF) as i16 as f32, ((lp >> 16) & 0xFFFF) as i16 as f32);
            let s = scale();
            let sb = list_scrollbar_box();
            if x >= sb[0] * s && x <= sb[2] * s && y >= sb[1] * s && y <= sb[3] * s {
                let bar = list_view::list_bar(PAGE.get(), UPD_ONLY.get(), s);
                match bar.press(LIST_SCROLL.get(), y as i32) {
                    Some(Press::Grab(off)) => { LIST_DRAG.set(Some(off)); SetCapture(hwnd); InvalidateRect(hwnd, null(), 0); }
                    Some(Press::Page(next)) => { LIST_SCROLL.set(next); InvalidateRect(hwnd, null(), 0); }
                    None => {}
                }
            }
        }
        WM_MOUSEMOVE => {
            if let Some(grab) = LIST_DRAG.get() {
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let bar = list_view::list_bar(PAGE.get(), UPD_ONLY.get(), scale());
                LIST_SCROLL.set(bar.drag(grab, y));
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            let h = hit(hwnd, lp);
            if h != HOVER.get() {
                HOVER.set(h);
                InvalidateRect(hwnd, null(), 0);
            }
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(null_mut(), if HOVER.get().is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_MOUSELEAVE => { HOVER.set(None); InvalidateRect(hwnd, null(), 0); }
        WM_MOUSEWHEEL if VIEW_MODE.get() == ViewMode::List && SETTINGS.get().is_none() && DIALOG.with_borrow(|d| d.is_none()) => {
            let delta = ((wp >> 16) as i16) as i32;
            scroll_list_by(hwnd, -delta * 48 / 120);
        }
        WM_LBUTTONUP => {
            if LIST_DRAG.take().is_some() {
                ReleaseCapture();
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if let Some(i) = hit(hwnd, lp) {
                click(hwnd, i);
            } else if SETTINGS.get().is_some() {
                close_settings_if_outside(hwnd, lp);
            } else if INFO_OPEN.take().is_some() {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_KEYDOWN if SETTINGS.get().is_some() && wp as u16 == VK_ESCAPE => { SETTINGS.set(None); InvalidateRect(hwnd, null(), 0); }
        WM_KEYDOWN if INFO_OPEN.get().is_some() && wp as u16 == VK_ESCAPE => { INFO_OPEN.set(None); InvalidateRect(hwnd, null(), 0); }
        WM_KEYDOWN if DIALOG.with_borrow(|d| d.is_some()) => match wp as u16 {
            VK_ESCAPE => close_dialog(hwnd, false),
            VK_RETURN if DIALOG.with_borrow(|d| d.as_ref().is_some_and(|d| !d.danger)) => close_dialog(hwnd, true),
            _ => {}
        },
        WM_KEYDOWN if VIEW_MODE.get() == ViewMode::List && SETTINGS.get().is_none() && DIALOG.with_borrow(|d| d.is_none()) => match wp as u16 {
            VK_DOWN => scroll_list_by(hwnd, 48),
            VK_UP => scroll_list_by(hwnd, -48),
            VK_NEXT => scroll_list_by(hwnd, 260),
            VK_PRIOR => scroll_list_by(hwnd, -260),
            VK_HOME => { LIST_SCROLL.set(0); InvalidateRect(hwnd, null(), 0); }
            VK_END => scroll_list_by(hwnd, i32::MAX / 2),
            _ => {}
        },
        WM_LANG_DONE => lang_changed(hwnd, wp != 0),
        WM_DONE => finished(hwnd),
        WM_TIMER if wp == 1 => { InvalidateRect(hwnd, null(), 0); }
        WM_CLOSE if BUSY.load(Relaxed) => {}
        WM_DESTROY => {
            LANG_OPEN.with(|o| if let Some(h) = o.take() { DestroyWindow(h); });
            PostQuitMessage(0)
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod rtl_tests {
    use super::logical_x;

    #[test]
    fn client_pixels_and_captured_pointer_positions_round_trip() {
        for w in [1010.0, 1263.0, 2020.0] {
            for x in [-1.0, 0.0, 12.0, w - 1.0, w] {
                assert_eq!(logical_x(x, w, false), x);
                assert_eq!(logical_x(logical_x(x, w, true), w, true), x);
            }
            assert_eq!(logical_x(0.0, w, true), w - 1.0);
        }
    }
}
