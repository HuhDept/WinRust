use crate::*;

pub(crate) unsafe fn paint(h: HWND) {
    ensure_icons(h);
    let v = st(|s| View {
        scale: s.scale,
        fonts: s.fonts,
        text: s.text.clone(),
        query: String::from_utf16_lossy(&s.text),
        top: s.top,
        rows: s.results.iter().enumerate().skip(s.top).take(drives::rows(s)).map(|(i, p)| {
            let (a, mut b) = if s.run { run_labels(p, s.run_src.get(i).copied()) } else { labels(p) };
            if !s.run && winrust_common::search::is_pinned(&s.pins, p) {
                b = format!("{}  \u{00B7}  {b}", winrust_common::tr!("rust_search.pinned"));
            }
            (a, b, s.icons.get(p).copied().unwrap_or(0), quick::split(p).map_or(String::new(), |q| q.2.to_string()))
        }).collect(),
        total: s.results.len(),
        notice: drives::notice(s),
        sel_f: s.sel_f,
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
        menu_f: s.menu.as_ref().map_or(1.0, |m| m.f),
        menu_items: s.menu.as_ref().map(|m| m.items.clone()).unwrap_or_default(),
        menu_pinned: !s.run && s.menu.as_ref().is_some_and(|m| start_pinned(&m.path)),
        menu_search_pinned: !s.run && s.menu.as_ref().is_some_and(|m| winrust_common::search::is_pinned(&s.pins, &m.path)),
        purge: purge_view(s),
        run: s.run,
        recent: s.recent,
        folder: s.results.get(s.sel).is_some_and(|r| has_folder(r)),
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

// The card animates its height, selection and menu: reuse one offscreen picture instead of making a window-sized
// bitmap for every frame of a fade or a glide.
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

pub(crate) unsafe fn draw(dc: HDC, w: i32, hgt: i32, v: &View) {
    let s = v.scale;
    let p = |x: i32| (x as f32 * s).round() as i32;
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, 0, 0, w, hgt, n_bg());

    let top = if v.history.is_empty() { 0 } else { p(editor::HISTORY_H) };
    let (rows_top, row_h) = (top + p(INPUT_H + PAD), ROW_H as f32 * s);
    let nrows = v.rows.len();
    let (fx, fy, fw, fh) = (p(FIELD_X), top + p(FIELD_Y), w - 2 * p(FIELD_X), p(FIELD_H));

    // Fluent shapes first, text on top: a 1 px frame around the rounded surface, history chips, the search box,
    // the selected row pill with its accent indicator, the slim scrollbar and the drive notice.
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
    if nrows > 0 && v.purge.is_none() {
        let y = rows_top as f32 + v.sel_f * row_h;
        round_rect(g, p(PAD) as f32, y + 1.0 * s, (w - 2 * p(PAD)) as f32, row_h - 2.0 * s, 4.0 * s, n_sel());
        round_rect(g, p(PAD + 2) as f32, y + row_h / 2.0 - 8.0 * s, 3.0 * s, 16.0 * s, 1.5 * s, n_accent());
    }
    if v.purge.is_none() && let Some((pos, len)) = scroll_thumb(v.top, nrows, v.total) {
        let track_top = rows_top as f32 + 6.0 * s;
        let track_h = nrows as f32 * row_h - 12.0 * s;
        round_rect(g, (w - p(PAD + 5)) as f32, track_top + track_h * pos, 3.0 * s, (track_h * len).max(16.0 * s), 1.5 * s, n_scroll());
    }
    if let Some((r, _)) = &v.notice {
        round_rect(g, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, 4.0 * s, n_chip());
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
    if nrows == 0 {
        if !v.text.is_empty() {
            // Fluent empty state: a grey glyph above the message, centred in the first row slot.
            let cy = rows_top + row_h as i32 / 2;
            text(dc, v.fonts[F_ICON], n_faint(), RECT { left: p(PAD), top: cy - p(22), right: w - p(PAD), bottom: cy - p(1) }, "\u{E721}", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            text(dc, v.fonts[F_NAME], n_dim(), RECT { left: p(PAD), top: cy - p(1), right: w - p(PAD), bottom: cy + p(21) }, winrust_common::tr!("rust_search.no_results"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
        return;
    }

    for (i, (name, sub, icon, glyph)) in v.rows.iter().enumerate() {
        let y0 = rows_top + (i as f32 * row_h) as i32;
        let isz = p(ROW_ICON);
        let ix = p(PAD + 14);
        if !glyph.is_empty() {
            text(dc, v.fonts[F_ICON], n_accent(), RECT { left: ix, top: y0, right: ix + isz, bottom: y0 + row_h as i32 }, glyph, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        } else if *icon != 0 {
            DrawIconEx(dc, ix, y0 + (row_h as i32 - isz) / 2, *icon as _, isz, isz, 0, null_mut(), DI_NORMAL);
        }
        let (left, right) = (p(PAD + 14 + ROW_ICON + 12), w - p(PAD + 12));
        let title = RECT { left, top: y0 + p(4), right, bottom: y0 + p(24) };
        if !draw_title(dc, v, name, title) {
            text(dc, v.fonts[F_NAME], n_text(), title, name, DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        text(dc, v.fonts[F_PATH], n_dim(), RECT { left, top: y0 + p(23), right, bottom: y0 + p(41) }, sub, DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    let foot_y = rows_top + (nrows as f32 * row_h) as i32;
    fill(dc, p(PAD + 8), foot_y + 1, w - p(PAD + 8), foot_y + 2, n_divider());
    let more = if v.total > nrows { format!("   \u{2022}   {}", if v.recent { items_text(v.total) } else { results_text(v.total) }) } else { String::new() };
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
        // open: fade out of the card and rise a little into place; nothing extra is kept in memory for it
        let f = v.menu_f.clamp(0.0, 1.0);
        let t = t + ((1.0 - f) * 6.0 * s).round() as i32;
        let fade = |c: Rgb| cr(mixc(rgb(n_bg()), rgb(c), f));
        let (border, bg, hot_bg) = (fade(n_menu_border()), fade(n_menu_bg()), fade(n_menu_hot()));
        let mut g: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        round_rect(g, l as f32, t as f32, mw as f32, (mh.max(1)) as f32, 8.0 * s, border);
        round_rect(g, (l + 1) as f32, (t + 1) as f32, (mw - 2) as f32, (mh - 2).max(1) as f32, 7.0 * s, bg);
        round_rect(g, (l + pad) as f32, (t + pad + hot as i32 * ih) as f32, (mw - 2 * pad) as f32, ih as f32, 4.0 * s, hot_bg);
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
            let c = if !v.run && item == menu_labels().len() - 1 { fade(n_danger()) } else { fade(n_text()) };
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
fn has_folder(row: &str) -> bool {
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
