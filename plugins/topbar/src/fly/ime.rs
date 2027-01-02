//! Inline composition for the owner-drawn Start search field. Keep unconfirmed
//! text out of QUERY so Escape can cancel it without changing the results.
use super::*;
use super::draw::fill_selection;
use windows_sys::Win32::UI::Input::Ime::*;

#[derive(Clone, PartialEq, Eq)]
struct StopsKey {
    query: String,
    preedit: String,
    at: usize,
    x: i32,
    scale_bits: u32,
    mac: bool,
    rtl: bool,
}

thread_local! {
    static PREEDIT: RefCell<String> = const { RefCell::new(String::new()) };
    static CURSOR: Cell<usize> = const { Cell::new(0) }; // UTF-16 units
    static QUERY_CARET: Cell<Option<usize>> = const { Cell::new(None) }; // UTF-8 byte offset, None at the end
    static QUERY_ANCHOR: Cell<Option<usize>> = const { Cell::new(None) }; // fixed end of a Shift selection
    static QUERY_STOPS: RefCell<Vec<(usize, i32)>> = const { RefCell::new(Vec::new()) }; // painted UTF-8 boundaries and x positions
    static QUERY_STOPS_KEY: RefCell<Option<StopsKey>> = const { RefCell::new(None) };
    static QUERY_MOUSE_DRAG: Cell<bool> = const { Cell::new(false) };
    static ANCHOR: Cell<Option<(i32, i32, i32)>> = const { Cell::new(None) };
}

pub(super) fn reset() {
    PREEDIT.set(String::new());
    ANCHOR.set(None);
    reset_query_caret();
}

unsafe fn read(ctx: HIMC, kind: IME_COMPOSITION_STRING) -> Option<String> {
    let bytes = ImmGetCompositionStringW(ctx, kind, null_mut(), 0);
    if bytes < 0 || bytes % 2 != 0 { return None }
    if bytes == 0 { return Some(String::new()) }
    let mut buf = vec![0u16; bytes as usize / 2];
    let n = ImmGetCompositionStringW(ctx, kind, buf.as_mut_ptr().cast(), bytes as u32);
    if n < 0 || n > bytes || n % 2 != 0 { return None }
    Some(String::from_utf16_lossy(&buf[..n as usize / 2]))
}

unsafe fn position(hw: HWND) {
    let Some((x, y, bottom)) = ANCHOR.get() else { return };
    if hw.is_null() || GetFocus() != hw { return }
    SetCaretPos(x, y);
    let ctx = ImmGetContext(hw);
    if ctx.is_null() { return }
    let pt = POINT { x, y };
    let area = RECT { left: x, top: y, right: x + 1, bottom };
    ImmSetCompositionWindow(ctx, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: pt, rcArea: area });
    ImmSetCandidateWindow(ctx, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: pt, rcArea: area });
    ImmReleaseContext(hw, ctx);
}

pub(super) fn reset_query_caret() {
    QUERY_CARET.set(None);
    QUERY_ANCHOR.set(None);
    QUERY_MOUSE_DRAG.set(false);
    QUERY_STOPS.with_borrow_mut(Vec::clear);
    QUERY_STOPS_KEY.set(None);
}

