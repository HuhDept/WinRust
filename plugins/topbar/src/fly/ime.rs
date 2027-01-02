//! Shared text-editing and inline IME/TSF glue for owner-drawn flyout inputs
//! (Start search, Calendar reminder, Wi-Fi password, and pin-group rename).
//! Unconfirmed IME preedit stays inside each field's `TextField` and out of
//! `QUERY`/`REM_TEXT`/`PASS` until committed so Escape cancels without side effects.

use super::*;
use super::draw::fill_selection;
use std::thread::LocalKey;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{GetDoubleClickTime, VK_A, VK_BACK, VK_C, VK_CONTROL, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_MENU, VK_RIGHT, VK_SHIFT, VK_V, VK_X, VK_Z},
    WindowsAndMessaging::{GetSystemMetrics, SM_CXDOUBLECLK, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_REQUEST, WM_IME_SETCONTEXT, WM_IME_STARTCOMPOSITION},
};
use winrust_common::{text_field::TextField, text_ime::{self, ImeAnchor}};

pub(super) const REM_LIMIT: usize = 80;
pub(super) const PASS_LIMIT: usize = 256;
pub(super) const GROUP_RENAME_LIMIT: usize = 40;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum KeyAction { Unhandled, Moved, Changed }

thread_local! {
    static QUERY_FIELD: RefCell<TextField> = RefCell::new(TextField::default());
    static REM_FIELD: RefCell<TextField> = RefCell::new(TextField::default());
    static PASS_FIELD: RefCell<TextField> = RefCell::new(TextField::default());
    static QUERY_STOPS: RefCell<Vec<(usize, i32)>> = const { RefCell::new(Vec::new()) };
    static QUERY_MOUSE_DRAG: Cell<bool> = const { Cell::new(false) };
    static QUERY_LAST_CLICK: Cell<Option<(Instant, i32)>> = const { Cell::new(None) };
    static ANCHOR: Cell<Option<ImeAnchor>> = const { Cell::new(None) };
}

pub(super) fn ctrl_down() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 }
}

pub(super) fn shift_down() -> bool {
    unsafe { GetKeyState(VK_SHIFT as i32) < 0 }
}

pub(super) fn is_edit_nav_key(vk: u16) -> bool {
    matches!(vk, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE | VK_BACK)
}

pub(super) fn is_ctrl_edit_key(vk: u16) -> bool {
    matches!(vk, VK_A | VK_C | VK_X | VK_V | VK_Z)
}

pub(super) fn sanitize_single_line(text: &str) -> String { text.replace("\r\n", "\n") }
pub(super) fn sanitize_password(text: &str) -> String { text.chars().filter(|c| !c.is_control()).collect() }
pub(super) fn sanitize_group_name(text: &str) -> String {
    text.replace("\r\n", "\n").chars().filter(|&c| !c.is_control() && !matches!(c, '[' | ']')).collect()
}

fn sync_field(field: &mut TextField, external: &str) {
    if field.preedit_span().is_none() && field.text != external {
        *field = TextField::from_parts(external.to_string(), None);
    }
}

pub(super) fn field_key(
    field: &mut TextField,
    vk: u16,
    ctrl: bool,
    shift: bool,
    limit: usize,
    pasted: Option<&str>,
    write_clip: impl FnOnce(&str) -> bool,
) -> KeyAction {
    match vk {
        VK_LEFT => { field.move_left(ctrl, shift); KeyAction::Moved }
        VK_RIGHT => { field.move_right(ctrl, shift); KeyAction::Moved }
        VK_HOME => { field.move_home(shift); KeyAction::Moved }
        VK_END => { field.move_end(shift); KeyAction::Moved }
        VK_BACK => if field.delete_back(ctrl, limit) { KeyAction::Changed } else { KeyAction::Moved },
        VK_DELETE => if field.delete_forward(ctrl, limit) { KeyAction::Changed } else { KeyAction::Moved },
        VK_A if ctrl => { field.select_all(); KeyAction::Moved }
        VK_C if ctrl => { field.copy_with(false, write_clip); KeyAction::Moved }
        VK_X if ctrl => if field.copy_with(true, write_clip) { KeyAction::Changed } else { KeyAction::Moved },
        VK_V if ctrl => if pasted.is_some_and(|p| field.paste(p, false, limit)) { KeyAction::Changed } else { KeyAction::Moved },
        VK_Z if ctrl => if field.undo() { KeyAction::Changed } else { KeyAction::Moved },
        _ => KeyAction::Unhandled,
    }
}

