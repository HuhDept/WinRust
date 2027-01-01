use crate::*;

pub(crate) unsafe fn paint(h: HWND) {
    ensure_icons(h);
    let v = st(|s| {
        let p = |v: i32| (v as f32 * s.scale).round() as i32;
        let rows_top = p(history_h(s) + INPUT_H + PAD);
        let ch = content_h(s);
        let win = lines::window(&s.lines, s.top, drives::rows(s), ch);
        let entries: Vec<EntryV> = win.iter().map(|sh| {
            let (y, h) = (rows_top + p(sh.y), p(sh.h));
            match &s.lines[sh.line] {
                lines::Line::Header(t) => EntryV { y, h, kind: EntryKind::Header(t.clone()) },
                lines::Line::Row(i) => {
                    let path = &s.results[*i];
                    let (title, mut sub) = if s.run { run_labels(path, s.run_src.get(*i).copied()) } else { labels(path) };
                    if !s.run && winrust_common::search::is_pinned(&s.pins, path) {
                        sub = format!("{}  \u{00B7}  {}", winrust_common::tr!("rust_search.pinned"), sub);
                    }
                    let glyph = quick::split(path).map_or(String::new(), |q| q.2.to_string());
                    EntryV { y, h, kind: EntryKind::Row { title, sub, icon: s.icons.get(path).copied().unwrap_or(0), glyph } }
                }
            }
        }).collect();
        let selected = win.iter().find(|sh| s.lines[sh.line] == lines::Line::Row(s.sel)).map(|sh| (rows_top + p(sh.y), p(sh.h)));
        let scroll = if s.results.is_empty() || s.purge.is_some() {
            None
        } else {
            let (first, visible, total) = lines::scroll_state(&s.lines, s.top, drives::rows(s), ch);
            scroll_thumb(first, visible, total)
        };
        // the details pane: the selected result (Windows' type name, size, date and folder) plus its big icon or glyph
        let (detail, detail_icon, detail_glyph): (Option<detail::Details>, isize, String) = if s.results.is_empty() || s.purge.is_some() {
            (None, 0, String::new())
        } else if let Some(path) = s.results.get(s.sel) {
            let glyph = quick::split(path).map_or(String::new(), |q| q.2.to_string());
            let d = detail::describe(path, s.run, s.types.get(path).map(String::as_str));
            let icon = if glyph.is_empty() { s.icons.get(path).copied().unwrap_or(0) } else { 0 };
            (Some(d), icon, glyph)
        } else {
            (None, 0, String::new())
        };
        View {
            scale: s.scale,
            fonts: s.fonts,
            text: s.text.clone(),
            query: String::from_utf16_lossy(&s.text),
            content_h: ch,
            entries,
            selected,
            scroll,
            detail,
            detail_icon,
            detail_glyph,
            total: s.results.len(),
            notice: drives::notice(s),
            caret: s.caret,
            cursor: s.cursor(),
            range: s.range(),
            offset: s.edit.offset,
            composing: s.edit.composing.as_ref().map_or(0..0, |c| c.shown.clone()),
            history: if s.run { Vec::new() } else { s.edit.history.clone() },
            renaming: s.rename.is_some(),
            menu: s.menu.as_ref().map(|m| {
                let (l, t, ..) = menu_rect(s, m);
                (l, t, m.hot, m.len)
            }),
            menu_items: s.menu.as_ref().map(|m| m.items.clone()).unwrap_or_default(),
            menu_pinned: !s.run && s.menu.as_ref().is_some_and(|m| start_pinned(&m.path)),
            menu_search_pinned: !s.run && s.menu.as_ref().is_some_and(|m| winrust_common::search::is_pinned(&s.pins, &m.path)),
            purge: purge_view(s),
            run: s.run,
            recent: s.recent,
            folder: s.results.get(s.sel).is_some_and(|r| has_folder(r)),
        }
    });
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let (w, hgt) = (rc.right, rc.bottom);
    let mem = FRAME.with(|f| f.get(dc, w, hgt));
    if mem.is_null() {
        EndPaint(h, &ps);
        return;
    }
    // Native Windows 11 chrome text is drawn with grayscale antialiasing (as WinUI does), not subpixel ClearType.
    let _gray = winrust_common::dwrite::grayscale_scope(true);
    draw(mem, w, hgt, &v);
    FRAME.with(|f| f.show(dc, &rc));
    EndPaint(h, &ps);
}