/// Updates cached character x-stops incrementally on append/backspace/unchanged repaints so typing
/// and caret blinks avoid rebuilding a DirectWrite text layout per character prefix.
fn update_stops(
    stops: &mut Vec<(usize, i32)>,
    cache: &mut Option<StopsKey>,
    key: StopsKey,
    end_w: Option<i32>,
    mut measure_prefix: impl FnMut(usize) -> i32,
) {
    if cache.as_ref() == Some(&key) {
        return;
    }
    if key.preedit.is_empty()
        && !key.rtl
        && let Some(prev) = cache.as_ref()
        && prev.preedit.is_empty()
        && !prev.rtl
        && prev.scale_bits == key.scale_bits
        && prev.mac == key.mac
        && !stops.is_empty()
    {
        let dx = key.x - prev.x;
        if key.query == prev.query {
            if dx != 0 {
                for (_, px) in stops.iter_mut() { *px += dx; }
            }
            *cache = Some(key);
            return;
        }
        if key.query.starts_with(&prev.query) {
            if dx != 0 {
                for (_, px) in stops.iter_mut() { *px += dx; }
            }
            let base = prev.query.len();
            for (off, _) in key.query[base..].char_indices().skip(1) {
                let i = base + off;
                stops.push((i, key.x + measure_prefix(i)));
            }
            let total = end_w.unwrap_or_else(|| measure_prefix(key.query.len()));
            stops.push((key.query.len(), key.x + total));
            *cache = Some(key);
            return;
        }
        if prev.query.starts_with(&key.query) {
            stops.retain(|(i, _)| *i <= key.query.len());
            if dx != 0 {
                for (_, px) in stops.iter_mut() { *px += dx; }
            }
            *cache = Some(key);
            return;
        }
    }
    stops.clear();
    for (i, _) in key.query.char_indices() {
        stops.push((i, key.x + measure_prefix(i)));
    }
    let total = end_w.unwrap_or_else(|| measure_prefix(key.query.len()));
    stops.push((key.query.len(), key.x + total));
    *cache = Some(key);
}

/// Begin a mouse edit in the owner-drawn search field. `paint` supplies the exact
/// character positions, so this remains accurate for proportional fonts and DPI.
pub(super) fn mouse_down(x: i32) {
    let i = mouse_index(x);
    SELALL.set(false);
    QUERY_ANCHOR.set(Some(i));
    QUERY_CARET.set((i < QUERY.with_borrow(|q| q.len())).then_some(i));
    QUERY_MOUSE_DRAG.set(true);
}

pub(super) fn mouse_move(x: i32) {
    if !QUERY_MOUSE_DRAG.get() { return; }
    let i = mouse_index(x);
    QUERY_CARET.set((i < QUERY.with_borrow(|q| q.len())).then_some(i));
}

pub(super) fn mouse_up() { QUERY_MOUSE_DRAG.set(false); }
pub(super) fn mouse_dragging() -> bool { QUERY_MOUSE_DRAG.get() }

fn mouse_index(x: i32) -> usize {
    QUERY_STOPS.with_borrow(|stops| {
        stops.windows(2).find_map(|pair| {
            let [(a, ax), (b, bx)] = pair else { return None };
            (x < (*ax + *bx) / 2).then_some(*a)
                .or_else(|| (*b == stops.last().map_or(*b, |last| last.0) && x <= *bx).then_some(*b))
        }).or_else(|| stops.last().map(|(i, _)| *i)).unwrap_or(0)
    })
}

fn query_caret(query: &str) -> usize {
    QUERY_CARET.get().filter(|&i| i <= query.len() && query.is_char_boundary(i)).unwrap_or(query.len())
}

fn set_query_caret(query: &str, i: usize) {
    QUERY_CARET.set((i < query.len()).then_some(i));
}

