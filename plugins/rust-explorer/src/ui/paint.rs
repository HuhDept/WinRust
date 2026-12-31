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
        buf.extend(winrust_common::bidi::display(s).encode_utf16());
        DrawTextW(dc, buf.as_ptr(), buf.len() as i32, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    });
}

/// The colour of an error: a red that reads on a light and on a dark window.
pub(crate) fn error_red() -> u32 { mix(winrust_common::style::rgb(224, 48, 48), pal().text, 0.25) }

/// High-visibility hover surface for top chrome and toolbar controls:
/// in Light mode uses the standard Windows accent highlight (`mix(base, accent, 0.22)`) so hovered/clicked
/// elements read clearly instead of washing out pale grey; in Dark mode keeps `fallback`.
pub(crate) fn chrome_hover_color(base: u32, light: bool, accent: u32, fallback: u32) -> u32 {
    if light { mix(base, accent, 0.22) } else { fallback }
}

/// High-contrast hover surface for address-bar breadcrumbs and search chips sitting on `pill()`:
/// in Light mode uses the standard Windows accent tint (`mix(base, accent, 0.24)`) instead of washing out
/// lighter than `pill()`; in Dark mode lifts cleanly toward text.
pub(crate) fn crumb_hover_color(base: u32, light: bool, accent: u32, text: u32) -> u32 {
    if light { mix(base, accent, 0.24) } else { mix(base, text, 0.14) }
}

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
    let theme = super::theme_bridge::resolve_theme();
    let accent = super::theme_bridge::selection_fill(&theme);
    let ctrl_rad = sc(super::theme_bridge::control_radius_dip(&theme) * 2);
    let (body_fam, body_px, body_w) = super::theme_bridge::body_font(&theme);
    let (cap_fam, cap_px, cap_w) = super::theme_bridge::caption_font(&theme);
    fill_rect_solid(dc, &cr, super::theme_bridge::window_bg(&theme));
    winrust_common::style::backdrop(dc, cr, sc(100) as f32 / 100.0);
    SetBkMode(dc, TRANSPARENT as i32);
    let l = layout(cr.right, labels.len());
    let hot = HOT.get();
    let light = winrust_common::style::style().light();
    let bar_hover = chrome_hover_color(pal().bg, light, accent, pal().hover);
    let (f_txt, f_glyph, f_small, f_chip) = (
        kept_font(body_px, body_w, &body_fam) as HFONT,
        kept_font(16, 400, winrust_common::style::icon_face()) as HFONT,
        kept_font(12, 400, winrust_common::style::icon_face()) as HFONT,
        kept_font(cap_px, cap_w, &cap_fam) as HFONT,
    );
    let of = SelectObject(dc, f_txt);

    // tabs
    let drag = TABDRAG.get().filter(|d| d.moved);
    for (i, t) in l.tabs.iter().enumerate() {
        if t.right <= t.left { continue; }
        let on = i == active;
        let (th, ta) = (hv(TAB + i as i32, hot == TAB + i as i32 || hot == CLOSE + i as i32), hv(TAB_ACTIVE + i as i32, on));
        let p = press_t(TAB + i as i32);
        let base = mix(mix(mix(pal().bg, bar_hover, th), pal().active, ta), pal().accent, 0.35 * p);
        let (picked, pulled) = drag.map_or((false, false), |d| (d.from == i, d.from == i && d.outside && (l.tabs.len() > 1 || !d.target.is_null())));
        // the dragged tab is dimmed in its old place (or lit while it is being pulled out into a new window)
        fill(dc, *t, if pulled { mix(base, pal().accent, 0.45) } else if picked { mix(base, pal().bg, 0.55) } else { base }, sc(8));
        if ta > 0.01 {
            let half = sc(12).min((t.right - t.left) / 2);
            let cx = (t.left + t.right) / 2;
            fill(dc, rc(cx - half, t.bottom - sc(2), cx + half, t.bottom), mix(pal().active, accent, ta), sc(2));
        }
        let close = l.close[i];
        let (mut text_r, has_spot) = tab_caption(*t, close, colors[i].is_some());
        nav_icons::draw_tab_icon(dc, hwnd, &tab_dirs[i], *t, close, colors[i], ta, f_small, &mut text_r, has_spot);
        SelectObject(dc, f_txt);
        if text_r.right > text_r.left {
            text(dc, &labels[i], rc(text_r.left, text_r.top - sc(1), text_r.right, text_r.bottom - sc(1)), mix(pal().dim, pal().text, ta.max(th)), DT_LEFT);
        }
        if l.close[i].right > 0 && (on || th > 0.05) {
            let c = l.close[i];
            let close_base = mix(pal().bg, pal().active, ta);
            glow(dc, CLOSE + i as i32, c, close_base, chrome_hover_color(close_base, light, pal().accent, pal().hover), sc(6), hot == CLOSE + i as i32);
            SelectObject(dc, f_small);
            text(dc, "\u{E711}", c, mix(pal().dim, pal().text, if hot == CLOSE + i as i32 { 1.0 } else { 0.4 }), DT_CENTER);
        }
    }
    // where a dragged tab would land: the halo in that gap (also while a tab from another explorer is over this window),
    // and a ghost of a locally dragged tab following the pointer
    let local = drag.filter(|d| !d.outside && l.tabs.len() > 1);
    if let Some(slot) = local.map(|d| d.slot).or(REMOTE_HOVER.get()) {
        let gx = tab_gap_x(&l.tabs, slot, sc(12), sc(2));
        fill(dc, rc(gx - sc(4), sc(6), gx + sc(4), sc(26)), mix(pal().bg, pal().accent, 0.28), sc(4));
    }
    if let Some(d) = local
        && let (Some(from_t), Some(from_label)) = (l.tabs.get(d.from), labels.get(d.from)) {
            let gw = (from_t.right - from_t.left).clamp(sc(76), sc(180));
            let gl = (d.x - gw / 2).clamp(sc(8), (cr.right - sc(8) - gw).max(sc(8)));
            let g = rc(gl, sc(5), gl + gw, sc(27));
            fill(dc, g, pal().accent, sc(8));
            fill(dc, rc(g.left + 1, g.top + 1, g.right - 1, g.bottom - 1), mix(pal().active, pal().accent, 0.10), sc(7));
            SelectObject(dc, f_txt);
            text(dc, from_label, rc(g.left + sc(10), g.top, g.right - sc(10), g.bottom), pal().text, DT_LEFT);
        }
    SelectObject(dc, f_small);
    for (k, r, g, enabled) in [(TABS_PREV, l.tabs_prev, "\u{E76B}", l.can_prev()), (TABS_NEXT, l.tabs_next, "\u{E76C}", l.can_next())] {
        if r.right <= r.left { continue; }
        if enabled { glow(dc, k, r, pal().bg, bar_hover, sc(6), hot == k); }
        text(dc, g, r, if enabled { mix(pal().dim, pal().text, if hot == k { 1.0 } else { 0.4 }) } else { off() }, DT_CENTER);
    }
    if l.plus.right > l.plus.left {
        glow(dc, PLUS, l.plus, pal().bg, bar_hover, sc(6), hot == PLUS);
        text(dc, "\u{E710}", l.plus, pal().dim, DT_CENTER);
    }

    // toolbar buttons
    SelectObject(dc, f_glyph);
    for (k, r, g, enabled) in [(BACK, l.back, "\u{E72B}", can_back), (FWD, l.fwd, "\u{E72A}", can_fwd), (UP, l.up, "\u{E74A}", true), (RELOAD, l.reload, "\u{E72C}", true), (SEARCH, l.search, "\u{E721}", true), (VIEW, l.view, if thumbs { "\u{E80A}" } else { "\u{E8FD}" }, true), (MORE, l.more, "\u{E712}", true)] {
        if r.right <= r.left { continue; }
        if enabled { glow(dc, k, r, pal().bg, bar_hover, ctrl_rad, hot == k); }
        text(dc, g, r, if enabled { pal().text } else { off() }, DT_CENTER);
    }
    // the details pane toggle: lit while the pane is shown
    if l.side.right > l.side.left {
        let side_on = crate::details::enabled();
        let side_base = if side_on { mix(pal().bg, pal().accent, 0.16) } else { pal().bg };
        if side_on { fill(dc, l.side, side_base, sc(8)); }
        glow(dc, SIDE, l.side, side_base, chrome_hover_color(side_base, light, pal().accent, pal().hover), sc(8), hot == SIDE);
        text(dc, "\u{E946}", l.side, if side_on { pal().accent } else { pal().text }, DT_CENTER);
    }

    // New button with its drop-down chevron
    if l.new.right > l.new.left {
        glow(dc, NEW, l.new, pal().bg, bar_hover, sc(8), hot == NEW);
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
        glow(dc, CMD + i as i32, *r, pal().bg, bar_hover, sc(8), hot == CMD + i as i32);
        text(dc, CMD_GLYPHS[i], *r, pal().text, DT_CENTER);
    }

    // address pill: accent outline while it is being edited (keep open when an external popup like Win+V/Ditto took focus)
    let edit_open = !edit.is_null() && (GetFocus() == edit || crate::edits::keep_edit_open());
    let f = hv(2000, edit_open);
    fill(dc, l.pill, mix(pal().line, pal().accent, f), sc(14));
    fill(dc, rc(l.pill.left + 1, l.pill.top + 1, l.pill.right - 1, l.pill.bottom - 1), pill(), sc(13));
    SelectObject(dc, f_glyph);
    let searching = SEARCHING.with_borrow(|s| s.clone());
    text(dc, if recent() && !asking() { "\u{E823}" } else if searching.is_some() || asking() { "\u{E721}" } else { "\u{E838}" }, rc(l.pill.left + sc(7), l.pill.top, l.pill.left + sc(33), l.pill.bottom), mix(pal().dim, pal().accent, f), DT_CENTER);
    let sr = if let Some((chip_label, chip_w)) = scope_chip_metrics(hwnd, &dir) {
        let sr = rc((l.pill.right - sc(4) - chip_w).max(l.pill.left + sc(38)), l.pill.top + sc(2), l.pill.right - sc(4), l.pill.bottom - sc(2));
        SCOPE_RECT.set(sr);
        let chip_base = mix(pill(), pal().text, 0.08);
        fill(dc, sr, chip_base, sc(8));
        glow(dc, SCOPE, sr, chip_base, crumb_hover_color(chip_base, light, pal().accent, pal().text), sc(8), hot == SCOPE);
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
        let (x0, x1) = (l.pill.left + sc(34), if sr.right > sr.left { sr.left - sc(6) } else { l.pill.right - sc(24) });
        let (t, b) = (l.pill.top + sc(2), l.pill.bottom - sc(2));
        if let Some(q) = &searching {
            clear_breadcrumbs();
            SelectObject(dc, f_txt);
            text(dc, &if recent() { recent_label().to_string() } else { trf!("rust_explorer.results_for", q = q) }, rc(x0 + sc(6), l.pill.top, x1.max(x0 + sc(6)), l.pill.bottom), pal().accent, DT_LEFT);
        } else {
            paint_breadcrumbs(dc, &dir, x0, x1, t, b, hot, f_txt, f_small);
        }
    } else {
        clear_breadcrumbs();
    }

    if win11_chrome() {
        let y = sc(CHROME_H - 2);
        fill(dc, rc(0, y, cr.right, y + 1), pal().line, 0);
    }
    fill(dc, rc(0, cr.bottom - 1, cr.right, cr.bottom), pal().line, 0); // hairline under the chrome
    FRAME.with(|f| f.show(wdc, &cr));
    SelectObject(dc, of);
    if BUSY.get() { winrust_common::frames::next(hwnd, 4); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_mode_chrome_and_crumb_hover_use_visible_accent_tint() {
        let r = |c: u32| (c & 0xFF) as i32;
        let b = |c: u32| ((c >> 16) & 0xFF) as i32;
        let win11_accent = winrust_common::style::rgb(0, 103, 192);
        let light_pill = winrust_common::style::rgb(229, 229, 229);
        let light_bg = winrust_common::style::rgb(243, 243, 243);
        let light_crumb = crumb_hover_color(light_pill, true, win11_accent, winrust_common::style::rgb(26, 26, 26));
        assert!(b(light_crumb) - r(light_crumb) >= 35 && r(light_crumb) <= r(light_pill) - 40);

        let light_bar = chrome_hover_color(light_bg, true, win11_accent, winrust_common::style::rgb(234, 234, 234));
        assert!(b(light_bar) - r(light_bar) >= 35);

        let dark_crumb = crumb_hover_color(0x0020_2020, false, winrust_common::style::rgb(96, 205, 255), 0x00F3_F3F3);
        assert!(r(dark_crumb) >= r(0x0020_2020) + 20);
        assert_eq!(chrome_hover_color(0x0020_2020, false, winrust_common::style::rgb(96, 205, 255), 0x002A_2A2A), 0x002A_2A2A);
    }
}