// The card keeps one offscreen picture of its size: every change (a new list, a new height) is drawn once and copied.
thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });

pub(crate) unsafe fn fill(dc: HDC, l: i32, t: i32, r: i32, b: i32, c: Rgb) {
    let br = CreateSolidBrush(rgb(c));
    FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, br);
    DeleteObject(br);
}

pub(crate) unsafe fn round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
    let r = r.max(0.5); // a hair of a radius: zero-size arcs would drop the whole shape
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    let d = (r * 2.0).min(w).min(h);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut b: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c), &mut b);
    GdipFillPath(g, b as *mut GpBrush, path);
    GdipDeleteBrush(b as *mut GpBrush);
    GdipDeletePath(path);
}

pub(crate) unsafe fn text(dc: HDC, font: isize, c: Rgb, mut r: RECT, s: &str, flags: u32) {
    let color = rgb(c); // COLORREF 0x00BBGGRR, the convention dwrite::draw_text expects
    let old = SelectObject(dc, font as _);
    SetTextColor(dc, color);
    if flags & DT_PATH_ELLIPSIS == 0 {
        // DirectWrite rasterises CJK variable fonts (Noto Serif SC VF) with proper AA and weight;
        // draw_text falls back to GDI DrawTextW itself if Direct2D/DirectWrite is unavailable.
        winrust_common::dwrite::draw_text(dc, s, r, color, flags | DT_NOPREFIX);
    } else {
        // DT_PATH_ELLIPSIS is a GDI-only flag: keep the original DrawTextW path for those lines.
        let w: Vec<u16> = s.encode_utf16().collect();
        DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut r, flags | DT_NOPREFIX);
    }
    SelectObject(dc, old);
}

/// Result title with the typed letters highlighted in the accent colour (as Windows search highlights matches).
/// Each run is placed by character offsets measured with the same font (as the caret is). A title that does not fit
/// the row keeps the plain ellipsised line (a hand-cut line would lose the ellipsis); `false` means nothing was drawn.
unsafe fn draw_title(dc: HDC, v: &View, name: &str, area: RECT) -> bool {
    let ranges = match_ranges(name, &v.query);
    if ranges.is_empty() || area.right - area.left < 8 {
        return false;
    }
    let units: Vec<u16> = name.encode_utf16().collect();
    let widths = editor::positions(dc, v.fonts[F_NAME], &units);
    if widths[units.len()] > area.right - area.left - 2 {
        return false;
    }
    let run = |from: usize, to: usize, c: Rgb| {
        if to <= from {
            return;
        }
        let text_run = String::from_utf16_lossy(&units[from..to]);
        let r = RECT { left: area.left + widths[from], right: area.left + widths[to] + 2, ..area };
        text(dc, v.fonts[F_NAME], c, r, &text_run, DT_SINGLELINE | DT_NOCLIP);
    };
    let mut from = 0usize;
    for (start, end) in ranges {
        run(from, start, n_text());
        run(start, end, n_accent());
        from = end;
    }
    run(from, units.len(), n_text());
    true
}

fn px_rect(p: &dyn Fn(i32) -> i32, r: RECT) -> RECT {
    RECT { left: p(r.left), top: p(r.top), right: p(r.right), bottom: p(r.bottom) }
}