fn previous_boundary(query: &str, i: usize) -> usize {
    query[..i].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next_boundary(query: &str, i: usize) -> usize {
    i + query[i..].chars().next().map_or(0, char::len_utf8)
}

fn selection(query: &str) -> Option<(usize, usize)> {
    if SELALL.get() && !query.is_empty() { return Some((0, query.len())) }
    let anchor = QUERY_ANCHOR.get().filter(|&a| query.is_char_boundary(a))?;
    let i = query_caret(query);
    (anchor != i).then_some((anchor.min(i), anchor.max(i)))
}

fn clear_selection() {
    SELALL.set(false);
    QUERY_ANCHOR.set(None);
}

fn insert(query: &mut String, text: &str) {
    let (i, end) = selection(query).unwrap_or_else(|| { let i = query_caret(query); (i, i) });
    clear_selection();
    query.replace_range(i..end, "");
    query.insert_str(i, text);
    set_query_caret(query, i + text.len());
}

pub(super) fn composing() -> bool {
    PREEDIT.with_borrow(|s| !s.is_empty())
}

pub(super) fn query_key(key: u16, shift: bool) -> bool {
    QUERY.with_borrow_mut(|q| {
        let i = query_caret(q);
        let selected = selection(q);
        let next = match key {
            VK_LEFT => if !shift { selected.map_or_else(|| previous_boundary(q, i), |(start, _)| start) } else { previous_boundary(q, i) },
            VK_RIGHT => if !shift { selected.map_or_else(|| next_boundary(q, i), |(_, end)| end) } else { next_boundary(q, i) },
            VK_HOME => 0,
            VK_END => q.len(),
            VK_DELETE => {
                let (start, end) = selected.unwrap_or_else(|| (i, next_boundary(q, i)));
                clear_selection();
                q.replace_range(start..end, "");
                set_query_caret(q, start);
                return start != end;
            }
            _ => return false,
        };
        if shift {
            let anchor = if SELALL.replace(false) { 0 } else { QUERY_ANCHOR.get().unwrap_or(i) };
            QUERY_ANCHOR.set((anchor != next).then_some(anchor));
        } else {
            clear_selection();
        }
        set_query_caret(q, next);
        false
    })
}

pub(super) fn query_char(c: u32) -> bool {
    QUERY.with_borrow_mut(|q| {
        if c == 1 {
            clear_selection();
            SELALL.set(!q.is_empty()); // Ctrl+A
            set_query_caret(q, q.len());
            return false;
        }
        if matches!(c, 8 | 127) {
            let (start, end) = selection(q).unwrap_or_else(|| {
                let end = query_caret(q);
                let start = if c == 127 {
                    let prefix = q[..end].trim_end();
                    prefix.rfind(' ').map_or(0, |i| i + 1)
                } else {
                    previous_boundary(q, end)
                };
                (start, end)
            });
            clear_selection();
            q.replace_range(start..end, "");
            set_query_caret(q, start);
            return start != end;
        }
        if let Some(ch) = char::from_u32(c).filter(|_| c >= 32) {
            insert(q, ch.encode_utf8(&mut [0; 4]));
            return true;
        }
        false
    })
}

/// Ctrl+V in the owner-drawn search field: collapse line breaks to spaces, drop other control chars.
pub(super) fn query_paste(text: &str) -> bool {
    let one_line = text.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    let clean: String = one_line.chars().filter(|ch| !ch.is_control()).collect();
    if clean.is_empty() { return false }
    QUERY.with_borrow_mut(|q| {
        insert(q, &clean);
        true
    })
}

fn compose(result: Option<String>, preedit: String, cursor: i32) -> bool {
    CURSOR.set(usize::try_from(cursor).unwrap_or(usize::MAX));
    PREEDIT.set(preedit);
    let Some(result) = result.filter(|s| !s.is_empty()) else { return false };
    if FLY.get() == Some(Kind::Cal) {
        REM_PAST.set(false);
        REM_TEXT.with_borrow_mut(|t| {
            let left = 80usize.saturating_sub(t.chars().count());
            t.extend(result.chars().take(left));
        });
    } else {
        QUERY.with_borrow_mut(|q| insert(q, &result));
    }
    true
}

pub(super) unsafe fn message(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_SETFOCUS => {
            // A hidden system caret gives TSF clients the same position we paint.
            CreateCaret(hw, null_mut(), 1, sc(if FLY.get() == Some(Kind::Cal) { 16 } else if crate::start_mac() { 24 } else { 20 }));
            position(hw);
            return None;
        }
        WM_KILLFOCUS => {
            DestroyCaret();
            reset();
            return None;
        }
        WM_IME_SETCONTEXT => return Some(DefWindowProcW(hw, msg, wp, lp & !(ISC_SHOWUICOMPOSITIONWINDOW as isize))),
        WM_IME_STARTCOMPOSITION => {
            PREEDIT.set(String::new());
            position(hw);
        }
        WM_IME_COMPOSITION => {
            let ctx = ImmGetContext(hw);
            if ctx.is_null() { return None }
            let flags = lp as u32;
            let result = (flags & GCS_RESULTSTR != 0).then(|| read(ctx, GCS_RESULTSTR)).flatten();
            let preedit = if flags & (GCS_COMPSTR | GCS_CURSORPOS | GCS_COMPATTR | GCS_COMPCLAUSE) != 0 {
                read(ctx, GCS_COMPSTR).unwrap_or_default()
            } else { String::new() };
            let cursor = ImmGetCompositionStringW(ctx, GCS_CURSORPOS, null_mut(), 0);
            ImmReleaseContext(hw, ctx);
            if flags & GCS_RESULTSTR != 0 && result.is_none() { return None }
            if compose(result, preedit, cursor) && FLY.get() != Some(Kind::Cal) {
                query_changed(hw);
                if crate::search_slots() > 1 {
                    repaint_bar();
                }
            }
            // Consumed the result here. DefWindowProc would send it again as WM_CHAR.
        }
        WM_IME_ENDCOMPOSITION => PREEDIT.set(String::new()),
        _ => return None,
    }
    InvalidateRect(hw, null(), 0);
    if FLY.get() == Some(Kind::Start) {
        wnd_key::flush_start_paint(hw);
    }
    Some(0)
}

