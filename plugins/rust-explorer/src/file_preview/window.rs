use super::*;
use super::paint::{body_area, close_button, page_button};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TRACKMOUSEEVENT, TrackMouseEvent, TME_LEAVE, VK_CONTROL, VK_ESCAPE};

const GRIP: i32 = 4;
const RESIZE_TIMER: usize = 8;
thread_local! {
    static PENDING: Cell<Option<i32>> = const { Cell::new(None) };
    static WHEEL: Cell<i32> = const { Cell::new(0) };
}

pub(super) fn clear_brush() {
    let brush = BRUSH.replace(0);
    if brush != 0 { unsafe { DeleteObject(brush as HGDIOBJ); } }
}

unsafe fn bounds(h: HWND) -> RECT {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    r
}

unsafe fn place_text(h: HWND) {
    let r = body_area(bounds(h));
    MoveWindow(edit(), r.left + sc(10), r.top + sc(9), (r.right - r.left - sc(16)).max(0), (r.bottom - r.top - sc(18)).max(0), 1);
}

pub(super) unsafe fn show_text(h: HWND, value: &str) {
    place_text(h);
    SetWindowTextW(edit(), w(value).as_ptr());
    SendMessageW(edit(), EM_SETSEL, 0, 0);
    SendMessageW(edit(), EM_SCROLLCARET, 0, 0);
    ShowWindow(edit(), SW_SHOWNOACTIVATE);
}

/// Only the UI thread touches controls. A result from a previous file or PDF page is never installed.
unsafe fn completed(h: HWND) {
    let Some((seq, mut body)) = RESULT.lock().ok().and_then(|mut slot| slot.take()) else { return; };
    if seq != SEQ.load(Ordering::Relaxed) || !enabled() || visible_width() == 0 { return; }
    if let Content::Text(data) = &mut body {
        if data.body.is_empty() {
            body = Content::Message(t!("Пустой файл", "Empty file", ar: "ملف فارغ", de: "Leere Datei", ja: "空のファイル", pt: "Arquivo vazio", zh: "空文件", cs: "Prázdný soubor", es: "Archivo vacío", fr: "Fichier vide", tr: "Boş dosya", tw: "空白檔案", ko: "빈 파일", uk: "Порожній файл"));
        } else {
            show_text(h, &data.body);
        }
    }
    if let Content::Media { path, video } = &body { media::start(h, path.clone(), *video); }
    let is_web = matches!(body, Content::Web(_));
    let is_office = matches!(body, Content::Office(_));
    BODY.set(body);
    if is_office { office::show(h); }
    if is_web { web::present(h, false); }
    WHEEL.set(0);
    InvalidateRect(h, ptr::null(), 0);
}

fn action_at(r: RECT, x: i32, y: i32) -> i32 {
    if r.right > 0 && (0..sc(6)).contains(&x) { return GRIP; }
    if ui::inside(&close_button(r), x, y) { return 1; }
    let player = media::hit(body_area(r), x, y);
    if player != 0 { return player; }
    BODY.with_borrow(|body| {
        if ui::inside(&paint::source_button(r), x, y) {
            if matches!(body, Content::Web(_)) { return 5; }
            if matches!(body, Content::Office(doc) if doc.fallback.is_some()) { return 6; }
        }
        if let Content::Pdf(_, count) = body {
            if PAGE.get() > 0 && ui::inside(&page_button(r, false), x, y) { return 2; }
            if PAGE.get() + 1 < *count && ui::inside(&page_button(r, true), x, y) { return 3; }
        }
        0
    })
}

unsafe fn move_by(h: HWND, amount: i32) {
    if amount == 0 { return; }
    let viewport = body_area(bounds(h));
    let pages = BODY.with_borrow(|body| match body {
        Content::Pdf(_, n) => *n,
        Content::Directory(list) => {
            folder::scroll(h, list, viewport, amount);
            0
        }
        Content::Archive(rows, _) => {
            let max = (rows.len() as i32 - paint::visible_rows(viewport)).max(0);
            SCROLL.set(SCROLL.get().saturating_add(amount).clamp(0, max));
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        _ => 0
    });
    if pages > 0 {
        let n = PAGE.get().saturating_add_signed(amount.signum()).min(pages - 1);
        if PAGE.replace(n) != n { request(h); }
    }
}

unsafe fn dragged(h: HWND, start: i32, width: i32) -> i32 {
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    let nav = ui::nav_window() as HWND;
    let avail = bounds(GetParent(h)).right - bounds(nav).right - ui::list_margin();
    let px = fit(avail, width + start - p.x);
    if px == 0 { return WIDTH.get(); }
    ((px as f32 / ui::scale()).round() as i32).clamp(MIN, MAX)
}

unsafe fn end_drag(h: HWND) {
    if let Some((start, width)) = DRAG.take() {
        KillTimer(h, RESIZE_TIMER);
        PENDING.set(None);
        WIDTH.set(dragged(h, start, width));
        ui::relayout_pane(h);
        InvalidateRect(GetParent(h), ptr::null(), 0);
        save("preview-width", &WIDTH.get().to_string());
        if GetCapture() == h { ReleaseCapture(); }
    }
}

unsafe fn pane_key(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> bool {
    if m == WM_KEYDOWN && wp == VK_ESCAPE as usize {
        SetFocus(ST.with_borrow(|s| s.list));
        return true;
    }
    if matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) && wp == 0x50 {
        let mods = winrust_common::shortcuts::current_mods();
        if crate::handlers::pane_key(wp as u32, mods) {
            if lp & (1 << 30) == 0 {
                if mods == winrust_common::shortcuts::MOD_ALT { toggle(GetParent(h)); }
                else { details::toggle(GetParent(h)); }
            }
            return true;
        }
    }
    false
}

pub(super) unsafe extern "system" fn text_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if pane_key(GetParent(h), m, wp, lp) { return 0; }
    if m == WM_KEYDOWN && wp == 0x41 && GetKeyState(VK_CONTROL as i32) < 0 {
        SendMessageW(h, EM_SETSEL, 0, -1);
        return 0;
    }
    DefSubclassProc(h, m, wp, lp)
}