pub(crate) unsafe fn draw(dc: HDC, w: i32, hgt: i32, v: &View) {
    let s = v.scale;
    let p = |x: i32| (x as f32 * s).round() as i32;
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, 0, 0, w, hgt, n_bg());

    let top = if v.history.is_empty() { 0 } else { p(editor::HISTORY_H) };
    let rows_top = top + p(INPUT_H + PAD);
    let list_w = p(LIST_W);
    let (fx, fy, fw, fh) = (p(FIELD_X), top + p(FIELD_Y), w - 2 * p(FIELD_X), p(FIELD_H));
    let has_results = v.purge.is_none() && v.detail.is_some();

    // Fluent shapes first, text on top: frame and surface, history chips, search box with its focus rule, the selected
    // row pill, the slim scrollbar, the details pane tile and buttons, the drive notice.
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    round_rect(g, 0., 0., w as f32, hgt as f32, RADIUS as f32 * s, n_border());
    round_rect(g, 1., 1., (w - 2) as f32, (hgt - 2) as f32, (RADIUS as f32 * s - 1.).max(1.), n_bg());
    for i in 0..v.history.len() {
        let rc = chip(i, v.history.len(), s);
        round_rect(g, rc.left as f32, rc.top as f32, (rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32, 4.0 * s, n_chip());
    }
    round_rect(g, fx as f32, fy as f32, fw as f32, fh as f32, FIELD_RADIUS as f32 * s, n_field());
    if v.purge.is_none() {
        // WinUI TextBox focus: a 2 px accent rule along the bottom edge of the field (the card is always focused).
        round_rect(g, (fx + p(1)) as f32, (fy + fh - p(2)) as f32, (fw - 2 * p(1)) as f32, p(2) as f32, 1.0 * s, n_field_line());
    }
    if has_results && let Some((sy, sh)) = v.selected {
        round_rect(g, p(PAD) as f32, (sy + 1) as f32, (list_w - 2 * p(PAD)) as f32, (sh - 2) as f32, 4.0 * s, n_sel());
        round_rect(g, p(PAD + 2) as f32, (sy + sh / 2) as f32 - 8.0 * s, 3.0 * s, 16.0 * s, 1.5 * s, n_accent());
    }
    let content_bottom = rows_top + p(v.content_h);
    if let Some(d) = &v.detail {
        let tile = px_rect(&p, detail::tile_rect());
        if tile.top < content_bottom {
            round_rect(g, tile.left as f32, tile.top as f32, (tile.right - tile.left) as f32, (tile.bottom - tile.top) as f32, 8.0 * s, n_chip());
        }
        for (act, r) in detail::buttons(d.has_folder) {
            let r = px_rect(&p, r);
            if r.top >= content_bottom {
                continue;
            }
            let fillc = match act {
                detail::PaneAction::Open => n_accent(),
                detail::PaneAction::Folder => n_chip(),
            };
            round_rect(g, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, 4.0 * s, fillc);
        }
    }
    GdipDeleteGraphics(g);
    if let Some((r, label)) = &v.notice {
        text(dc, v.fonts[F_PATH], n_text(), RECT { left: r.left + p(16), right: r.right - p(16), ..*r }, label, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    // history chips
    for (i, item) in v.history.iter().enumerate() {
        let mut rc = chip(i, v.history.len(), s);
        InflateRect(&mut rc, -p(8), 0);
        text(dc, v.fonts[F_PATH], n_text(), rc, item, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    // search box: glyph, then the text / placeholder, selection, caret inside the field
    let mid = fy + fh / 2;
    let (glyph, gc) = if v.run { ("\u{E756}", n_accent()) } else { ("\u{E721}", n_dim()) }; // Run mode: a prompt, not a magnifier
    text(dc, v.fonts[F_ICON], gc, RECT { left: p(FIELD_X + 12), top: fy, right: p(FIELD_X + 12) + p(16), bottom: fy + fh }, glyph, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    let area = RECT { left: p(INPUT_TEXT_X), top: fy, right: w - p(FIELD_X + 12), bottom: fy + fh };
    let shown = String::from_utf16_lossy(&v.text);
    if v.text.is_empty() {
        let hint = if v.run { winrust_common::tr!("rust_search.type_a_program_folder_document") } else { winrust_common::tr!("rust_search.files_apps_commands_mods_opens") };
        text(dc, v.fonts[F_INPUT], n_dim(), area, hint, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    } else {
        let widths = editor::positions(dc, v.fonts[F_INPUT], &v.text);
        let saved = SaveDC(dc);
        IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
        let origin = area.left - v.offset;
        if !v.range.is_empty() {
            fill(dc, origin + widths[v.range.start], mid - p(12), origin + widths[v.range.end], mid + p(12), n_input_sel());
        }
        // BindDC does not reliably honour GDI IntersectClipRect, so clip to `area` explicitly
        // when the scrolled input starts left of the visible field.
        let old_font = SelectObject(dc, v.fonts[F_INPUT] as _);
        let _ = winrust_common::dwrite::draw_text_clipped(
            dc,
            &shown,
            RECT { left: origin, ..area },
            area,
            rgb(n_text()),
            DT_SINGLELINE | DT_VCENTER | DT_NOCLIP | DT_NOPREFIX,
        );
        SelectObject(dc, old_font);
        if !v.run && !v.renaming {
            let count = completion(&shown);
            if count > 0 {
                text(dc, v.fonts[F_INPUT], n_faint(), RECT { left: origin + widths[v.text.len()] + p(4), ..area }, &")".repeat(count), DT_SINGLELINE | DT_VCENTER);
            }
        }
        if !v.composing.is_empty() {
            fill(dc, origin + widths[v.composing.start], mid + p(12), origin + widths[v.composing.end], mid + p(13), n_text()); // underlined until confirmed
        }
        let at = origin + widths[v.cursor];
        if v.caret && v.range.is_empty() {
            fill(dc, at, mid - p(10), at + p(2), mid + p(10), n_accent());
        }
        RestoreDC(dc, saved);
    }
    if v.text.is_empty() && v.caret {
        fill(dc, p(INPUT_TEXT_X), mid - p(10), p(INPUT_TEXT_X) + p(2), mid + p(10), n_accent());
    }

    if let Some(pv) = &v.purge {
        return draw_purge(dc, w, v, pv);
    }
    if v.entries.is_empty() {
        // No results: a grey glyph above the message, centred in the empty-state area (no details pane, no footer).
        if !v.text.is_empty() {
            let mid = rows_top + p(EMPTY_H) / 2;
            text(dc, v.fonts[F_ICON], n_faint(), RECT { left: p(PAD), top: mid - p(24), right: w - p(PAD), bottom: mid - p(2) }, "\u{E721}", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            text(dc, v.fonts[F_NAME], n_dim(), RECT { left: p(PAD), top: mid - p(1), right: w - p(PAD), bottom: mid + p(21) }, winrust_common::tr!("rust_search.no_results"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
        return;
    }

    // ---- the result list (left pane) ----
    let content_top = rows_top;
    let ix = p(PAD + 14);
    let isz = p(ROW_ICON);
    let text_left = p(PAD + 14 + ROW_ICON + 12);
    let text_right = list_w - p(14);
    for e in &v.entries {
        match &e.kind {
            EntryKind::Header(t) => {
                text(dc, v.fonts[F_STRONG], n_text(), RECT { left: p(PAD + 14), top: e.y, right: text_right, bottom: e.y + e.h }, t, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
            }
            EntryKind::Row { title, sub, icon, glyph } => {
                let y0 = e.y;
                if !glyph.is_empty() {
                    text(dc, v.fonts[F_ICON], n_accent(), RECT { left: ix, top: y0, right: ix + isz, bottom: y0 + e.h }, glyph, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                } else if *icon != 0 {
                    DrawIconEx(dc, ix, y0 + (e.h - isz) / 2, *icon as _, isz, isz, 0, null_mut(), DI_NORMAL);
                }
                let title_rect = RECT { left: text_left, top: y0 + p(8), right: text_right, bottom: y0 + p(29) };
                if !draw_title(dc, v, title, title_rect) {
                    text(dc, v.fonts[F_NAME], n_text(), title_rect, title, DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                text(dc, v.fonts[F_PATH], n_dim(), RECT { left: text_left, top: y0 + p(28), right: text_right, bottom: y0 + p(47) }, sub, DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
    }
    if let Some((pos, len)) = v.scroll {
        let track_top = content_top + p(6);
        let track_h = p(v.content_h) - p(12);
        // the thumb is a tiny rounded bar at the right edge of the list pane
        let mut g: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        round_rect(g, p(LIST_W - PAD - 5) as f32, track_top as f32 + track_h as f32 * pos, 3.0 * s, (track_h as f32 * len).max(16.0 * s), 1.5 * s, n_scroll());
        GdipDeleteGraphics(g);
    }

    // ---- the details pane (right) ----
    let rows_top_px = rows_top;
    fill(dc, list_w, rows_top_px, list_w + 1, content_bottom, n_divider());
    if let Some(d) = &v.detail {
        let tile = px_rect(&p, detail::tile_rect());
        if tile.top < content_bottom {
            if v.detail_icon != 0 {
                let isz = p(36);
                DrawIconEx(dc, (tile.left + tile.right - isz) / 2, (tile.top + tile.bottom - isz) / 2, v.detail_icon as _, isz, isz, 0, null_mut(), DI_NORMAL);
            } else if !v.detail_glyph.is_empty() {
                text(dc, v.fonts[F_ICON_BIG], n_accent(), tile, &v.detail_glyph, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            }
        }
        let name = px_rect(&p, detail::name_rect());
        if name.top < content_bottom {
            text(dc, v.fonts[F_TILE], n_text(), name, &d.title, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
        }
        let kind = px_rect(&p, detail::kind_rect());
        if kind.top < content_bottom {
            text(dc, v.fonts[F_PATH], n_dim(), kind, &d.kind, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS);
        }
        for (act, r) in detail::buttons(d.has_folder) {
            let r = px_rect(&p, r);
            if r.top >= content_bottom {
                continue;
            }
            let (label, c) = match act {
                detail::PaneAction::Open => (winrust_common::tr!("rust_search.open"), n_on_accent()),
                detail::PaneAction::Folder => (winrust_common::tr!("rust_search.show_in_folder"), n_text()),
            };
            text(dc, v.fonts[F_STRONG], c, r, label, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
        let prop_left = p(detail::inner_left());
        let prop_right = p(detail::inner_right());
        for (i, (label, value)) in d.rows.iter().enumerate() {
            let y = p(detail::prop_top(d.has_folder) + i as i32 * detail::PROP_ROW);
            if y + p(detail::PROP_ROW) - p(4) > content_bottom {
                break; // the pane is clipped on a short screen, never drawn over the footer
            }
            let row = RECT { top: y, bottom: y + p(detail::PROP_ROW), ..RECT::default() };
            text(dc, v.fonts[F_PATH], n_dim(), RECT { left: prop_left, right: prop_left + p(78), ..row }, label, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
            if label == winrust_common::tr!("rust_search.location") {
                text(dc, v.fonts[F_PATH], n_text(), RECT { left: prop_left + p(82), right: prop_right, ..row }, value, DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_PATH_ELLIPSIS);
            } else {
                text(dc, v.fonts[F_PATH], n_text(), RECT { left: prop_left + p(82), right: prop_right, ..row }, value, DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_END_ELLIPSIS);
            }
        }
    }

    // ---- footer: the key hints and the result count, under a hairline across the whole card ----
    let foot_y = rows_top + p(v.content_h);
    fill(dc, p(PAD + 8), foot_y + 1, w - p(PAD + 8), foot_y + 2, n_divider());
    let more = format!("   \u{2022}   {}", if v.recent { items_text(v.total) } else { results_text(v.total) });
    text(
        dc,
        v.fonts[F_HINT],
        n_faint(),
        RECT { left: p(PAD + 12), top: foot_y + p(2), right: w - p(PAD + 12), bottom: foot_y + p(FOOT_H) },
        &if v.run {
            winrust_common::tr!("rust_search.run_ctrl_shift_as_administrator").to_string()
        } else if v.renaming {
            winrust_common::tr!("rust_search.type_the_new_name_rename").to_string()
        } else {
            let hint = search_hint(
                winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchUp),
                winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchDown),
                winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchMenu),
                &more,
            );
            let hint = if v.folder { hint } else { without_folder_hint(hint) };
            if v.recent {
                format!("{}   \u{00B7}   {hint}", winrust_common::tr!("rust_search.recent"))
            } else {
                hint
            }
        },
        DT_SINGLELINE | DT_VCENTER,
    );

    if let Some((l, t, hot, len)) = v.menu {
        let (mw, pad, ih) = (p(MENU_W), p(MENU_PAD), p(MENU_ITEM_H));
        let mh = pad * 2 + len as i32 * ih;
        let mut g: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        round_rect(g, l as f32, t as f32, mw as f32, mh.max(1) as f32, 8.0 * s, n_menu_border());
        round_rect(g, (l + 1) as f32, (t + 1) as f32, (mw - 2) as f32, (mh - 2).max(1) as f32, 7.0 * s, n_menu_bg());
        round_rect(g, (l + pad) as f32, (t + pad + hot as i32 * ih) as f32, (mw - 2 * pad) as f32, ih as f32, 4.0 * s, n_menu_hot());
        GdipDeleteGraphics(g);
        for (i, &item) in v.menu_items.iter().enumerate().take(len) {
            let label = menu_labels()[item];
            let label = if item == 4 && v.menu_pinned {
                winrust_common::tr!("rust_search.remove_from_start")
            } else if item == 5 && v.menu_search_pinned {
                winrust_common::tr!("rust_search.unpin_from_search")
            } else {
                label
            };
            let y0 = t + pad + i as i32 * ih;
            let c = if !v.run && item == menu_labels().len() - 1 { n_danger() } else { n_text() };
            text(dc, v.fonts[F_NAME], c, RECT { left: l + pad + p(12), top: y0, right: l + mw - pad - p(8), bottom: y0 + ih }, label, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }
}

/// Footer hint in Search mode: the configurable up/down and context-menu keys, plus the result count.
/// Every language keeps the five parts in this order, five spaces apart (see [`without_folder_hint`]).
pub(crate) fn search_hint(up: winrust_common::shortcuts::Shortcut, down: winrust_common::shortcuts::Shortcut, menu: winrust_common::shortcuts::Shortcut, more: &str) -> String {
    winrust_common::trf!("rust_search.select_open_ctrl_folder_menu", up.display(),
        down.display(),
        menu.display(),
        more)
}

/// Whether Ctrl+Enter shows `row` in its folder: Apps folder entries and instant rows have none.
pub(crate) fn has_folder(row: &str) -> bool {
    winrust_common::apps::id_of(row).is_none() && quick::split(row).is_none()
}

/// [`search_hint`] without its third part, the Ctrl+↵ folder key.
fn without_folder_hint(hint: String) -> String {
    const GAP: &str = "     ";
    let mut parts: Vec<&str> = hint.split(GAP).collect();
    if parts.len() != 5 || !parts[2].contains("+\u{21B5}") { return hint; }
    parts.remove(2);
    parts.join(GAP)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::shortcuts::{Action, MOD_ALT, NONE, Shortcut, defaults};

    #[test]
    fn footer_hint_drops_the_folder_key_for_rows_without_one() {
        assert!(has_folder(r"C:\Docs\a.txt"));
        assert!(!has_folder(r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"));
        assert!(!has_folder(&quick::row("t", "s", "g", "copy:4")));
        let t = defaults();
        let hint = search_hint(t[Action::SearchUp as usize], t[Action::SearchDown as usize], t[Action::SearchMenu as usize], "   •   12");
        let short = without_folder_hint(hint.clone());
        assert!(hint.contains("+\u{21B5}") && !short.contains("+\u{21B5}"), "{short}");
        assert!(short.contains("Shift+Enter") && short.ends_with("12"), "{short}");
        let de = "a/b auswählen     ↵ öffnen     Strg+↵ Ordner     F12 Menü     Esc schließen";
        assert_eq!(without_folder_hint(de.into()), "a/b auswählen     ↵ öffnen     F12 Menü     Esc schließen");
    }

    #[test]
    fn footer_hint_shows_configured_nav_shortcuts() {
        let t = defaults();
        let hint = search_hint(t[Action::SearchUp as usize], t[Action::SearchDown as usize], t[Action::SearchMenu as usize], "");
        assert!(hint.contains("Ctrl+K/Ctrl+J"), "{hint}");
        assert!(hint.contains("Shift+Enter"), "{hint}");
        let up = Shortcut::new(MOD_ALT, 0x57);
        let down = NONE;
        let menu = Shortcut::new(0, 0x7B); // F12
        let hint = search_hint(up, down, menu, "   •   12");
        assert!(hint.contains("Alt+W"), "{hint}");
        assert!(hint.contains("F12"), "{hint}");
        assert!(hint.contains("12"), "{hint}");
        assert!(!hint.contains("Ctrl+K/Ctrl+J"), "the old defaults must not show after a remap: {hint}");
        assert!(!hint.contains("Shift+Enter"), "the old defaults must not show after a remap: {hint}");
    }
}
