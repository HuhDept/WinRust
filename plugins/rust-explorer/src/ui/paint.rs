#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{GetFocus}};

// ---------- painting ----------

thread_local! {
    static DROP_CRUMB: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Highlights breadcrumb `seg` as the active OLE drag-and-drop target (or clears when `None`).
pub fn set_drop_crumb(chrome: HWND, seg: Option<usize>) {
    if DROP_CRUMB.replace(seg) != seg && !chrome.is_null() {
        unsafe { InvalidateRect(chrome, ptr::null(), 0); }
    }
}

pub(super) fn drop_crumb() -> Option<usize> { DROP_CRUMB.get() }

/// GDI+ for anti-aliased rounded shapes (started once in main); fill() falls back to plain GDI without it.
pub fn gdiplus_start() {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    unsafe {
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, ptr::null_mut());
    }
}

/// Fills `r` (right / bottom exclusive) in `c`; `rad` > 0 rounds the corners (rad = corner diameter), anti-aliased.
pub(crate) unsafe fn fill(dc: HDC, r: RECT, c: u32, rad: i32) {
    fill_flat(dc, r, c, rad);
    winrust_common::style::finish(dc, r, c, rad);
}

/// Fast flat rectangle fill using the stock DC_BRUSH (no CreateSolidBrush / DeleteObject churn).
pub(crate) unsafe fn fill_rect_solid(dc: HDC, r: &RECT, c: u32) {
    let prev = SetDCBrushColor(dc, c);
    FillRect(dc, r, GetStockObject(DC_BRUSH) as HBRUSH);
    SetDCBrushColor(dc, prev);
}

