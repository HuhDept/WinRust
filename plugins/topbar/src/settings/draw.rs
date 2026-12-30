//! Bar settings: window painting (sidebar, search, header, scroll, and GDI frame lifecycle).

use super::*;

pub(super) fn is_xp_luna(r: &winrust_common::style::ResolvedTheme) -> bool {
    use winrust_common::style::era_variants::EraVariant::*;
    matches!(r.era_variant, Some(XpLunaBlue | XpLunaOlive | XpLunaSilver | XpRoyale | XpZune))
}

/// Dialog canvas colour from `ResolvedTheme`: uses `dialog_surface` (e.g. `#ECE9D8` in XP Luna)
/// when an era variant defines a distinct dialog surface, otherwise `r.pal.bg`.
pub(super) fn dialog_bg(r: &winrust_common::style::ResolvedTheme) -> u32 {
    let ext = &r.extended_palette;
    if r.era_variant.is_some() && ext.dialog_surface != ext.window_client {
        ext.dialog_surface.to_colorref().raw()
    } else {
        r.pal.bg
    }
}

pub(super) fn dialog_card(r: &winrust_common::style::ResolvedTheme, bg: u32) -> u32 {
    let ext = &r.extended_palette;
    if r.era_variant.is_some() && ext.dialog_surface != ext.window_client {
        let c = ext.card_default;
        if c.a == 255 {
            c.to_colorref().raw()
        } else {
            winrust_common::style::SrgbPremul8::from_rgba(c).flatten_on(winrust_common::style::ColorRef::from_raw(bg)).raw()
        }
    } else {
        card()
    }
}

