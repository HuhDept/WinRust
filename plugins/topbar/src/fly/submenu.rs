//! topbar flyouts: side pop-up submenu for `Kind::Menu` (used by Win+X "Shut down or sign out").
#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

const SUB_CLASS: &str = "topbar_submenu";
const SUB_W: i32 = 204;
const SUB_GAP: i32 = 2;

struct SubMenu {
    trigger: usize,
    items: Vec<MItem>,
    keys: Vec<&'static str>,
    pick: Option<Pick>,
    hwnd: HWND,
    over: Option<usize>,
}

thread_local! {
    static SUB: RefCell<Option<SubMenu>> = const { RefCell::new(None) };
    static SUB_CANVAS: RefCell<crate::surface::Surface> = RefCell::default();
}

/// Finds the byte range `(start, end)` of `ch` (ASCII case-insensitive) inside `label` to underline.
/// Prefers an uppercase word-start letter, then any word-start letter, then the first match.
pub(in crate::fly) fn mnemonic_span(label: &str, ch: char) -> Option<(usize, usize)> {
    if !ch.is_ascii_alphabetic() {
        return None;
    }
    let want = ch.to_ascii_lowercase();
    let bytes = label.as_bytes();
    let is_word_start = |i: usize| i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
    let mut word_any = None;
    let mut first = None;
    for (i, c) in label.char_indices() {
        if c.is_ascii_alphabetic() && c.to_ascii_lowercase() == want {
            let span = (i, i + c.len_utf8());
            if is_word_start(i) {
                if c.is_ascii_uppercase() {
                    return Some(span);
                }
                word_any.get_or_insert(span);
            }
            first.get_or_insert(span);
        }
    }
    word_any.or(first)
}

/// Applies shortcut keys to menu items: single ASCII letters present in the label become underlined
/// mnemonics; otherwise (e.g. non-Latin locales or multi-letter chords) they show as right-aligned hints.
pub(in crate::fly) fn apply_item_keys(items: &mut [MItem], keys: &[&'static str]) {
    for (it, &k) in items.iter_mut().zip(keys).filter(|(_, k)| !k.is_empty()) {
        let mut chars = k.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && mnemonic_span(&it.label, c).is_some()
        {
            it.mnemonic = Some(c);
        } else {
            it.hint = k.to_uppercase().into();
        }
    }
}

/// Returns the underlined shortcut letter only when the row is hovered or keyboard-selected.
pub(in crate::fly) fn visible_mnemonic(mnemonic: Option<char>, active: bool) -> Option<char> {
    if active { mnemonic } else { None }
}

/// Draws a 1px underline under `ch` inside `label_rc` using DirectWrite caret positions.
pub(in crate::fly) unsafe fn draw_mnemonic_underline(dc: HDC, label: &str, ch: char, label_rc: RECT, col: u32) {
    let Some((start, end)) = mnemonic_span(label, ch) else { return };
    let flags = DT_SINGLELINE | DT_NOPREFIX;
    let x0 = label_rc.left + winrust_common::dwrite::caret_x(dc, label, start, flags);
    let x1 = label_rc.left + winrust_common::dwrite::caret_x(dc, label, end, flags);
    if x1 <= x0 || x1 > label_rc.right {
        return;
    }
    let th = winrust_common::dwrite::measure_text(dc, label, 0, flags).1.max(sc(12));
    let y = (label_rc.top + label_rc.bottom + th) / 2 - sc(1).max(1);
    fill(dc, RECT { left: x0, top: y, right: x1, bottom: y + sc(1).max(1) }, col, 0);
}

/// Computes the submenu's screen `(x, y)` next to `anchor_row` inside monitor bounds `mon`.
pub(super) fn place_popup(anchor_row: RECT, parent: RECT, mon: [i32; 4], sub_w: i32, sub_h: i32, gap: i32) -> (i32, i32) {
    let x = if parent.right + gap + sub_w <= mon[2] {
        parent.right + gap
    } else {
        (parent.left - gap - sub_w).max(mon[0])
    };
    let y = anchor_row.top.min(mon[3] - sub_h - gap).max(mon[1] + gap);
    (x, y)
}

/// Moves the submenu highlight by arrow/Home/End keys, wrapping cleanly at both ends.
pub(super) fn step_index(len: usize, cur: Option<usize>, vk: VIRTUAL_KEY) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match (vk, cur) {
        (VK_HOME, _) | (VK_DOWN, None) => 0,
        (VK_END, _) | (VK_UP, None | Some(0)) => last,
        (VK_DOWN, Some(i)) => if i >= last { 0 } else { i + 1 },
        (VK_UP, Some(i)) => i - 1,
        _ => return None,
    })
}