unsafe fn fill_flat(dc: HDC, r: RECT, c: u32, rad: i32) {
    let rad = if winrust_common::style::style().square() { 0 } else { rad };
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let (wd, ht) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if wd <= 0.0 || ht <= 0.0 { return; }
    if rad <= 0 {
        fill_rect_solid(dc, &r, c);
        return;
    }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let prev = SetDCBrushColor(dc, c);
        let (ob, op) = (SelectObject(dc, GetStockObject(DC_BRUSH)), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        SetDCBrushColor(dc, prev);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // pixel i spans [i, i+1): straight edges stay crisp
    let (x, y, d) = (r.left as f32, r.top as f32, (rad as f32).min(wd).min(ht));
    let mut path: *mut GpPath = ptr::null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y + ht - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + ht - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let argb = 0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255); // COLORREF -> ARGB
    struct SolidBr(Cell<*mut GpSolidFill>);
    impl Drop for SolidBr { fn drop(&mut self) { let p = self.0.get(); if !p.is_null() { unsafe { GdipDeleteBrush(p as *mut GpBrush); } } } }
    thread_local! { static SOLID_BR: SolidBr = const { SolidBr(Cell::new(ptr::null_mut())) }; }
    let mut br = SOLID_BR.with(|b| b.0.get());
    if br.is_null() {
        if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() { SOLID_BR.with(|b| b.0.set(br)); }
    } else {
        GdipSetSolidFillColor(br, argb);
    }
    if !br.is_null() { GdipFillPath(g, br as *mut GpBrush, path); }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

pub(crate) unsafe fn text(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    SetTextColor(dc, c);
    thread_local! { static WIDE: RefCell<Vec<u16>> = RefCell::new(Vec::with_capacity(128)); }
    WIDE.with_borrow_mut(|buf| {
        buf.clear();
        buf.extend(s.encode_utf16());
        DrawTextW(dc, buf.as_ptr(), buf.len() as i32, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    });
}

/// The colour of an error: a red that reads on a light and on a dark window.
pub(crate) fn error_red() -> u32 { mix(winrust_common::style::rgb(224, 48, 48), pal().text, 0.25) }

/// A rounded highlight that eases in on hover and flashes in the accent colour on click; `base` is what it sits on.
pub(crate) unsafe fn glow(dc: HDC, key: i32, r: RECT, base: u32, to: u32, rad: i32, on: bool) {
    let (t, p) = (hv(key, on), press_t(key));
    if t > 0.01 || p > 0.0 { fill(dc, r, mix(mix(base, to, t), pal().accent, 0.45 * p), rad); }
}

/// A folder's colour label, 8 px round.
pub(crate) unsafe fn spot(dc: HDC, cx: i32, cy: i32, c: u32) {
    fill(dc, rc(cx - sc(4), cy - sc(4), cx + sc(4), cy + sc(4)), c, sc(8));
}

pub(crate) unsafe fn paint_chrome(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    // everything painting needs from the window state, copied out so nothing is borrowed while drawing
    let snap = ST.with(|c| c.try_borrow().ok().map(|s| (s.tabs.iter().map(|t| label(&t.dir)).collect::<Vec<_>>(), s.tabs.iter().map(|t| t.dir.clone()).collect::<Vec<_>>(), s.active, s.hist.pos > 0 || searching(), s.hist.pos + 1 < s.hist.v.len(), s.thumbs, s.edit, s.dir.clone(), s.tabs.iter().map(|t| labels::color(&t.dir)).collect::<Vec<_>>())));
    let Some((labels, tab_dirs, active, can_back, can_fwd, thumbs, edit, dir, colors)) = snap else { EndPaint(hwnd, &ps); return };
    thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
    if dc.is_null() { EndPaint(hwnd, &ps); return; }
    BUSY.set(false);
    fill_rect_solid(dc, &cr, pal().bg);
    winrust_common::style::backdrop(dc, cr, sc(100) as f32 / 100.0);
    // stock Windows 11 Explorer: #2C2C2C navigation/address row, #191919 command bar (the window has an ordinary title bar)
    let native = win11::active();
    if native {
        let t = win11::tok();
        fill_rect_solid(dc, &cr, t.row2);
        fill_rect_solid(dc, &rc(0, sc(win11::ROW_H), cr.right, cr.bottom), t.content);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let l = layout(cr.right, labels.len());
    let hot = HOT.get();
    let tk = win11::tok();
    let (strip, row3) = if native { (tk.strip, tk.content) } else { (pal().bg, pal().bg) };
    let hover_of = |base: u32| if native { win11::lift(base, 0.08) } else { pal().hover };
    let (f_txt, f_glyph, f_small, f_chip) = (kept_font(13, 400, ui_face()) as HFONT, kept_font(16, 400, winrust_common::style::icon_face()) as HFONT, kept_font(12, 400, winrust_common::style::icon_face()) as HFONT, kept_font(12, 400, ui_face()) as HFONT);
    let of = SelectObject(dc, f_txt);

    // tabs
    let drag = TABDRAG.get().filter(|d| d.moved);
    for (i, t) in l.tabs.iter().enumerate() {
        if t.right <= t.left { continue; }
        let on = i == active;
        let (th, ta) = (hv(TAB + i as i32, hot == TAB + i as i32 || hot == CLOSE + i as i32), hv(TAB_ACTIVE + i as i32, on));
        let p = press_t(TAB + i as i32);
        // the native look: a #2C2C2C pill for the active tab and no accent underline, hover lifts an inactive tab a little
        let base = if native { mix(mix(strip, tk.tab, ta.max(th * 0.6)), pal().accent, 0.35 * p) } else { mix(mix(mix(pal().bg, pal().hover, th), pal().active, ta), pal().accent, 0.35 * p) };
        let (picked, pulled) = drag.map_or((false, false), |d| (d.from == i, d.from == i && d.outside && (l.tabs.len() > 1 || !d.target.is_null())));
        // the dragged tab is dimmed in its old place (or lit while it is being pulled out into a new window)
        let tab_rad = if native { sc(16) } else { sc(8) };
        fill(dc, *t, if pulled { mix(base, pal().accent, 0.45) } else if picked { mix(base, pal().bg, 0.55) } else { base }, tab_rad);
        if !native && ta > 0.01 {
            let half = sc(12).min((t.right - t.left) / 2);
            let cx = (t.left + t.right) / 2;
            fill(dc, rc(cx - half, t.bottom - sc(3), cx + half, t.bottom), mix(pal().active, pal().accent, ta), sc(3));
        }
        let close = l.close[i];
        let (mut text_r, has_spot) = tab_caption(*t, close, colors[i].is_some());
        nav_icons::draw_tab_icon(dc, hwnd, &tab_dirs[i], *t, close, colors[i], ta, f_small, &mut text_r, has_spot);
        SelectObject(dc, f_txt);
        if text_r.right > text_r.left { text(dc, &labels[i], text_r, mix(pal().dim, pal().text, ta.max(th)), DT_LEFT); }
        if l.close[i].right > 0 && (on || th > 0.05) {
            let c = l.close[i];
            let close_base = if native { mix(strip, tk.tab, ta) } else { mix(pal().bg, pal().active, ta) };
            glow(dc, CLOSE + i as i32, c, close_base, hover_of(close_base), sc(6), hot == CLOSE + i as i32);
            SelectObject(dc, f_small);
            text(dc, "\u{E711}", c, mix(pal().dim, pal().text, if hot == CLOSE + i as i32 { 1.0 } else { 0.4 }), DT_CENTER);
        }
    }
    // where a dragged tab would land: the halo in that gap (also while a tab from another explorer is over this window),
    // and a ghost of a locally dragged tab following the pointer
    let local = drag.filter(|d| !d.outside && l.tabs.len() > 1);
    if let Some(slot) = local.map(|d| d.slot).or(REMOTE_HOVER.get()) {
        let gx = tab_gap_x(&l.tabs, slot, sc(12), sc(2));
        fill(dc, rc(gx - sc(5), sc(12), gx + sc(5), sc(32)), mix(strip, pal().accent, 0.28), sc(5));
    }
    if let Some(d) = local {
        if let (Some(from_t), Some(from_label)) = (l.tabs.get(d.from), labels.get(d.from)) {
            let gw = (from_t.right - from_t.left).clamp(sc(76), sc(180));
            let gl = (d.x - gw / 2).clamp(sc(8), (cr.right - sc(8) - gw).max(sc(8)));
            let g = rc(gl, sc(11), gl + gw, sc(33));
            fill(dc, g, pal().accent, sc(8));
            fill(dc, rc(g.left + 1, g.top + 1, g.right - 1, g.bottom - 1), mix(pal().active, pal().accent, 0.10), sc(7));
            SelectObject(dc, f_txt);
            text(dc, from_label, rc(g.left + sc(10), g.top, g.right - sc(10), g.bottom), if native { tk.on_accent } else { pal().text }, DT_LEFT);
        }
    }
    SelectObject(dc, f_small);
    for (k, r, g, enabled) in [(TABS_PREV, l.tabs_prev, "\u{E76B}", l.can_prev()), (TABS_NEXT, l.tabs_next, "\u{E76C}", l.can_next())] {
        if r.right <= r.left { continue; }
        if enabled { glow(dc, k, r, strip, hover_of(strip), sc(6), hot == k); }
        text(dc, g, r, if enabled { mix(pal().dim, pal().text, if hot == k { 1.0 } else { 0.4 }) } else { off() }, DT_CENTER);
    }
    if l.plus.right > l.plus.left {
        glow(dc, PLUS, l.plus, strip, hover_of(strip), sc(6), hot == PLUS);
        text(dc, "\u{E710}", l.plus, pal().dim, DT_CENTER);
    }
    // row 1: back / forward / up / reload / search rest on the #2C2C2C navigation row
    let row2 = if native { tk.row2 } else { pal().bg };
    SelectObject(dc, f_glyph);
    for (k, r, g, enabled) in [(BACK, l.back, "\u{E72B}", can_back), (FWD, l.fwd, "\u{E72A}", can_fwd), (UP, l.up, "\u{E74A}", true), (RELOAD, l.reload, "\u{E72C}", true), (SEARCH, l.search, "\u{E721}", true)] {
        if r.right <= r.left || (native && k == SEARCH) { continue; }
        if enabled { glow(dc, k, r, row2, hover_of(row2), sc(8), hot == k); }
        text(dc, g, r, if enabled { pal().text } else { off() }, DT_CENTER);
    }
    // the native search field: a #383838 rounded box with the magnifier and Explorer's "Search …" hint
    if native && l.search.right > l.search.left {
        let sr = l.search;
        fill(dc, sr, pill(), sc(8));
        glow(dc, SEARCH, sr, pill(), hover_of(pill()), sc(8), hot == SEARCH);
        SelectObject(dc, f_glyph);
        text(dc, "\u{E721}", rc(sr.left + sc(8), sr.top, sr.left + sc(34), sr.bottom), pal().dim, DT_CENTER);
        if sr.right - sr.left > sc(110) {
            SelectObject(dc, f_txt);
            text(dc, tip_text(SEARCH), rc(sr.left + sc(38), sr.top, sr.right - sc(8), sr.bottom), pal().dim, DT_LEFT);
        }
        SelectObject(dc, f_glyph);
    }
    // row 2 (the command bar) rests on the #191919 bar
    let side_on = crate::details::enabled();
    if native {
        // stock Explorer's command bar: "View" with its glyph and chevron, the accent-blue Details glyph with its label
        if l.view.right > l.view.left {
            glow(dc, VIEW, l.view, row3, hover_of(row3), sc(8), hot == VIEW);
            SelectObject(dc, f_glyph);
            text(dc, if thumbs { "\u{E80A}" } else { "\u{E8FD}" }, rc(l.view.left + sc(6), l.view.top, l.view.left + sc(28), l.view.bottom), pal().text, DT_CENTER);
            SelectObject(dc, f_txt);
            text(dc, view_label(), rc(l.view.left + sc(30), l.view.top, l.view.right - sc(18), l.view.bottom), pal().text, DT_LEFT);
            SelectObject(dc, f_small);
            text(dc, "\u{E70D}", rc(l.view.right - sc(18), l.view.top, l.view.right - sc(4), l.view.bottom), pal().dim, DT_CENTER);
            SelectObject(dc, f_glyph);
        }
        if l.side.right > l.side.left {
            let side_base = if side_on { mix(row3, pal().accent, 0.16) } else { row3 };
            if side_on { fill(dc, l.side, side_base, sc(8)); }
            glow(dc, SIDE, l.side, side_base, hover_of(side_base), sc(8), hot == SIDE);
            text(dc, "\u{E946}", rc(l.side.left + sc(8), l.side.top, l.side.left + sc(28), l.side.bottom), tk.accent, DT_CENTER);
            SelectObject(dc, f_txt);
            text(dc, details_label(), rc(l.side.left + sc(30), l.side.top, l.side.right - sc(6), l.side.bottom), pal().text, DT_LEFT);
            SelectObject(dc, f_glyph);
        }
    } else if l.side.right > l.side.left {
        // the WinRust styles keep the compact glyph toggle
        let side_base = if side_on { mix(row3, pal().accent, 0.16) } else { row3 };
        if side_on { fill(dc, l.side, side_base, sc(8)); }
        glow(dc, SIDE, l.side, side_base, hover_of(side_base), sc(8), hot == SIDE);
        text(dc, "\u{E946}", l.side, if side_on { pal().accent } else { pal().text }, DT_CENTER);
    }
    for (k, r, g, enabled) in [(VIEW, l.view, if thumbs { "\u{E80A}" } else { "\u{E8FD}" }, true), (MORE, l.more, "\u{E712}", true)] {
        if r.right <= r.left || (native && k == VIEW) { continue; }
        if enabled { glow(dc, k, r, row3, hover_of(row3), sc(8), hot == k); }
        text(dc, g, r, if enabled { pal().text } else { off() }, DT_CENTER);
    }

    // New button with its drop-down chevron; the native command bar has a hairline between it and the file commands
    if l.new.right > l.new.left {
        glow(dc, NEW, l.new, row3, hover_of(row3), sc(8), hot == NEW);
        if native && !l.cmds.is_empty() {
            let x = l.new.right + sc(6);
            fill(dc, rc(x, l.new.top + sc(6), x + 1, l.new.bottom - sc(6)), tk.divider, 0);
        }
        SelectObject(dc, f_glyph);
        text(dc, "\u{E710}", rc(l.new.left + sc(10), l.new.top, l.new.left + sc(26), l.new.bottom), pal().text, DT_CENTER);
        if l.new.right - l.new.left > sc(36) {
            SelectObject(dc, f_txt);
            text(dc, new_label(), rc(l.new.left + sc(30), l.new.top, l.new.right - sc(20), l.new.bottom), pal().text, DT_LEFT);
            SelectObject(dc, f_small);
            text(dc, "\u{E70D}", rc(l.new.right - sc(20), l.new.top, l.new.right - sc(6), l.new.bottom), pal().dim, DT_CENTER);
            SelectObject(dc, f_glyph);
        }
    }

    for (i, r) in l.cmds.iter().enumerate() {
        glow(dc, CMD + i as i32, *r, row3, hover_of(row3), sc(8), hot == CMD + i as i32);
        text(dc, CMD_GLYPHS[i], *r, pal().text, DT_CENTER);
    }

    // address pill: accent outline while it is being edited (keep open when an external popup like Win+V/Ditto took focus)
    let edit_open = !edit.is_null() && (GetFocus() == edit || crate::edits::keep_edit_open());
    let f = hv(2000, edit_open);
    // native Explorer's address field is a #383838 rounded rectangle (4 px corner), the accent ring only while edited
    let (pr, pborder) = if native { (sc(8), if f < 0.01 { pill() } else { mix(pal().line, pal().accent, f) }) } else { (sc(18), mix(pal().line, pal().accent, f)) };
    fill(dc, l.pill, pborder, pr);
    fill(dc, rc(l.pill.left + 1, l.pill.top + 1, l.pill.right - 1, l.pill.bottom - 1), pill(), (pr - 2).max(0));
    SelectObject(dc, f_glyph);
    let searching = SEARCHING.with_borrow(|s| s.clone());
    text(dc, if recent() && !asking() { "\u{E823}" } else if searching.is_some() || asking() { "\u{E721}" } else { "\u{E838}" }, rc(l.pill.left + sc(10), l.pill.top, l.pill.left + sc(38), l.pill.bottom), mix(pal().dim, pal().accent, f), DT_CENTER);
    let sr = if let Some((chip_label, chip_w)) = scope_chip_metrics(hwnd, &dir) {
        let sr = rc((l.pill.right - sc(6) - chip_w).max(l.pill.left + sc(44)), l.pill.top + sc(5), l.pill.right - sc(6), l.pill.bottom - sc(5));
        SCOPE_RECT.set(sr);
        let chip_base = mix(pill(), pal().text, 0.08);
        fill(dc, sr, chip_base, sc(8));
        glow(dc, SCOPE, sr, chip_base, hover_of(chip_base), sc(8), hot == SCOPE);
        SelectObject(dc, f_chip);
        text(dc, &chip_label, sr, if hot == SCOPE { pal().text } else { pal().accent }, DT_CENTER);
        sr
    } else {
        let empty = rc(0, 0, 0, 0);
        SCOPE_RECT.set(empty);
        empty
    };
    // not being edited: the path as clickable parts, like Windows 11 Explorer ("C: > Users > me"); the edit box is hidden
    if !edit_open {
        let (x0, x1) = (l.pill.left + sc(40), if sr.right > sr.left { sr.left - sc(8) } else { l.pill.right - sc(24) });
        let (t, b) = (l.pill.top + sc(5), l.pill.bottom - sc(5));
        if let Some(q) = &searching {
            clear_breadcrumbs();
            SelectObject(dc, f_txt);
            text(dc, &if recent() { recent_label().to_string() } else { tf!("Результаты для «{q}»", "Results for \u{201C}{q}\u{201D}", ar: "نتائج “{q}”", ja: "「{q}」の検索結果", pt: "Resultados para \u{201C}{q}\u{201D}", zh: "“{q}”的搜索结果", es: "Resultados de «{q}»", de: "Ergebnisse für „{q}“", fr: "Résultats pour « {q} »", tr: "\u{201C}{q}\u{201D} için sonuçlar", tw: "「{q}」的搜尋結果", uk: "Результати для «{q}»", pl: "Wyniki dla „{q}”") }, rc(x0 + sc(6), l.pill.top, x1.max(x0 + sc(6)), l.pill.bottom), pal().accent, DT_LEFT);
        } else {
            paint_breadcrumbs(dc, &dir, x0, x1, t, b, hot, f_txt, f_small);
        }
    } else {
        clear_breadcrumbs();
    }

    fill(dc, rc(0, cr.bottom - 1, cr.right, cr.bottom), pal().line, 0); // hairline under the chrome
    FRAME.with(|f| f.show(wdc, &cr));
    SelectObject(dc, of);
    if BUSY.get() { winrust_common::frames::next(hwnd, 4); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}