/// Settings-aware fill: skips Win98 `classic::finish` bevels in XP Luna and draws 3 DIP rounded `#7F9DB9` outlines instead.
pub(super) unsafe fn sfill(dc: HDC, r: RECT, c: u32, rad: i32, xp_luna: bool) {
    if !xp_luna {
        fill(dc, r, c, rad);
        return;
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let d = if rad <= 0 { 0 } else { rad.min(sc(6)).min(w).min(h) };
    let mut g: *mut GpGraphics = null_mut();
    if d <= 0 || GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let b = CreateSolidBrush(c);
        FillRect(dc, &r, b);
        DeleteObject(b);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let (x, y, wf, hf, df) = (r.left as f32, r.top as f32, w as f32, h as f32, d as f32);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, df, df, 180.0, 90.0);
    GdipAddPathArc(path, x + wf - df, y, df, df, 270.0, 90.0);
    GdipAddPathArc(path, x + wf - df, y + hf - df, df, df, 0.0, 90.0);
    GdipAddPathArc(path, x, y + hf - df, df, df, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255), &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    if rad > 0 && w >= sc(12) && h >= sc(12) && rad < w.min(h) {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(0xFF7F_9DB9, 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

thread_local! { pub(super) static CANVAS: RefCell<crate::surface::Surface> = RefCell::default(); }
pub(super) unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(h, &mut cr);
    let (cw, ch) = (cr.right, cr.bottom);
    let mut canvas = CANVAS.take();
    if !canvas.resize(wdc, cw, ch, false) {
        EndPaint(h, &ps);
        return;
    }
    let dc = canvas.dc;
    winrust_common::dwrite::begin_text_frame(dc, cw, ch);
    SetBkMode(dc, TRANSPARENT as i32);
    let res = winrust_common::style::resolved();
    let xp_luna = is_xp_luna(&res);
    let mut p = res.pal;
    p.bg = dialog_bg(&res);
    let (card, side, line) = (dialog_card(&res, p.bg), mix(p.bg, p.text, 0.03), mix(p.bg, p.text, 0.1));
    let hover_c = mix(card, p.text, 0.06);
    let (face, gface) = (ui_face(), winrust_common::style::icon_face());
    let mut font = |f, px, wt| canvas.font(f, sc(px), wt);
    let (f_body, f_title, f_small, f_head, f_glyph, f_menu) = (font(face, 14, 400), font(face, 24, 600), font(face, 12, 400), font(face, 13, 600), font(gface, 15, 400), font(face, 13, 400));
    let f_gs = font(gface, 11, 400); // the menu rows' own glyph size (the flyout draws its × and chevrons at 11)
    let of = SelectObject(dc, f_body);
    let hov = POINTER.get();
    let keys = KEYS.get();
    let mut hits = Vec::new();
    ANIM.set(false);
    sfill(dc, cr, p.bg, 0, xp_luna);
    winrust_common::style::backdrop(dc, RECT { left: sc(SIDE_W), ..cr }, SCALE.get());
    sfill(dc, RECT { right: sc(SIDE_W), ..cr }, side, 0, xp_luna);
    sfill(dc, RECT { left: sc(SIDE_W), right: sc(SIDE_W) + 1, ..cr }, line, 0, xp_luna);

    // the section list
    let secs = sections();
    let nav_h = NAV_H.min((content_h(h) - NAV_TOP - 50) / secs.len() as i32); // a low window: they stay clear of the search
    for (i, (glyph, name, _)) in secs.iter().enumerate() {
        let r = RECT { left: sc(10), top: sc(NAV_TOP + nav_h * i as i32), right: sc(SIDE_W - 10), bottom: sc(NAV_TOP + nav_h * (i as i32 + 1) - 2) };
        let sel = i == SEC.get();
        if sel || over(&r, hov) {
            sfill(dc, r, if sel { line } else { mix(side, p.text, 0.05) }, sc(16), xp_luna);
        }
        if sel {
            sfill(dc, RECT { left: r.left, top: r.top + sc(10), right: r.left + sc(3), bottom: r.bottom - sc(10) }, p.accent, sc(3), xp_luna);
        }
        if sel && keys && IN_SIDE.get() {
            sfill(dc, RECT { top: r.bottom - sc(2), ..r }, p.accent, 0, xp_luna);
        }
        SelectObject(dc, f_glyph);
        text(dc, glyph, RECT { left: r.left + sc(12), right: r.left + sc(36), ..r }, if sel { p.accent } else { p.dim }, DT_CENTER);
        SelectObject(dc, f_body);
        // a name longer than its place slides inside it while it is the one on stage (or under the pointer):
        // out to the end of its room and back, clipped, so it never steps out of its area
        let tr = RECT { left: r.left + sc(46), ..r };
        let (tw, _) = text_size(dc, f_body, name);
        let name_c = if sel { p.text } else { mix(p.dim, p.text, 0.5) };
        if tw > tr.right - tr.left && (sel || over(&r, hov)) {
            let off = slide_offset(tw - (tr.right - tr.left), SLIDE.get());
            ANIM.set(true);
            let csaved = SaveDC(dc);
            IntersectClipRect(dc, tr.left, tr.top, tr.right, tr.bottom);
            text(dc, name, RECT { left: tr.left - off, right: tr.left - off + tw + sc(2), ..tr }, name_c, DT_LEFT);
            RestoreDC(dc, csaved);
        } else {
            text(dc, name, tr, name_c, DT_LEFT);
        }
        hits.push((r, Hit::Side(i)));
    }

    // the settings search, at the foot of the section list: what is typed finds a setting in every section at once
    let q = Q.with_borrow(|q| q.text.clone());
    let sb = RECT { left: sc(10), top: ch - sc(46), right: sc(SIDE_W - 10), bottom: ch - sc(10) };
    sfill(dc, sb, if SEARCH_F.get() { mix(side, p.text, 0.10) } else if over(&sb, hov) { mix(side, p.text, 0.06) } else { mix(side, p.text, 0.045) }, sc(18), xp_luna);
    SelectObject(dc, f_glyph);
    text(dc, "\u{E721}", RECT { left: sb.left + sc(8), right: sb.left + sc(34), ..sb }, if SEARCH_F.get() { p.accent } else { p.dim }, DT_CENTER);
    SelectObject(dc, f_body);
    let tx = RECT { left: sb.left + sc(40), right: sb.right - sc(10), ..sb };
    if q.is_empty() {
        text(dc, tr!("topbar.find_a_setting"), tx, p.dim, DT_LEFT);
    } else if SEARCH_F.get() {
        Q.with_borrow_mut(|q| q.draw(dc, tx));
    } else {
        text(dc, &q, tx, p.text, DT_LEFT);
    }
    hits.push((sb, Hit::Search));

    // the chosen section (or, while the search has text, what it found)
    let (cl, crt) = (sc(SIDE_W + 28), cw - sc(28));
    let (name, sub) = if q.is_empty() {
        let (_, n, s) = secs[SEC.get().min(secs.len() - 1)];
        (n, s)
    } else {
        (tr!("topbar.search_results_2"), tr!("topbar.a_click_opens_the_setting_in_its_section"))
    };
    // the reset pill hugs its icon and word, with the same air on both sides and the same gap to the title
    let reset_label = tr!("topbar.reset");
    let resets = q.is_empty() && SEC.get() != about::SECTION; // nothing to reset there
    let reset_pill = if resets { sc(32) + text_size(dc, f_small, reset_label).0 + sc(12) } else { 0 };
    let reset_w = if resets { reset_pill + sc(8) } else { 0 };
    SelectObject(dc, f_title);
    text(dc, name, RECT { left: cl, top: sc(14), right: crt - reset_w, bottom: sc(48) }, p.text, DT_LEFT);
    SelectObject(dc, f_small);
    text(dc, sub, RECT { left: cl, top: sc(46), right: crt, bottom: sc(66) }, p.dim, DT_LEFT);
    // the section's reset, at the top right corner: the first click asks (the pill turns red), the second puts
    // every setting of the section back to how a fresh install shows them. The search's list has no section.
    if resets {
        let armed = RESET_ARMED.get();
        let reset_rc = RECT { left: crt - reset_pill, top: sc(15), right: crt, bottom: sc(45) };
        let pill_c = if armed { mix(card, i18n::style::BAD, 0.18) } else if over(&reset_rc, hov) { mix(card, p.text, 0.09) } else { mix(side, p.text, 0.03) };
        sfill(dc, reset_rc, pill_c, sc(15), xp_luna);
        SelectObject(dc, f_glyph);
        text(dc, "\u{E777}", RECT { left: reset_rc.left + sc(6), right: reset_rc.left + sc(30), ..reset_rc }, if armed { i18n::style::BAD } else { p.dim }, DT_CENTER);
        SelectObject(dc, f_small);
        text(dc, reset_label, RECT { left: reset_rc.left + sc(32), right: reset_rc.right - sc(12), ..reset_rc }, if armed { i18n::style::BAD } else { mix(p.dim, p.text, 0.4) }, DT_LEFT);
        hits.push((reset_rc, Hit::Reset));
    }
    let rs = page();
    // a note wraps to the width of the content and its row grows to fit; every other row is ROW high
    SelectObject(dc, f_small);
    let mut tops = TOPS.take();
    let mut widths = MEASURED.take();
    if tops.is_empty() {
        widths = rs.iter().map(|r| match &r.kind {
            Kind::Choice(opts, _) => (text_size(dc, f_body, &r.label).0,
                opts.iter().map(|o| (text_size(dc, f_small, o).0 + sc(22)).max(sc(48))).collect()),
            _ => (0, Vec::new()),
        }).collect();
        let heights: Vec<_> = rs.iter().enumerate().map(|(i, r)| match &r.kind {
            Kind::Note => ROW.max(wrapped_h(dc, &r.label, crt - cl - sc(8)) + 20),
            Kind::Choice(_, _) if choice_wraps(crt - cl - sc(32) - if r.swatch.is_some() { sc(30) } else { 0 }, widths[i].0, &widths[i].1) => ROW + 32,
            Kind::MenuList => menu_preview_h(),
            Kind::PosPicker => 104,
            _ => ROW,
        }).collect();
        tops = row_tops(&heights);
    }
    let scroll = SCROLL.get().min(max_scroll(tops[rs.len()], (ch as f32 / SCALE.get()) as i32));
    SCROLL.set(scroll);
    let saved = SaveDC(dc);
    IntersectClipRect(dc, sc(SIDE_W) + 1, sc(TOP - 8), cw, ch);
    let y_of = |i: usize| sc(TOP + tops[i] - scroll);
    // one card behind each run of rows between captions
    let mut i = 0;
    while i < rs.len() {
        if !rs[i].live() {
            i += 1;
            continue;
        }
        let s = i;
        while i < rs.len() && rs[i].live() {
            i += 1;
        }
        sfill(dc, RECT { left: cl, top: y_of(s), right: crt, bottom: y_of(i) }, card, sc(16), xp_luna);
    }
    let row_fonts = draw_rows::RowFonts { body: f_body, small: f_small, head: f_head, glyph: f_glyph, menu: f_menu, gs: f_gs };
    draw_rows::paint_rows(dc, &rs, &tops, &widths, scroll, cl, crt, ch, card, line, hover_c, hov, keys, &row_fonts, &mut hits);
    RestoreDC(dc, saved);
    let top = sc(TOP - 8); // rows scrolled under the title take no clicks
    hits.retain(|(r, h)| matches!(h, Hit::Side(_) | Hit::Search | Hit::Reset) || r.bottom > top);
    scroll::push_hit(&mut hits, tops[rs.len()], cw, ch);
    // The wheel can put a different row under the same pointer without a WM_MOUSEMOVE.
    HOVER.set(hov.and_then(|(x, y)| pick(&hits, x, y)));
    // the autoscroll's mark: where the middle click anchored, its chevrons light in the direction it moves
    winrust_common::dwrite::finish_text_frame();
    scroll::paint(dc, cw, ch, tops[rs.len()]);
    if MID_ON.get() {
        let (ax, ay) = MIDS.get();
        let d = sc(16);
        let ar = RECT { left: ax - d, top: ay - d, right: ax + d, bottom: ay + d };
        sfill(dc, ar, line, d, xp_luna);
        sfill(dc, RECT { left: ar.left + 1, top: ar.top + 1, right: ar.right - 1, bottom: ar.bottom - 1 }, card, d - 1, xp_luna);
        let cy = (ar.top + ar.bottom) / 2;
        SelectObject(dc, f_glyph);
        text(dc, "\u{E70E}", RECT { left: ar.left, top: ar.top - sc(3), right: ar.right, bottom: cy }, if MID_V.get() < 0 { p.accent } else { p.dim }, DT_CENTER);
        text(dc, "\u{E70D}", RECT { left: ar.left, top: cy, right: ar.right, bottom: ar.bottom + sc(3) }, if MID_V.get() > 0 { p.accent } else { p.dim }, DT_CENTER);
    }
    // the slide timer runs only while a name is actually sliding (arm it or retire it once, not on every paint)
    if ANIM.get() != SLIDE_T.replace(ANIM.get()) {
        if ANIM.get() {
            SLIDE_AT.set(crate::now_ms());
            winrust_common::frames::next(h, SLIDE_TIMER);
        } else {
            KillTimer(h, SLIDE_TIMER);
        }
    }
    let seek = SEEK.replace(None).and_then(|i| match (tops.get(i), tops.get(i + 1)) {
        (Some(&t), Some(&b)) => Some(keep_visible(SCROLL.get(), t, b, content_h(h))),
        _ => None,
    });
    HITS.set(hits);
    MEASURED.set(widths);
    TOPS.set(tops);
    if let Some(to) = seek {
        if SCROLL.replace(to) != to {
            InvalidateRect(h, null(), 0); // the seeked row comes into view on the next frame
        }
    }
    BitBlt(wdc, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
    SelectObject(dc, of);
    CANVAS.set(canvas);
    EndPaint(h, &ps);
}

/// True when a Choice row's label and chips do not fit cleanly on one line, so chips wrap below the label.
pub(super) fn choice_wraps(row_w: i32, label_w: i32, natural: &[i32]) -> bool {
    let min_chips: i32 = natural.iter().map(|&w| w.min(sc(56))).sum();
    !natural.is_empty() && label_w + min_chips + sc(4) * natural.len() as i32 + sc(12) > row_w
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{Style, UserOverrides, resolve};

    #[test]
    fn bar_settings_uses_xp_dialog_surface_cream_and_skips_win98_bevels() {
        let empty = UserOverrides::default();
        let xp = resolve(Style::WinXpClassic, &empty, &empty, true);
        assert!(is_xp_luna(&xp));
        assert_eq!(dialog_bg(&xp), rgb(0xEC, 0xE9, 0xD8));
        assert_eq!(dialog_card(&xp, dialog_bg(&xp)), rgb(255, 255, 255));

        let w98 = resolve(Style::Win98, &empty, &empty, true);
        assert!(!is_xp_luna(&w98));
        assert_eq!(dialog_bg(&w98), w98.pal.bg);
    }
}