fn sync_key(
    cell: &'static LocalKey<RefCell<TextField>>,
    cur: &str,
    vk: u16,
    ctrl: bool,
    shift: bool,
    limit: usize,
    pasted: Option<&str>,
    write_clip: impl FnOnce(&str) -> bool,
) -> (KeyAction, Option<String>) {
    let copy_txt = (ctrl && matches!(vk, VK_C | VK_X))
        .then(|| cell.with_borrow_mut(|f| { sync_field(f, cur); f.selected_text().to_string() }))
        .filter(|s| !s.is_empty());
    let copied = copy_txt.as_deref().is_some_and(write_clip);
    cell.with_borrow_mut(|f| {
        sync_field(f, cur);
        let action = field_key(f, vk, ctrl, shift, limit, pasted, |_| copied);
        (action, (action == KeyAction::Changed).then(|| f.text.clone()))
    })
}

fn sync_char(cell: &'static LocalKey<RefCell<TextField>>, cur: &str, unit: u16, limit: usize) -> Option<String> {
    cell.with_borrow_mut(|f| {
        sync_field(f, cur);
        f.push_utf16(unit, limit).then(|| f.text.clone())
    })
}

pub(super) fn reset() {
    ANCHOR.set(None);
    reset_query_caret();
    reset_rem_field();
    reset_pass_field();
}

pub(super) fn reset_query_caret() {
    QUERY_FIELD.with_borrow_mut(|f| {
        f.cancel_preedit();
        *f = TextField::from_parts(QUERY.with_borrow(Clone::clone), None);
    });
    QUERY_MOUSE_DRAG.set(false);
    QUERY_LAST_CLICK.set(None);
    QUERY_STOPS.with_borrow_mut(Vec::clear);
}

pub(super) fn reset_rem_field() {
    REM_FIELD.with_borrow_mut(|f| *f = TextField::from_parts(REM_TEXT.with_borrow(Clone::clone), None));
}

pub(super) fn reset_pass_field() {
    let cur = PASS.with_borrow(|p| p.as_ref().map(|(_, s, _)| s.clone()).unwrap_or_default());
    PASS_FIELD.with_borrow_mut(|f| *f = TextField::from_parts(cur, None));
}

pub(super) unsafe fn set_anchor(hw: HWND, anchor: ImeAnchor) {
    if ANCHOR.replace(Some(anchor)) != Some(anchor) {
        text_ime::sync_system_caret(hw, anchor);
        text_ime::set_window_pos(hw, anchor);
    }
}

pub(super) fn composing() -> bool {
    match FLY.get() {
        Some(Kind::Cal) => REM_FIELD.with_borrow(|f| f.preedit_span().is_some()),
        Some(Kind::Wifi) => PASS_FIELD.with_borrow(|f| f.preedit_span().is_some()),
        Some(Kind::Start) if GROUP_RENAME.with_borrow(|r| r.is_some()) => {
            GROUP_RENAME.with_borrow(|r| r.as_ref().is_some_and(|r| r.field.preedit_span().is_some()))
        }
        _ => QUERY_FIELD.with_borrow(|f| f.preedit_span().is_some()),
    }
}

// ---------- Start search mouse ----------

pub(super) fn mouse_down(x: i32) {
    let i = QUERY_STOPS.with_borrow(|stops| TextField::nearest_boundary(stops, x).unwrap_or(0));
    let q = QUERY.with_borrow(Clone::clone);
    QUERY_FIELD.with_borrow_mut(|f| {
        sync_field(f, &q);
        f.set_position(i, false);
        let (dbl_ms, slop) = unsafe { (GetDoubleClickTime() as u64, (GetSystemMetrics(SM_CXDOUBLECLK) / 2).max(2)) };
        let now = Instant::now();
        if QUERY_LAST_CLICK.get().is_some_and(|(t, lx)| now.duration_since(t) <= Duration::from_millis(dbl_ms) && (x - lx).abs() <= slop) {
            f.select_word();
            QUERY_LAST_CLICK.set(None);
        } else {
            QUERY_LAST_CLICK.set(Some((now, x)));
        }
    });
    QUERY_MOUSE_DRAG.set(true);
}