pub(super) unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    if matches!(m, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_MOUSEMOVE | WM_KEYDOWN)
        && media::input(h, body_area(bounds(h)), m, wp, x, y) { return 0; }
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => paint::paint(h),
        WM_SIZE => {
            if !edit().is_null() { place_text(h); }
            web::resize(h);
            office::resize(h);
            refresh();
            InvalidateRect(h, ptr::null(), 0);
        }
        WM_TIMER if wp == media::TICK => media::tick(h),
        WM_TIMER if wp == TIMER => {
            KillTimer(h, TIMER);
            QUEUED.set(false);
            update(h);
        }
        WM_TIMER if wp == RESIZE_TIMER => {
            if let Some(dip) = PENDING.take() && WIDTH.replace(dip) != dip { ui::relayout_pane(h); }
        }
        office::DONE => office::ready(h, wp as u64, lp != 0),
        WM_TIMER if wp == office::LIMIT => office::fallback(h),
        WM_PREVIEW => completed(h),
        web::WEB_READY if enabled() && !web::source() => web::present(h, wp == 0),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let dc = wp as HDC;
            SetTextColor(dc, pal().text);
            SetBkColor(dc, paint::surface());
            if BRUSH.get() == 0 { BRUSH.set(CreateSolidBrush(paint::surface()) as isize); }
            return BRUSH.get();
        }
        WM_MOUSEWHEEL => {
            let delta = WHEEL.get() + (wp >> 16) as i16 as i32;
            WHEEL.set(delta % 120);
            let steps = -(delta / 120) * 3;
            if IsWindowVisible(edit()) != 0 { return SendMessageW(edit(), EM_LINESCROLL, 0, steps as isize); }
            move_by(h, steps);
        }
        WM_MOUSEMOVE => {
            if let Some((start, width)) = DRAG.get() {
                PENDING.set(Some(dragged(h, start, width)));
            } else {
                let hot = action_at(bounds(h), x, y);
                if HOT.replace(hot) != hot { InvalidateRect(h, ptr::null(), 0); }
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
        }
        0x02A3 => {
            if HOT.replace(0) != 0 { InvalidateRect(h, ptr::null(), 0); }
        }
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            let action = action_at(bounds(h), pt.x, pt.y);
            let cursor = if dragging() || action == GRIP { IDC_SIZEWE } else if action != 0 { IDC_HAND } else { IDC_ARROW };
            SetCursor(LoadCursorW(ptr::null_mut(), cursor));
            return 1;
        }
        WM_LBUTTONDBLCLK => folder::reveal(h, body_area(bounds(h)), x, y),
        WM_LBUTTONDOWN => {
            let r = bounds(h);
            match action_at(r, x, y) {
                GRIP => {
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    DRAG.set(Some((pt.x, r.right)));
                    SetTimer(h, RESIZE_TIMER, 12, None);
                    SetCapture(h);
                }
                1 => toggle(GetParent(h)),
                2 => move_by(h, -1),
                3 => move_by(h, 1),
                5 => web::present(h, !web::source()),
                6 => office::toggle(h),
                _ => { SetFocus(h); }
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => end_drag(h),
        WM_KEYDOWN | WM_SYSKEYDOWN if pane_key(h, m, wp, lp) => {}
        WM_KEYDOWN => match wp {
            0x25 | 0x26 => move_by(h, -1),
            0x27 | 0x28 => move_by(h, 1),
            0x21 => move_by(h, -paint::visible_rows(body_area(bounds(h)))),
            0x22 => move_by(h, paint::visible_rows(body_area(bounds(h)))),
            _ => return DefWindowProcW(h, m, wp, lp),
        },
        WM_DESTROY => {
            SEQ.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut slot) = RESULT.lock() { slot.take(); }
            BODY.set(Content::Message(""));
            media::shutdown(h);
            office::hide(h);
            web::close();
            clear_brush();
            EDIT.set(0);
            WND.set(0);
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_left_edge_resizes_the_right_preview() {
        for dpi in [96, 144, 168, 192] {
            ui::set_dpi(dpi);
            let area = rc(0, 0, sc(280), sc(470));
            assert_eq!(action_at(area, sc(2), sc(80)), GRIP);
            assert_eq!(action_at(area, area.right - sc(2), sc(80)), 0);
            assert_eq!(action_at(area, area.right - sc(25), sc(20)), 1);
        }
        ui::set_dpi(96);
    }
}