/// Use the selected font and actual field rectangle in both Start styles.
pub(super) unsafe fn paint(dc: HDC, query: &str, field: RECT) -> bool {
    // only the calendar is mirrored for Arabic, Start is not
    paint_dir(dc, query, field, FLY.get() == Some(Kind::Cal) && cal_rtl())
}

unsafe fn paint_dir(dc: HDC, query: &str, field: RECT, rtl: bool) -> bool {
    let preedit = PREEDIT.with_borrow(Clone::clone);
    let selected = selection(query);
    let at = query_caret(query);
    let (start, end) = if preedit.is_empty() { (at, at) } else { selected.unwrap_or((at, at)) };
    let mut line: Vec<u16> = query[..start].encode_utf16().collect();
    let base = line.len();
    line.extend(preedit.encode_utf16());
    let preedit_end = line.len();
    let cursor = base + CURSOR.get().min(preedit_end - base);
    line.extend(query[end..].encode_utf16());
    let len = line.len();
    let full_str = String::from_utf16_lossy(&line);
    let measure = |s: &str| winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0;
    let width = |n: usize| {
        if n == 0 { return 0 }
        let sub = String::from_utf16_lossy(&line[..n]);
        measure(&sub)
    };
    let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | if rtl { DT_RTLREADING | DT_RIGHT } else { 0 };
    // the text's rectangle, moved so that the caret stays inside the field
    let span = if rtl { width(len).max(field.right - field.left) } else { 0 };
    let at_unit = |n: usize| if rtl { winrust_common::dwrite::caret_x_in(dc, &full_str, n, span, flags).unwrap_or(span) } else { width(n) };
    let caret = at_unit(cursor);
    let x = if rtl { (field.right - span).max(field.left + sc(2) - caret) } else { field.left.min(field.right - caret - sc(2)) };
    let pos = |n: usize| x + at_unit(n);
    if len != 0 {
        let saved = SaveDC(dc);
        IntersectClipRect(dc, field.left, field.top, field.right, field.bottom);
        let rc = RECT { left: x, right: if rtl { x + span } else { field.right }, ..field };
        if let Some((a, b)) = selected.filter(|_| preedit.is_empty()) {
            // ponytail: one span between the two ends; a selection over mixed directions needs HitTestTextRange
            let (a, b) = (pos(query[..a].encode_utf16().count()), pos(query[..b].encode_utf16().count()));
            fill_selection(dc, RECT { left: a.min(b), top: field.top + sc(4), right: a.max(b), bottom: field.bottom - sc(4) }, field);
        }
        winrust_common::dwrite::draw_text_clipped(dc, &full_str, rc, field, pal().text, flags);
        if !preedit.is_empty() {
            let y = field.bottom - sc(8);
            let (a, b) = (pos(base), pos(preedit_end));
            fill(dc, RECT { left: a.min(b).max(field.left), top: y, right: a.max(b).min(field.right), bottom: y + 1 }, pal().accent, 0);
        }
        RestoreDC(dc, saved);
    }
    let cx = x + caret + if rtl { -sc(2) } else { sc(1) };
    let top = field.top + sc(8);
    let bottom = field.bottom - sc(8);
    let visible = if FLY.get() == Some(Kind::Start) { search_caret::paint(field) } else { CARET_ON.get() };
    if visible { fill(dc, RECT { left: cx, top, right: cx + sc(if crate::start_mac() { 2 } else { 1 }).max(1), bottom }, pal().accent, 0); }
    let anchor = (cx, top, bottom);
    if ANCHOR.replace(Some(anchor)) != Some(anchor) { position(FH.get()); }
    let end_w = (preedit.is_empty() && !rtl && at == query.len()).then_some(caret);
    let key = StopsKey { query: query.to_string(), preedit: preedit.clone(), at, x, scale_bits: SCALE.get().to_bits(), mac: crate::start_mac(), rtl };
    QUERY_STOPS.with_borrow_mut(|stops| {
        QUERY_STOPS_KEY.with_borrow_mut(|cache| {
            update_stops(stops, cache, key, end_w, |i| {
                if preedit.is_empty() || i <= at {
                    width(query[..i].encode_utf16().count())
                } else {
                    width(query[..at].encode_utf16().count()) + measure(&preedit) + measure(&query[at..i])
                }
            });
        });
    });
    len != 0
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn shift_selects_and_collapses_at_unicode_boundaries() {
        reset();
        clear_selection();
        QUERY.set("A\u{4e2d}\u{1f600}Z".into());
        assert!(!query_key(VK_LEFT, true));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((8, 9)));
        assert!(!query_key(VK_LEFT, true));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((4, 9)));
        assert!(!query_key(VK_RIGHT, true));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((8, 9)));
        assert!(!query_key(VK_RIGHT, true));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), None);
        assert!(!query_key(VK_LEFT, true));
        assert!(!query_key(VK_LEFT, true));
        assert!(!query_key(VK_LEFT, false));
        assert_eq!(QUERY.with_borrow(|q| query_caret(q)), 4);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), None);
        assert!(!query_key(VK_HOME, true));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 4)));
        assert!(!query_key(VK_RIGHT, false));
        assert_eq!(QUERY.with_borrow(|q| query_caret(q)), 4);
        assert!(!query_key(VK_END, true));
        assert!(query_key(VK_DELETE, false));
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{4e2d}");
    }

    #[test]
    fn selection_replacement_handles_typing_paste_and_ime() {
        reset();
        clear_selection();
        QUERY.set("A\u{4e2d}\u{1f600}Z".into());
        query_key(VK_LEFT, false);
        query_key(VK_LEFT, true);
        query_key(VK_LEFT, true);
        assert!(query_char('x' as u32));
        assert_eq!(QUERY.with_borrow(Clone::clone), "AxZ");
        query_key(VK_LEFT, true);
        assert!(query_paste("new"));
        assert_eq!(QUERY.with_borrow(Clone::clone), "AnewZ");
        query_key(VK_HOME, true);
        assert!(!compose(None, "pinyin".into(), 2));
        assert_eq!(QUERY.with_borrow(Clone::clone), "AnewZ");
        assert!(!compose(None, String::new(), 0));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 4)));
        assert!(compose(Some("\u{4e2d}\u{6587}".into()), String::new(), 0));
        assert_eq!(QUERY.with_borrow(Clone::clone), "\u{4e2d}\u{6587}Z");
        query_key(VK_LEFT, true);
        assert!(query_char(8));
        assert_eq!(QUERY.with_borrow(Clone::clone), "\u{4e2d}Z");
    }

    #[test]
    fn mouse_click_and_drag_use_painted_utf8_boundaries() {
        reset();
        QUERY.set("A中😀Z".into());
        QUERY_STOPS.with_borrow_mut(|s| *s = vec![(0, 10), (1, 20), (4, 35), (8, 60), (9, 70)]);
        mouse_down(24);
        assert_eq!(QUERY_CARET.get(), Some(1));
        mouse_move(62);
        assert_eq!(selection("A中😀Z"), Some((1, 8)));
        mouse_up();
        assert!(!mouse_dragging());
    }

    #[test]
    fn select_all_can_be_shrunk_and_reset_discards_partial_selection() {
        reset();
        clear_selection();
        QUERY.set("abc".into());
        query_key(VK_HOME, false);
        query_char(1);
        query_key(VK_LEFT, true);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 2)));
        assert!(query_char(127));
        assert_eq!(QUERY.with_borrow(Clone::clone), "c");
        query_key(VK_END, false);
        query_key(VK_LEFT, true);
        reset_query_caret();
        QUERY.set("new".into());
        assert_eq!(QUERY.with_borrow(|q| selection(q)), None);
        assert_eq!(QUERY.with_borrow(|q| query_caret(q)), 3);
    }

    #[test]
    fn search_edits_at_unicode_boundaries_without_changing_the_suffix() {
        reset();
        SELALL.set(false);
        QUERY.set("A\u{4e2d}\u{1f600}Z".into());
        assert!(!query_key(VK_LEFT, false));
        assert!(!query_key(VK_LEFT, false));
        assert!(query_char('x' as u32));
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{4e2d}x\u{1f600}Z");
        assert!(query_key(VK_DELETE, false));
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{4e2d}xZ");
        assert!(query_char(8));
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{4e2d}Z");
        assert!(!query_key(VK_HOME, false));
        assert!(!query_char(8));
        assert!(!query_key(VK_RIGHT, false));
        assert!(compose(Some("\u{65b0}".into()), String::new(), 0));
        assert_eq!(QUERY.with_borrow(Clone::clone), "A\u{65b0}\u{4e2d}Z");
        assert!(!query_key(VK_END, false));
        assert!(!query_key(VK_DELETE, false));
    }

    #[test]
    fn selection_survives_cancel_and_is_replaced_only_by_the_result() {
        QUERY.set("old".into());
        SELALL.set(true);
        assert!(!compose(None, "ㄓㄨ".into(), 2));
        reset();
        assert!(SELALL.get());
        assert_eq!(QUERY.with_borrow(Clone::clone), "old");
        assert!(compose(Some("中文".into()), "ㄕ".into(), 1));
        assert_eq!(QUERY.with_borrow(Clone::clone), "中文");
        assert_eq!(PREEDIT.with_borrow(Clone::clone), "ㄕ");
        assert!(!SELALL.get());
        assert!(compose(Some("𠮷".into()), String::new(), 0));
        assert_eq!(QUERY.with_borrow(Clone::clone), "中文𠮷");
    }

    #[test]
    fn paste_inserts_at_caret_as_single_line_and_replaces_selection() {
        reset();
        SELALL.set(false);
        QUERY.set("abZ".into());
        assert!(!query_key(VK_LEFT, false)); // caret before Z
        assert!(query_paste("hi\r\nthere\u{7f}\u{1}"));
        assert_eq!(QUERY.with_borrow(Clone::clone), "abhi thereZ");
        assert!(!query_paste("\u{7f}\u{1}")); // no printable text in the clipboard
        assert_eq!(QUERY.with_borrow(Clone::clone), "abhi thereZ");
        QUERY.set("old".into());
        SELALL.set(true);
        assert!(query_paste("new"));
        assert_eq!(QUERY.with_borrow(Clone::clone), "new");
        assert!(!SELALL.get());
    }

    #[test]
    fn preedit_moves_the_caret_inside_the_field_without_committing() {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let field = r(64, 20, 420, 56);
            assert!(!paint(dc, "", field));
            let start = ANCHOR.get().unwrap();
            assert!(!compose(None, "ㄓㄨㄥ".into(), 2));
            assert!(paint(dc, "", field));
            let mid = ANCHOR.get().unwrap();
            assert!(mid.0 > start.0 && mid.1 == start.1 && mid.2 == start.2);
            assert!(!compose(None, "中文".repeat(80), 160));
            assert!(paint(dc, "", field));
            let end = ANCHOR.get().unwrap();
            assert!(end.0 > mid.0 && end.0 < field.right);
            assert!(QUERY.with_borrow(String::is_empty));
            reset();
            DeleteDC(dc);
        }
    }

    #[test]
    fn rtl_field_starts_at_the_right_and_grows_leftwards() {
        reset();
        SELALL.set(false);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let field = r(64, 20, 420, 56);
            let caret = |text: &str| {
                paint_dir(dc, text, field, true);
                ANCHOR.get().unwrap().0
            };
            let empty = caret("");
            assert!(empty >= field.right - sc(3) && empty <= field.right);
            let arabic = caret("\u{645}\u{631}\u{62d}\u{628}\u{627}");
            assert!(arabic < empty - sc(8) && arabic > field.left);
            // digits read left to right even in a right-to-left field: the caret stays after them, at the edge
            assert!(caret("15:30") >= field.right - sc(3));
            let long = caret(&"\u{645}\u{631}\u{62d}\u{628}\u{627} ".repeat(40));
            assert!(long >= field.left && long < empty);
            reset();
            DeleteDC(dc);
        }
    }

    #[test]
    fn calendar_ime_commits_into_rem_text_without_touching_query() {
        reset();
        FLY.set(Some(Kind::Cal));
        QUERY.set("keep".into());
        REM_TEXT.set("15:30 ".into());
        REM_PAST.set(true);
        assert!(!compose(None, "dadian".into(), 6));
        assert_eq!(REM_TEXT.with_borrow(Clone::clone), "15:30 ");
        assert!(REM_PAST.get());
        assert!(compose(Some("打电话".into()), String::new(), 0));
        assert_eq!(REM_TEXT.with_borrow(Clone::clone), "15:30 打电话");
        assert!(!REM_PAST.get());
        assert_eq!(QUERY.with_borrow(Clone::clone), "keep");
        REM_TEXT.set("a".repeat(78));
        assert!(compose(Some("中文字".into()), String::new(), 0));
        assert_eq!(REM_TEXT.with_borrow(|t| t.chars().count()), 80);
        assert!(REM_TEXT.with_borrow(|t| t.ends_with("中文")));
        FLY.set(None);
        reset();
    }

    #[test]
    fn stops_cache_updates_incrementally_on_append_backspace_and_blink() {
        let mut stops = Vec::new();
        let mut cache = None;
        let mut calls = 0usize;
        let mk = |q: &str, x: i32| StopsKey {
            query: q.into(),
            preedit: String::new(),
            at: q.len(),
            x,
            scale_bits: 1.0f32.to_bits(),
            mac: false,
            rtl: false,
        };
        let measure = |q: &str, i: usize, calls: &mut usize| -> i32 {
            *calls += 1;
            q[..i].chars().count() as i32 * 10
        };
        // Empty initial paint
        update_stops(&mut stops, &mut cache, mk("", 64), Some(0), |i| measure("", i, &mut calls));
        assert_eq!(stops, vec![(0, 64)]);
        assert_eq!(calls, 0);
        // Append one char at end: uses end_w directly, 0 prefix measure calls
        update_stops(&mut stops, &mut cache, mk("a", 64), Some(10), |i| measure("a", i, &mut calls));
        assert_eq!(stops, vec![(0, 64), (1, 74)]);
        assert_eq!(calls, 0);
        // Append another char while scrolled left by 4 px: shifts existing stops, 0 measure calls
        update_stops(&mut stops, &mut cache, mk("ab", 60), Some(20), |i| measure("ab", i, &mut calls));
        assert_eq!(stops, vec![(0, 60), (1, 70), (2, 80)]);
        assert_eq!(calls, 0);
        // Caret blink (same key): 0 measure calls
        update_stops(&mut stops, &mut cache, mk("ab", 60), Some(20), |i| measure("ab", i, &mut calls));
        assert_eq!(calls, 0);
        // Backspace at end: truncates without measuring
        update_stops(&mut stops, &mut cache, mk("a", 64), Some(10), |i| measure("a", i, &mut calls));
        assert_eq!(stops, vec![(0, 64), (1, 74)]);
        assert_eq!(calls, 0);
    }
}