pub(super) fn mouse_move(x: i32) {
    if !QUERY_MOUSE_DRAG.get() { return; }
    let i = QUERY_STOPS.with_borrow(|stops| TextField::nearest_boundary(stops, x).unwrap_or(0));
    QUERY_FIELD.with_borrow_mut(|f| f.set_position(i, true));
}

pub(super) fn mouse_up() { QUERY_MOUSE_DRAG.set(false); }
pub(super) fn mouse_dragging() -> bool { QUERY_MOUSE_DRAG.get() }

// ---------- Keyboard dispatch per field ----------

pub(super) unsafe fn query_key(hw: HWND, vk: u16, ctrl: bool, shift: bool) -> KeyAction {
    let pasted = if ctrl && vk == VK_V {
        let mut clip = None;
        for _ in 0..3 {
            clip = crate::hist::get_text_capped(hw, 256);
            if clip.is_some() { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        clip.map(|s| sanitize_single_line(&s))
    } else { None };
    let q = QUERY.with_borrow(Clone::clone);
    let (action, next) = sync_key(&QUERY_FIELD, &q, vk, ctrl, shift, usize::MAX, pasted.as_deref(), |s| crate::hist::set_text(hw, s));
    if let Some(next) = next { QUERY.set(next); }
    action
}

pub(super) fn query_char(unit: u16) -> bool {
    let q = QUERY.with_borrow(Clone::clone);
    sync_char(&QUERY_FIELD, &q, unit, usize::MAX).map(|next| QUERY.set(next)).is_some()
}

pub(super) unsafe fn rem_key(hw: HWND, vk: u16, ctrl: bool, shift: bool) -> KeyAction {
    let pasted = (ctrl && vk == VK_V).then(|| crate::hist::get_text_capped(hw, REM_LIMIT)).flatten().map(|s| sanitize_single_line(&s));
    let t = REM_TEXT.with_borrow(Clone::clone);
    let (action, next) = sync_key(&REM_FIELD, &t, vk, ctrl, shift, REM_LIMIT, pasted.as_deref(), |s| crate::hist::set_text(hw, s));
    if let Some(next) = next { REM_TEXT.set(next); }
    action
}

pub(super) fn rem_char(unit: u16) -> bool {
    let t = REM_TEXT.with_borrow(Clone::clone);
    sync_char(&REM_FIELD, &t, unit, REM_LIMIT).map(|next| REM_TEXT.set(next)).is_some()
}

pub(super) fn pass_key_with(
    pass: &RefCell<Option<(usize, String, windows_sys::core::GUID)>>,
    vk: u16,
    ctrl: bool,
    shift: bool,
    read_clip: impl FnOnce() -> Option<String>,
    write_clip: impl FnOnce(&str) -> bool,
) -> KeyAction {
    let pasted = (ctrl && vk == VK_V).then(read_clip).flatten().map(|s| sanitize_password(&s));
    let Some(cur) = pass.borrow().as_ref().map(|(_, s, _)| s.clone()) else { return KeyAction::Unhandled };
    let (action, next) = sync_key(&PASS_FIELD, &cur, vk, ctrl, shift, PASS_LIMIT, pasted.as_deref(), write_clip);
    if let Some(next) = next && let Some(p) = pass.borrow_mut().as_mut() { p.1 = next; }
    action
}

pub(super) fn pass_char_with(pass: &RefCell<Option<(usize, String, windows_sys::core::GUID)>>, unit: u16) -> bool {
    let Some(cur) = pass.borrow().as_ref().map(|(_, s, _)| s.clone()) else { return false };
    let Some(next) = sync_char(&PASS_FIELD, &cur, unit, PASS_LIMIT) else { return false };
    if let Some(p) = pass.borrow_mut().as_mut() { p.1 = next; true } else { false }
}

// ---------- IME / TSF messages ----------

fn commit_and_preedit(field: &mut TextField, result: &str, preedit: &str, caret_utf16: usize, limit: usize) -> Option<String> {
    field.cancel_preedit();
    let committed = (!result.is_empty() && field.replace(field.range(), result, limit)).then(|| field.text.clone());
    if !preedit.is_empty() { field.compose("", preedit, caret_utf16, limit); }
    committed
}

fn compose_active(result: &str, preedit: &str, caret_utf16: usize) -> bool {
    match FLY.get() {
        Some(Kind::Cal) => {
            let t = REM_TEXT.with_borrow(Clone::clone);
            let next = REM_FIELD.with_borrow_mut(|f| { sync_field(f, &t); commit_and_preedit(f, result, preedit, caret_utf16, REM_LIMIT) });
            next.map(|s| { REM_PAST.set(false); REM_TEXT.set(s); }).is_some()
        }
        Some(Kind::Wifi) => {
            let Some(cur) = PASS.with_borrow(|p| p.as_ref().map(|(_, s, _)| s.clone())) else { return false };
            let next = PASS_FIELD.with_borrow_mut(|f| { sync_field(f, &cur); commit_and_preedit(f, result, preedit, caret_utf16, PASS_LIMIT) });
            next.map(|s| PASS.with_borrow_mut(|p| if let Some(p) = p.as_mut() { p.1 = s; })).is_some()
        }
        Some(Kind::Start) if GROUP_RENAME.with_borrow(|r| r.is_some()) => {
            let (rc, pc) = (sanitize_group_name(result), sanitize_group_name(preedit));
            GROUP_RENAME.with_borrow_mut(|s| s.as_mut().is_some_and(|r| commit_and_preedit(&mut r.field, &rc, &pc, caret_utf16, GROUP_RENAME_LIMIT).is_some()))
        }
        _ => {
            let q = QUERY.with_borrow(Clone::clone);
            let next = QUERY_FIELD.with_borrow_mut(|f| { sync_field(f, &q); commit_and_preedit(f, result, preedit, caret_utf16, usize::MAX) });
            next.map(|s| QUERY.set(s)).is_some()
        }
    }
}

fn cancel_active_preedit() {
    match FLY.get() {
        Some(Kind::Cal) => REM_FIELD.with_borrow_mut(|f| { f.cancel_preedit(); }),
        Some(Kind::Wifi) => PASS_FIELD.with_borrow_mut(|f| { f.cancel_preedit(); }),
        Some(Kind::Start) if GROUP_RENAME.with_borrow(|r| r.is_some()) => {
            GROUP_RENAME.with_borrow_mut(|s| { if let Some(r) = s.as_mut() { r.field.cancel_preedit(); } });
        }
        _ => QUERY_FIELD.with_borrow_mut(|f| { f.cancel_preedit(); }),
    }
}

pub(super) unsafe fn message(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let mut bar_changed = false;
    match msg {
        WM_SETFOCUS => {
            CreateCaret(hw, null_mut(), 1, sc(if FLY.get() == Some(Kind::Cal) { 16 } else if crate::start_mac() { 24 } else { 20 }));
            if let Some(a) = ANCHOR.get() { text_ime::sync_system_caret(hw, a); text_ime::set_window_pos(hw, a); }
            return None;
        }
        WM_KILLFOCUS => {
            DestroyCaret();
            cancel_active_preedit();
            ANCHOR.set(None);
            QUERY_MOUSE_DRAG.set(false);
            return None;
        }
        WM_IME_SETCONTEXT => return Some(DefWindowProcW(hw, msg, wp, text_ime::mask_composition_ui(lp))),
        WM_IME_REQUEST => {
            let r = text_ime::handle_ime_request(ANCHOR.get(), wp, lp);
            return (r != 0).then_some(r);
        }
        WM_IME_STARTCOMPOSITION => {
            cancel_active_preedit();
            if let Some(a) = ANCHOR.get() { text_ime::sync_system_caret(hw, a); text_ime::set_window_pos(hw, a); }
        }
        WM_IME_COMPOSITION => {
            let comp = text_ime::read_composition(hw, lp as u32)?;
            let committed = compose_active(&comp.result, &comp.preedit, comp.caret_utf16);
            if committed && FLY.get() == Some(Kind::Start) && GROUP_RENAME.with_borrow(|r| r.is_none()) {
                query_changed(hw);
                bar_changed = true;
            }
        }
        WM_IME_ENDCOMPOSITION => cancel_active_preedit(),
        _ => return None,
    }
    if FLY.get() == Some(Kind::Start) {
        wnd_key::repaint_start(hw, bar_changed);
    } else {
        InvalidateRect(hw, null(), 0);
        if bar_changed && crate::search_slots() > 1 { repaint_bar(); }
    }
    Some(0)
}

// ---------- Painting ----------

pub(super) unsafe fn paint(dc: HDC, text: &str, field_rc: RECT) -> bool {
    let is_cal = FLY.get() == Some(Kind::Cal);
    let visible = if FLY.get() == Some(Kind::Start) { search_caret::paint(field_rc) } else { CARET_ON.get() };
    if is_cal {
        REM_FIELD.with_borrow_mut(|f| { sync_field(f, text); paint_field(dc, f, field_rc, cal_rtl(), false, visible, None) })
    } else {
        QUERY_FIELD.with_borrow_mut(|f| {
            sync_field(f, text);
            QUERY_STOPS.with_borrow_mut(|stops| paint_field(dc, f, field_rc, false, false, visible, Some(stops)))
        })
    }
}

pub(super) unsafe fn paint_password(dc: HDC, pass: &str, field_rc: RECT) -> bool {
    let visible = (now_ms() / 530).is_multiple_of(2);
    PASS_FIELD.with_borrow_mut(|f| { sync_field(f, pass); paint_field(dc, f, field_rc, false, true, visible, None) })
}

unsafe fn paint_field(
    dc: HDC,
    field: &TextField,
    rect: RECT,
    rtl: bool,
    masked: bool,
    visible: bool,
    stops_out: Option<&mut Vec<(usize, i32)>>,
) -> bool {
    let dots = masked.then(|| "•".repeat(field.text.chars().count()));
    let display: &str = dots.as_deref().unwrap_or(&field.text);
    let map_b = |b: usize| if masked { field.text[..b.min(field.text.len())].chars().count() * "•".len() } else { b.min(display.len()) };
    let caret_b = map_b(field.caret);
    let preedit = field.preedit_span().map(|r| map_b(r.start)..map_b(r.end));
    let sel = (preedit.is_none() && field.has_selection()).then(|| { let r = field.range(); map_b(r.start)..map_b(r.end) });

    let measure = |s: &str| winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0;
    let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | if rtl { DT_RTLREADING | DT_RIGHT } else { 0 };
    let total_w = if display.is_empty() { 0 } else { measure(display) };
    let span = if rtl { total_w.max(rect.right - rect.left) } else { 0 };
    let at_b = |b: usize| -> i32 {
        if rtl { winrust_common::dwrite::caret_x_in(dc, display, display[..b].encode_utf16().count(), span, flags).unwrap_or(span) }
        else if b == 0 { 0 } else { measure(&display[..b]) }
    };
    let caret_px = at_b(caret_b);
    let x = if rtl { (rect.right - span).max(rect.left + sc(2) - caret_px) } else { rect.left.min(rect.right - caret_px - sc(2)) };

    if !display.is_empty() {
        let saved = SaveDC(dc);
        IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
        let rc = RECT { left: x, right: if rtl { x + span } else { rect.right }, ..rect };
        if let Some(s) = sel.as_ref() {
            let (a, b) = (x + at_b(s.start), x + at_b(s.end));
            fill_selection(dc, RECT { left: a.min(b), top: rect.top + sc(4), right: a.max(b), bottom: rect.bottom - sc(4) }, rect);
        }
        winrust_common::dwrite::draw_text_clipped(dc, display, rc, rect, pal().text, flags);
        if let Some(p) = preedit.as_ref() {
            let y = rect.bottom - sc(8);
            let (a, b) = (x + at_b(p.start), x + at_b(p.end));
            fill(dc, RECT { left: a.min(b).max(rect.left), top: y, right: a.max(b).min(rect.right), bottom: y + 1 }, pal().accent, 0);
        }
        RestoreDC(dc, saved);
    }

    let cx = x + caret_px + if rtl { -sc(2) } else { sc(1) };
    let (top, bottom) = if masked { (rect.top + sc(10), rect.bottom - sc(10)) } else { (rect.top + sc(8), rect.bottom - sc(8)) };
    let cw = if masked || crate::start_mac() { sc(2).max(1) } else { sc(1).max(1) };
    if visible { fill(dc, RECT { left: cx, top, right: cx + cw, bottom }, pal().accent, 0); }
    set_anchor(FH.get(), ImeAnchor::exclude(cx, top, bottom));

    if let Some(stops) = stops_out && preedit.is_none() {
        if let Some(full) = winrust_common::dwrite::caret_stops(dc, display, DT_SINGLELINE | DT_NOPREFIX) {
            *stops = full.into_iter().map(|(i, px)| (i, x + px)).collect();
        } else {
            stops.clear();
            for (i, _) in display.char_indices() { stops.push((i, x + at_b(i))); }
            stops.push((display.len(), x + total_w));
        }
    }
    !display.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_start(vk: u16, ctrl: bool, shift: bool, pasted: Option<&str>) -> KeyAction {
        let q = QUERY.with_borrow(Clone::clone);
        let (action, next) = QUERY_FIELD.with_borrow_mut(|f| {
            sync_field(f, &q);
            let p = pasted.map(sanitize_single_line);
            let a = field_key(f, vk, ctrl, shift, usize::MAX, p.as_deref(), |_| true);
            (a, (a == KeyAction::Changed).then(|| f.text.clone()))
        });
        if let Some(next) = next { QUERY.set(next); }
        action
    }

    #[test]
    fn shift_selects_and_collapses_at_unicode_boundaries() {
        FLY.set(Some(Kind::Start));
        QUERY.set("A\u{4e2d}\u{1f600}Z".into());
        reset();
        assert_eq!(key_start(VK_LEFT, false, true, None), KeyAction::Moved);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 8..9);
        assert_eq!(key_start(VK_LEFT, false, true, None), KeyAction::Moved);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 4..9);
        assert_eq!(key_start(VK_RIGHT, false, true, None), KeyAction::Moved);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 8..9);
        assert_eq!(key_start(VK_RIGHT, false, true, None), KeyAction::Moved);
        assert!(!QUERY_FIELD.with_borrow(TextField::has_selection));
        key_start(VK_LEFT, false, true, None);
        key_start(VK_LEFT, false, true, None);
        key_start(VK_LEFT, false, false, None);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.caret), 4);
        assert!(!QUERY_FIELD.with_borrow(TextField::has_selection));
        key_start(VK_HOME, false, true, None);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 0..4);
        key_start(VK_RIGHT, false, false, None);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.caret), 4);
        key_start(VK_END, false, true, None);
        assert_eq!(key_start(VK_DELETE, false, false, None), KeyAction::Changed);
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{4e2d}");
        // Ctrl+Z restores deleted suffix
        assert_eq!(key_start(VK_Z, true, false, None), KeyAction::Changed);
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{4e2d}\u{1f600}Z");
        FLY.set(None);
    }

    #[test]
    fn selection_replacement_handles_typing_paste_and_ime() {
        FLY.set(Some(Kind::Start));
        QUERY.set("A\u{4e2d}\u{1f600}Z".into());
        reset();
        key_start(VK_LEFT, false, false, None);
        key_start(VK_LEFT, false, true, None);
        key_start(VK_LEFT, false, true, None);
        assert!(query_char('x' as u16));
        assert_eq!(QUERY.with_borrow(Clone::clone), "AxZ");
        key_start(VK_LEFT, false, true, None);
        assert_eq!(key_start(VK_V, true, false, Some("new")), KeyAction::Changed);
        assert_eq!(QUERY.with_borrow(Clone::clone), "AnewZ");
        key_start(VK_HOME, false, true, None);
        assert!(!compose_active("", "pinyin", 2));
        assert_eq!(QUERY.with_borrow(Clone::clone), "AnewZ");
        assert!(!compose_active("", "", 0));
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 0..4);
        assert!(compose_active("\u{4e2d}\u{6587}", "", 0));
        assert_eq!(QUERY.with_borrow(Clone::clone), "\u{4e2d}\u{6587}Z");
        key_start(VK_LEFT, false, true, None);
        assert_eq!(key_start(VK_BACK, false, false, None), KeyAction::Changed);
        assert_eq!(QUERY.with_borrow(Clone::clone), "\u{4e2d}Z");
        FLY.set(None);
    }

    #[test]
    fn mouse_click_and_drag_use_painted_utf8_boundaries() {
        FLY.set(Some(Kind::Start));
        QUERY.set("A中😀Z".into());
        reset();
        QUERY_STOPS.with_borrow_mut(|s| *s = vec![(0, 10), (1, 20), (4, 35), (8, 60), (9, 70)]);
        mouse_down(24);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.caret), 1);
        mouse_move(62);
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 1..8);
        mouse_up();
        assert!(!mouse_dragging());
        FLY.set(None);
    }

    #[test]
    fn selection_survives_cancel_and_is_replaced_only_by_the_result() {
        FLY.set(Some(Kind::Start));
        QUERY.set("old".into());
        reset();
        key_start(VK_A, true, false, None);
        assert!(!compose_active("", "ㄓㄨ", 2));
        cancel_active_preedit();
        assert_eq!(QUERY_FIELD.with_borrow(|f| f.range()), 0..3);
        assert_eq!(QUERY.with_borrow(Clone::clone), "old");
        assert!(compose_active("中文", "ㄕ", 1));
        assert_eq!(QUERY.with_borrow(Clone::clone), "中文");
        assert!(composing());
        assert!(compose_active("𠮷", "", 0));
        assert_eq!(QUERY.with_borrow(Clone::clone), "中文𠮷");
        assert!(!composing());
        FLY.set(None);
    }

    #[test]
    fn paste_inserts_at_caret_as_single_line_and_replaces_selection() {
        FLY.set(Some(Kind::Start));
        QUERY.set("abZ".into());
        reset();
        key_start(VK_LEFT, false, false, None);
        assert_eq!(key_start(VK_V, true, false, Some("hi\r\nthere\u{7f}\u{1}")), KeyAction::Changed);
        assert_eq!(QUERY.with_borrow(Clone::clone), "abhi thereZ");
        assert_eq!(key_start(VK_V, true, false, Some("\u{7f}\u{1}")), KeyAction::Moved);
        assert_eq!(QUERY.with_borrow(Clone::clone), "abhi thereZ");
        key_start(VK_A, true, false, None);
        assert_eq!(key_start(VK_V, true, false, Some("new")), KeyAction::Changed);
        assert_eq!(QUERY.with_borrow(Clone::clone), "new");
        FLY.set(None);
    }

    #[test]
    fn calendar_ime_commits_into_rem_text_without_touching_query() {
        FLY.set(Some(Kind::Cal));
        QUERY.set("keep".into());
        REM_TEXT.set("15:30 ".into());
        REM_PAST.set(true);
        reset();
        assert!(!compose_active("", "dadian", 6));
        assert_eq!(REM_TEXT.with_borrow(Clone::clone), "15:30 ");
        assert!(REM_PAST.get());
        assert!(compose_active("打电话", "", 0));
        assert_eq!(REM_TEXT.with_borrow(Clone::clone), "15:30 打电话");
        assert!(!REM_PAST.get());
        assert_eq!(QUERY.with_borrow(Clone::clone), "keep");
        REM_TEXT.set("a".repeat(78));
        assert!(compose_active("中文字", "", 0));
        assert_eq!(REM_TEXT.with_borrow(|t| t.chars().count()), 80);
        assert!(REM_TEXT.with_borrow(|t| t.ends_with("中文")));
        FLY.set(None);
        reset();
    }

    #[test]
    fn preedit_moves_the_caret_inside_the_field_without_committing() {
        FLY.set(Some(Kind::Start));
        QUERY.set(String::new());
        reset();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let field = r(64, 20, 420, 56);
            assert!(!paint(dc, "", field));
            let start = ANCHOR.get().unwrap();
            assert!(!compose_active("", "ㄓㄨㄥ", 2));
            assert!(paint(dc, "", field));
            let mid = ANCHOR.get().unwrap();
            assert!(mid.x > start.x && mid.composition_y == start.composition_y && mid.candidate_y == start.candidate_y);
            assert!(!compose_active("", &"中文".repeat(80), 160));
            assert!(paint(dc, "", field));
            let end = ANCHOR.get().unwrap();
            assert!(end.x > mid.x && end.x < field.right);
            assert!(QUERY.with_borrow(String::is_empty));
            reset();
            DeleteDC(dc);
        }
        FLY.set(None);
    }

    #[test]
    fn rtl_field_starts_at_the_right_and_grows_leftwards() {
        FLY.set(Some(Kind::Cal));
        REM_TEXT.set(String::new());
        reset();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let field_rc = r(64, 20, 420, 56);
            let caret = |text: &str| {
                let f = TextField::from_parts(text.into(), None);
                paint_field(dc, &f, field_rc, true, false, true, None);
                ANCHOR.get().unwrap().x
            };
            let empty = caret("");
            assert!(empty >= field_rc.right - sc(3) && empty <= field_rc.right);
            let arabic = caret("\u{645}\u{631}\u{62d}\u{628}\u{627}");
            assert!(arabic < empty - sc(8) && arabic > field_rc.left);
            assert!(caret("15:30") >= field_rc.right - sc(3));
            let long = caret(&"\u{645}\u{631}\u{62d}\u{628}\u{627} ".repeat(40));
            assert!(long >= field_rc.left && long < empty);
            reset();
            DeleteDC(dc);
        }
        FLY.set(None);
    }
}