pub(super) unsafe fn init_class(hi: HINSTANCE) {
    let class = wide(SUB_CLASS);
    let wc = WNDCLASSW {
        lpfnWndProc: Some(sub_proc),
        hInstance: hi,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    RegisterClassW(&wc);
}

/// Attaches a side pop-up submenu to row `trigger` of the currently open `Kind::Menu`.
pub(crate) fn set(trigger: usize, mut items: Vec<MItem>, keys: Vec<&'static str>, pick: impl FnOnce(usize) + 'static) {
    unsafe { hide(); }
    apply_item_keys(&mut items, &keys);
    SUB.set(Some(SubMenu { trigger, items, keys, pick: Some(Box::new(pick)), hwnd: null_mut(), over: None }));
}

pub(super) fn is_trigger(row: u8) -> bool {
    SUB.with_borrow(|s| s.as_ref().is_some_and(|m| m.trigger == row as usize))
}

pub(super) fn is_open() -> bool {
    SUB.with_borrow(|s| s.as_ref().is_some_and(|m| !m.hwnd.is_null() && unsafe { IsWindow(m.hwnd) } != 0))
}

pub(super) unsafe fn point_in(pt: POINT) -> bool {
    let hw = SUB.with_borrow(|s| s.as_ref().map_or(null_mut(), |m| m.hwnd));
    !hw.is_null() && wnd::point_in_window(hw, pt)
}

fn sub_rows(items: &[MItem]) -> (Vec<(i32, i32)>, i32) {
    let (margin, sep_h, row_h) = (winrust_common::style::MENU_OUTER_MARGIN, winrust_common::style::MENU_SEP_H, mrow());
    let mut y = margin;
    let rows = items.iter().map(|it| {
        if it.sep { y += sep_h; }
        y += row_h;
        (y - row_h, y)
    }).collect();
    (rows, y + margin)
}

pub(super) unsafe fn open(parent: HWND, select_first: bool) {
    if parent.is_null() || IsWindow(parent) == 0 {
        return;
    }
    let already = SUB.with_borrow_mut(|s| {
        let Some(m) = s.as_mut() else { return Some(false) };
        if !m.hwnd.is_null() && IsWindow(m.hwnd) != 0 {
            if select_first && m.over.is_none() && !m.items.is_empty() {
                m.over = Some(0);
                InvalidateRect(m.hwnd, null(), 0);
            }
            return Some(true);
        }
        None
    });
    if already.is_some() {
        return;
    }
    let (trigger, sub_h_log) = SUB.with_borrow(|s| {
        let m = s.as_ref().unwrap();
        (m.trigger, sub_rows(&m.items).1)
    });
    let mut pr: RECT = zeroed();
    if GetWindowRect(parent, &mut pr) == 0 {
        return;
    }
    let anchor_local = rects(Kind::Menu)
        .into_iter()
        .find_map(|(rc, a)| (a == Act::Menu(trigger as u8)).then_some(rc))
        .unwrap_or(RECT { left: 0, top: 0, right: pr.right - pr.left, bottom: sc(mrow()) });
    let anchor_screen = RECT {
        left: pr.left + anchor_local.left,
        top: pr.top + anchor_local.top,
        right: pr.left + anchor_local.right,
        bottom: pr.top + anchor_local.bottom,
    };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let hmon = MonitorFromWindow(parent, MONITOR_DEFAULTTONEAREST);
    let mon = if GetMonitorInfoW(hmon, &mut mi) != 0 {
        [mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom]
    } else {
        [0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)]
    };
    let (w, h) = (sc(SUB_W), sc(sub_h_log));
    let (x, y) = place_popup(anchor_screen, pr, mon, w, h, sc(SUB_GAP));
    let class = wide(SUB_CLASS);
    let hw = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        class.as_ptr(),
        null(),
        WS_POPUP,
        x,
        y,
        w,
        h,
        parent,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hw.is_null() {
        return;
    }
    let d = rr(winrust_common::style::MENU_CORNER_D);
    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
    if !rgn.is_null() && SetWindowRgn(hw, rgn, 1) == 0 {
        DeleteObject(rgn);
    }
    SUB.with_borrow_mut(|s| {
        if let Some(m) = s.as_mut() {
            m.hwnd = hw;
            m.over = if select_first && !m.items.is_empty() { Some(0) } else { None };
        }
    });
    ShowWindow(hw, SW_SHOWNOACTIVATE);
    RedrawWindow(hw, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
}

pub(super) unsafe fn hide() {
    let hw = SUB.with_borrow_mut(|s| {
        s.as_mut().map_or(null_mut(), |m| {
            m.over = None;
            std::mem::replace(&mut m.hwnd, null_mut())
        })
    });
    SUB_CANVAS.take();
    if !hw.is_null() && IsWindow(hw) != 0 {
        DestroyWindow(hw);
    }
}

pub(super) unsafe fn clear() {
    hide();
    SUB.set(None);
}

pub(super) unsafe fn pick_item(i: usize) {
    let pick = SUB.with_borrow_mut(|s| s.as_mut().and_then(|m| m.pick.take()));
    clear();
    PICK_BAR.set(second_bar());
    AllowSetForegroundWindow(u32::MAX);
    close();
    MCLOSE.take();
    MHEAD_ACT.take();
    MBACK.take();
    if let Some(pick) = pick {
        pick(i);
    }
    PICK_BAR.set(None);
}

pub(super) unsafe fn on_key(vk: VIRTUAL_KEY) -> bool {
    if !is_open() {
        return false;
    }
    if vk == VK_LEFT || vk == VK_ESCAPE {
        hide();
        return true;
    }
    let hw = SUB.with_borrow_mut(|s| {
        let m = s.as_mut()?;
        let next = step_index(m.items.len(), m.over, vk)?;
        m.over = Some(next);
        Some(m.hwnd)
    });
    if let Some(hw) = hw && !hw.is_null() {
        InvalidateRect(hw, null(), 0);
        return true;
    }
    false
}

pub(super) unsafe fn on_enter() -> bool {
    if !is_open() {
        return false;
    }
    let sel = SUB.with_borrow(|s| s.as_ref().and_then(|m| m.over));
    if let Some(i) = sel {
        pick_item(i);
    }
    true
}

pub(super) unsafe fn on_char(ch: &str) -> bool {
    if !is_open() {
        return false;
    }
    let hit = SUB.with_borrow(|s| s.as_ref().and_then(|m| m.keys.iter().position(|&k| k == ch)));
    if let Some(i) = hit {
        pick_item(i);
        return true;
    }
    false
}

unsafe fn row_at(y: i32) -> Option<usize> {
    SUB.with_borrow(|s| {
        let m = s.as_ref()?;
        let (rows, _) = sub_rows(&m.items);
        rows.iter().position(|&(t, b)| y >= sc(t) && y < sc(b))
    })
}

unsafe fn paint_sub(hw: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(hw, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(hw, &mut cr);
    if cr.right <= 0 || cr.bottom <= 0 {
        EndPaint(hw, &ps);
        return;
    }
    let mut canvas = SUB_CANVAS.take();
    if !canvas.resize(wdc, cr.right, cr.bottom, true) {
        EndPaint(hw, &ps);
        return;
    }
    let dc = canvas.dc;
    let clean = SaveDC(dc);
    let d = rr(winrust_common::style::MENU_CORNER_D);
    let border = if style().light() { mix(pal().bg, pal().dim, 0.3) } else { mix(pal().bg, pal().text, 0.12) };
    fill(dc, cr, border, d);
    fill(dc, RECT { left: cr.left + 1, top: cr.top + 1, right: cr.right - 1, bottom: cr.bottom - 1 }, pal().bg, d);
    SetBkMode(dc, TRANSPARENT as i32);
    let f_txt = canvas.font(ui_face(), sc(13), 400);
    let f_small = canvas.font(ui_face(), sc(12), 400);
    let mm = winrust_common::style::menu_metrics((display_scale() * 96.0).round() as u32);
    let m = winrust_common::style::MENU_OUTER_MARGIN;
    winrust_common::dwrite::begin_text_frame(dc, cr.right, cr.bottom);
    SUB.with_borrow(|s| {
        let Some(sub) = s.as_ref() else { return };
        let (rows, _) = sub_rows(&sub.items);
        for (i, (it, &(t, b))) in sub.items.iter().zip(&rows).enumerate() {
            let rc = RECT { left: sc(m), top: sc(t), right: cr.right - sc(m), bottom: sc(b) };
            if it.sep {
                fill(dc, RECT { left: rc.left + sc(6), top: rc.top - sc(5), right: rc.right - sc(6), bottom: rc.top - sc(5) + 1 }, pal().line, 0);
            }
            let active = sub.over == Some(i);
            if active {
                fill(dc, rc, pal().hover, mm.hover_radius);
            }
            let lx = rc.left + mm.inner_pad;
            let rx = rc.right - mm.inner_pad;
            if !it.hint.is_empty() {
                SelectObject(dc, f_small);
                text(dc, &it.hint, RECT { left: lx, right: rx, ..rc }, mix(pal().dim, pal().bg, 0.25), DT_RIGHT);
            }
            SelectObject(dc, f_txt);
            let label_rc = RECT { left: lx, right: rx - if it.hint.is_empty() { 0 } else { sc(20) }, ..rc };
            let col = if it.danger { BAD } else { pal().text };
            text(dc, &it.label, label_rc, col, DT_LEFT);
            if let Some(ch) = visible_mnemonic(it.mnemonic, active) {
                draw_mnemonic_underline(dc, &it.label, ch, label_rc, col);
            }
        }
    });
    winrust_common::dwrite::finish_text_frame();
    BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    RestoreDC(dc, clean);
    SUB_CANVAS.set(canvas);
    EndPaint(hw, &ps);
}

unsafe extern "system" fn sub_proc(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hw);
    let prev = SCALE.replace(if dpi == 0 { SCALE.get() } else { dpi as f32 / 96.0 });
    let res = match msg {
        WM_PAINT => {
            paint_sub(hw);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE => {
            let y = (lp >> 16 & 0xffff) as i16 as i32;
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hw,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            let next = row_at(y);
            let changed = SUB.with_borrow_mut(|s| {
                let Some(m) = s.as_mut() else { return false };
                if m.over != next {
                    m.over = next;
                    true
                } else {
                    false
                }
            });
            if changed {
                InvalidateRect(hw, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = SUB.with_borrow_mut(|s| s.as_mut().is_some_and(|m| m.over.take().is_some()));
            if changed {
                InvalidateRect(hw, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let y = (lp >> 16 & 0xffff) as i16 as i32;
            if let Some(i) = row_at(y) {
                pick_item(i);
            }
            0
        }
        WM_NCDESTROY => {
            SUB.with_borrow_mut(|s| {
                if let Some(m) = s.as_mut() && m.hwnd == hw {
                    m.hwnd = null_mut();
                    m.over = None;
                }
            });
            SUB_CANVAS.take();
            DefWindowProcW(hw, msg, wp, lp)
        }
        _ => DefWindowProcW(hw, msg, wp, lp),
    };
    SCALE.set(prev);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonic_span_prefers_word_start_and_handles_non_latin() {
        assert_eq!(mnemonic_span("Apps and Features", 'f'), Some((9, 10)));
        assert_eq!(mnemonic_span("Terminal (As Admin)", 'a'), Some((10, 11)));
        assert_eq!(mnemonic_span("Shut down or sign out", 'u'), Some((2, 3)));
        assert_eq!(mnemonic_span("Task Manager", 't'), Some((0, 1)));
        assert_eq!(mnemonic_span("Диспетчер задач", 't'), None);
    }

    #[test]
    fn place_popup_flips_left_near_right_edge_and_clamps_vertical() {
        let mon = [0, 0, 1920, 1040];
        let parent = RECT { left: 100, top: 400, right: 340, bottom: 980 };
        let row = RECT { left: 100, top: 900, right: 340, bottom: 930 };
        assert_eq!(place_popup(row, parent, mon, 176, 160, 2), (342, 878));

        let right_parent = RECT { left: 1680, top: 400, right: 1910, bottom: 980 };
        assert_eq!(place_popup(row, right_parent, mon, 176, 160, 2), (1502, 878));
    }

    #[test]
    fn step_index_wraps_within_submenu() {
        assert_eq!(step_index(4, None, VK_DOWN), Some(0));
        assert_eq!(step_index(4, Some(3), VK_DOWN), Some(0));
        assert_eq!(step_index(4, Some(0), VK_UP), Some(3));
        assert_eq!(step_index(4, Some(2), VK_HOME), Some(0));
        assert_eq!(step_index(4, Some(1), VK_END), Some(3));
        assert_eq!(step_index(0, None, VK_DOWN), None);
    }
}
