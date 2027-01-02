//! Custom rounded thumbnail cards (`LV_VIEW_ICON`) with real clickable marquee gutters between items
//! and seamless untruncated expanded labels for focused selected items (beyond ComCtl32's 6-line cap).
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

thread_local! {
    /// Previous expanded selected thumbnail card rect painted beyond the 2-line cell bounds, so changing
    /// selection, focus, hover, or scroll cleanly invalidates the extended area with zero ghost pixels.
    static LAST_EXPANDED: Cell<Option<(isize, RECT)>> = const { Cell::new(None) };
}

/// Invalidates any previously painted expanded thumbnail label overlay on `list`.
pub(crate) unsafe fn invalidate_expanded_label(list: HWND) {
    if let Some((prev_hwnd, prev_rect)) = LAST_EXPANDED.get()
        && prev_hwnd == list as isize
    {
        LAST_EXPANDED.set(None);
        InvalidateRect(list, &prev_rect, 0);
    }
}

/// Repaints the active expanded card (if any) when hover enters or leaves it so the whole card shifts tint uniformly.
pub(crate) unsafe fn invalidate_expanded_if_needed(list: HWND) {
    if let Some((prev_hwnd, prev_rect)) = LAST_EXPANDED.get()
        && prev_hwnd == list as isize
    {
        InvalidateRect(list, &prev_rect, 0);
    }
}

/// Visible top of a thumbnail card: in grouped icon view, skips the transparent `GROUP_HEAD_PAD` band above
/// the picture so hover/selection cards hug the actual thumbnail instead of reaching into the group heading.
pub(crate) fn thumb_card_top(base_top: i32, icon_top: i32, label_top: i32, grouped: bool) -> i32 {
    if grouped { (icon_top + sc(GROUP_HEAD_PAD) - sc(4)).max(base_top).min(label_top) } else { base_top }
}

unsafe fn item_rects(list: HWND, i: usize) -> Option<(RECT, RECT, i32)> {
    let mut bounds = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    let mut icon_rc = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
    let mut label_rc = RECT { left: LVIR_LABEL as i32, ..std::mem::zeroed() };
    if SendMessageW(list, LVM_GETITEMRECT, i, &mut bounds as *mut _ as isize) == 0
        || SendMessageW(list, LVM_GETITEMRECT, i, &mut icon_rc as *mut _ as isize) == 0
    {
        return None;
    }
    let has_lbl = SendMessageW(list, LVM_GETITEMRECT, i, &mut label_rc as *mut _ as isize) != 0 && label_rc.bottom > label_rc.top;
    let label_top = if has_lbl { label_rc.top } else { icon_rc.bottom + sc(3) };
    Some((bounds, icon_rc, label_top))
}

unsafe fn measure_wrapped_h(dc: HDC, text: &str, max_w: i32) -> i32 {
    if text.is_empty() { return 0; }
    let mut mr = rc(0, 0, max_w, 0);
    let tw = w(text);
    DrawTextW(dc, tw.as_ptr(), -1, &mut mr, DT_CALCRECT | DT_NOPREFIX | DT_CENTER);
    mr.bottom - mr.top
}

/// Paints a single `LV_VIEW_ICON` thumbnail card inside `thumb_card_rect(bounds)`, leaving real empty
/// `grid_gap_x` gutters between adjacent cards for effortless marquee drag-selection. Pre-wraps text into
/// explicit `\n`-separated lines so line 2 can never be hidden by `DT_EDITCONTROL` or 1-line native bounds.
pub(crate) unsafe fn draw_thumb_item(list: HWND, cd: &NMLVCUSTOMDRAW, grouped: bool) -> Option<LRESULT> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    if desk() || drive_tiles::on(list) || SendMessageW(list, LVM_GETVIEW, 0, 0) as u32 != LV_VIEW_ICON { return None; }
    let i = cd.nmcd.dwItemSpec;
    let main = GetParent(list);
    let item_info = ST.with(|c| {
        let mut st = c.try_borrow_mut().ok()?;
        if !st.thumbs || viewmode::compact_icon() || (this_pc(&st.dir) && !searching()) { return None; }
        let full_paths = searching() || is_home(&st.dir);
        let State { dir, rows, labels, himl, ghiml, .. } = &mut *st;
        let n = rows.len();
        let r = rows.get_mut(i)?;
        if r.hdr { return None; }
        let no_thumbs = icons_only::on();
        if !no_thumbs {
            crate::handlers::ask_picture(main, dir, r, i);
            if matches!(r.thumb, -2 | -1) { crate::handlers::look_soon(list, i); }
        }
        let target_himl = if grouped { *ghiml } else { *himl };
        let img = (!no_thumbs && r.thumb >= 0).then_some(r.thumb);
        let fallback = img.is_none().then(|| (r.icon, r.dir, (r.icon < 0).then(|| (dir.clone(), r.name.clone(), r.dir))));
        let full = display_label(&r.name, false, full_paths, r.dir);
        if labels.len() != n { labels.resize(n, String::new()); }
        let cached_short = labels[i].clone();
        let clip_state = if crate::clipcue::any() { crate::clipcue::state(&crate::exact::row_path(dir, &r.name)) } else { crate::clipcue::NONE };
        Some((target_himl, img, fallback, full, cached_short, clip_state))
    })?;
    let (target_himl, img_opt, fallback, full, mut short_label, clip_state) = item_info;
    let img = match img_opt {
        Some(idx) => idx,
        None => {
            let Some((cached, is_dir, fetch)) = fallback else { return Some(CDRF_SKIPDEFAULT as isize) };
            let sys = match fetch {
                Some((dir, name, is_dir)) => icon_soon(main, &dir, i, &name, is_dir),
                None => cached,
            };
            thumbicons::thumb_icon(main, target_himl, grouped, sys, is_dir, Some(i)).unwrap_or(I_IMAGENONE)
        }
    };

    let dc = cd.nmcd.hdc;
    let (bounds, icon_rc, top) = item_rects(list, i)?;
    if !non_empty_rect(bounds) { return Some(CDRF_SKIPDEFAULT as isize); }

    let base_card = thumb_card_rect(bounds);
    let pad_x = thumb_label_pad_x();
    let text_left = base_card.left + pad_x;
    let text_right = (base_card.right - pad_x).max(text_left + 1);
    let text_w = (text_right - text_left).max(1);
    let list_font = SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ;

    let mut text_h = 0i32;
    let saved_m = SaveDC(dc);
    if saved_m != 0 {
        SelectObject(dc, list_font);
        if short_label.is_empty() && !full.is_empty() {
            let (fitted, _, _) = wrap_thumb_text(dc, &full, text_w, Some(2));
            short_label = fitted.clone();
            let _ = ST.with(|c| c.try_borrow_mut().map(|mut st| { if let Some(slot) = st.labels.get_mut(i) { *slot = fitted; } }));
        }
        text_h = measure_wrapped_h(dc, &short_label, text_w);
        RestoreDC(dc, saved_m);
    }

    // Fit base card strictly to the 2-line label height (never inflate to ComCtl32's 6-line focused bounds,
    // which would bleed past the next group heading before draw_expanded_selected_label clips cleanly).
    let card_top = thumb_card_top(base_card.top, icon_rc.top, top, grouped);
    let card_bottom = if text_h > 0 { top + text_h + sc(4) } else { bounds.bottom };
    let clear_rc = rc(bounds.left, card_top, bounds.right, card_bottom);
    fill_rect_solid(dc, &clear_rc, listbg());

    let card = rc(base_card.left, card_top, base_card.right, card_bottom);
    let state = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) as u32;
    let sel = state & (LVIS_SELECTED | LVIS_DROPHILITED) != 0;
    let hot = ROWHOT.get() == i as isize;
    let focus = GetFocus() == list || crate::sh::menu_active_for(main as _);
    let (bg, border) = thumb_card_colors(sel, hot, focus, clip_state == crate::clipcue::COPY);
    paint_rounded_card(dc, card, bg, border);

    if target_himl != 0 && img >= 0 {
        let (mut iw, mut ih) = (0, 0);
        if ImageList_GetIconSize(target_himl as _, &mut iw, &mut ih) != 0 && iw > 0 && ih > 0 {
            let ix = icon_rc.left + ((icon_rc.right - icon_rc.left) - iw) / 2;
            let iy = icon_rc.top + ((icon_rc.bottom - icon_rc.top) - ih) / 2;
            if clip_state == crate::clipcue::CUT {
                draw_dimmed(target_himl, img, dc, ix, iy, iw, ih);
            } else {
                ImageList_Draw(target_himl as _, img, dc, ix, iy, ILD_TRANSPARENT);
            }
        }
    }

    if EDIT_ROW.get() != i as isize && !short_label.is_empty() {
        let saved = SaveDC(dc);
        if saved != 0 {
            SelectObject(dc, list_name_font(list_font as isize, hot) as HGDIOBJ);
            let mut tr = rc(text_left, top, text_right, top + text_h + sc(2));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, crate::clipcue::ink(pal().text, bg, clip_state));
            let short_w = w(&short_label);
            DrawTextW(dc, short_w.as_ptr(), -1, &mut tr, DT_NOPREFIX | DT_CENTER);
            RestoreDC(dc, saved);
        }
    }
    Some(CDRF_SKIPDEFAULT as isize)
}

unsafe fn paint_rounded_card(dc: HDC, card: RECT, bg: u32, border: Option<u32>) {
    let rad = sc(6);
    if let Some(bc) = border {
        fill(dc, card, bc, rad);
        let inner = rc(card.left + 1, card.top + 1, card.right - 1, card.bottom - 1);
        if non_empty_rect(inner) { fill(dc, inner, bg, (rad - 1).max(2)); }
    } else if bg != listbg() {
        fill(dc, card, bg, rad);
    }
}

/// Geometry plan for extending a focused, selected thumbnail's label beyond its 2-line card bounds.
#[derive(Clone, Copy)]
pub(crate) struct ExpandedLabelPlan {
    pub(crate) card: RECT,
    pub(crate) patch: RECT,
    pub(crate) text: RECT,
    pub(crate) clipped: bool,
}

/// Computes whether and how to extend a focused, selected thumbnail card when its wrapped full filename
/// exceeds two lines (`line_count > 2`).
pub(crate) fn expanded_label_plan(
    card: RECT,
    label_top: i32,
    line_count: usize,
    needed_h: i32,
    pad_x: i32,
    pad_bottom: i32,
    max_bottom: i32,
) -> Option<ExpandedLabelPlan> {
    if !non_empty_rect(card) || line_count <= 2 || needed_h <= 0 || max_bottom <= label_top + 1 { return None; }
    let desired_bottom = label_top + needed_h + pad_bottom;
    let expanded_bottom = desired_bottom.min(max_bottom).max(card.bottom.min(max_bottom));
    let clipped = desired_bottom > max_bottom;
    let exp_card = rc(card.left, card.top, card.right, expanded_bottom);
    let patch = rc(card.left, (label_top - 2).max(card.top), card.right, expanded_bottom);
    let text_left = card.left + pad_x;
    let text = rc(text_left, label_top, (card.right - pad_x).max(text_left + 1), (expanded_bottom - 2).max(label_top + 1));
    Some(ExpandedLabelPlan { card: exp_card, patch, text, clipped })
}

/// Seamlessly extends the focused, selected thumbnail card downward on `CDDS_POSTPAINT` when the complete
/// filename exceeds 2 lines (including >6 lines that ComCtl32 natively truncated, and remaining expanded
/// behind off-thread shell context menus), using the exact same `thumb_card_colors` for zero color seam.
pub(crate) unsafe fn draw_expanded_selected_label(list: HWND, dc: HDC, cr: RECT, clip: RECT, grouped: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    if desk() || EDIT_ROW.get() >= 0 || drive_tiles::on(list) || SendMessageW(list, LVM_GETVIEW, 0, 0) as u32 != LV_VIEW_ICON { return; }
    let main = GetParent(list);
    let focus = GetFocus() == list || crate::sh::menu_active_for(main as _);
    let item = SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, (LVNI_FOCUSED | LVNI_SELECTED) as isize);
    let Ok(i) = usize::try_from(item) else { return };
    let info = ST.with(|c| c.try_borrow().ok().and_then(|st| {
        if !st.thumbs || viewmode::compact_icon() || (this_pc(&st.dir) && !searching()) { return None; }
        let r = st.rows.get(i).filter(|r| !r.hdr)?;
        let full = display_label(&r.name, false, searching() || is_home(&st.dir), r.dir);
        let clip_state = if crate::clipcue::any() { crate::clipcue::state(&crate::exact::row_path(&st.dir, &r.name)) } else { crate::clipcue::NONE };
        Some((full, clip_state))
    }));
    let Some((full, clip_state)) = info else { return };
    if full.is_empty() { return; }

    let Some((bounds, icon_rc, label_top)) = item_rects(list, i) else { return };
    if !non_empty_rect(bounds) || !rects_intersect(bounds, cr) { return; }
    let base_card = thumb_card_rect(bounds);
    let card_top = thumb_card_top(base_card.top, icon_rc.top, label_top, grouped);
    let card = rc(base_card.left, card_top, base_card.right, base_card.bottom);
    let pad_x = thumb_label_pad_x();
    let text_w = (card.right - card.left - pad_x * 2).max(1);
    let list_font = SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ;

    let (wrapped, line_count, needed_h, line_h) = {
        let saved_m = SaveDC(dc);
        if saved_m == 0 { return; }
        SelectObject(dc, list_font);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        let lh = (tm.tmHeight + tm.tmExternalLeading).max(1);
        let (wrapped, count, _) = wrap_thumb_text(dc, &full, text_w, None);
        let nh = measure_wrapped_h(dc, &wrapped, text_w);
        RestoreDC(dc, saved_m);
        (wrapped, count, nh, lh)
    };

    let mut max_bottom = cr.bottom - sc(2);
    if grouped && let Some(next_top) = next_heading_top_after(list, label_top) {
        max_bottom = max_bottom.min(next_top - sc(2));
    }
    let Some(plan) = expanded_label_plan(card, label_top, line_count, needed_h, pad_x, sc(4), max_bottom) else { return };
    LAST_EXPANDED.set(Some((list as isize, plan.card)));
    if !rects_intersect(plan.patch, clip) { return; }

    let display_text = if plan.clipped {
        let raw_fit = (((plan.text.bottom - plan.text.top) + sc(2)) / line_h).max(1) as usize;
        let max_fit_lines = if cr.bottom >= label_top + line_h * 2 - sc(2) { raw_fit.max(2) } else { raw_fit };
        let saved_c = SaveDC(dc);
        if saved_c != 0 {
            SelectObject(dc, list_font);
            let (clamped, _, _) = wrap_thumb_text(dc, &full, text_w, Some(max_fit_lines));
            RestoreDC(dc, saved_c);
            clamped
        } else {
            wrapped
        }
    } else {
        wrapped
    };

    let saved = SaveDC(dc);
    if saved == 0 { return; }
    let eff_clip = rc(plan.patch.left.max(cr.left), plan.patch.top.max(cr.top), plan.patch.right.min(cr.right), plan.patch.bottom.min(cr.bottom));
    if !non_empty_rect(eff_clip) { RestoreDC(dc, saved); return; }
    IntersectClipRect(dc, eff_clip.left, eff_clip.top, eff_clip.right, eff_clip.bottom);
    fill_rect_solid(dc, &plan.patch, listbg());
    let hot = ROWHOT.get() == i as isize;
    let (bg, border) = thumb_card_colors(true, hot, focus, clip_state == crate::clipcue::COPY);
    paint_rounded_card(dc, plan.card, bg, border);
    SelectObject(dc, list_name_font(list_font as isize, hot) as HGDIOBJ);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, crate::clipcue::ink(pal().text, bg, clip_state));
    let mut text_rc = plan.text;
    let dw = w(&display_text);
    DrawTextW(dc, dw.as_ptr(), -1, &mut text_rc, DT_NOPREFIX | DT_CENTER);
    RestoreDC(dc, saved);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_card_top_skips_group_head_pad_only_in_grouped_view() {
        let _spacing = compact::TESTING.lock().unwrap_or_else(|e| e.into_inner());
        set_dpi(288); // 300% DPI -> GROUP_HEAD_PAD (20 DIP) = 60 px, margin (4 DIP) = 12 px
        assert_eq!(thumb_card_top(100, 102, 260, false), 100);
        assert_eq!(thumb_card_top(100, 102, 260, true), 150, "grouped card top skips transparent GROUP_HEAD_PAD band");
        assert_eq!(thumb_card_top(100, 102, 140, true), 140, "grouped card top never goes past label_top");
        init_scale();
    }

    #[test]
    fn expanded_label_plan_skips_two_line_names_and_extends_long_names_without_six_line_cap() {
        let card = rc(108, 20, 378, 265);
        let label_top = 149;
        // 1-line or 2-line name must NEVER trigger expanded overlay (already drawn in full by draw_thumb_item).
        assert!(expanded_label_plan(card, label_top, 1, 57, 12, 12, 900).is_none());
        assert!(expanded_label_plan(card, label_top, 2, 114, 12, 12, 900).is_none());
        // 8-line long filename (456 px) extends smoothly past ComCtl32's 6-line cap.
        let plan = expanded_label_plan(card, label_top, 8, 456, 12, 12, 900).expect("must expand");
        assert!(!plan.clipped);
        assert_eq!(plan.card.left, card.left);
        assert_eq!(plan.card.right, card.right);
        assert_eq!(plan.card.top, card.top);
        assert_eq!(plan.card.bottom, label_top + 456 + 12);
        assert_eq!(plan.patch.top, label_top - 2, "thumbnail above label stays untouched");
        // Clamped by viewport bottom or following group heading -> marks clipped cleanly.
        let clamped = expanded_label_plan(card, label_top, 8, 456, 12, 12, 420).expect("clamped");
        assert!(clamped.clipped);
        assert_eq!(clamped.card.bottom, 420);
    }

    #[test]
    fn wrap_thumb_text_preserves_full_two_lines_at_300_dpi_without_dropping_line_two() {
        let _spacing = compact::TESTING.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let prev_thumb = THUMB_PX.swap(thumb_px_for_scale(48, 3.0), Relaxed);
            set_dpi(288); // 300% DPI (4K)
            let dc = CreateCompatibleDC(ptr::null_mut());
            let f = font(14, 400, ui_face()) as HFONT;
            let old = SelectObject(dc, f as HGDIOBJ);
            let max_w = thumb_text_w(); // 108 DIP - 8 DIP = 100 DIP = 300 px at 300% DPI
            assert!(max_w >= 294, "300% DPI medium-icon text width must not be squeezed: {max_w}");

            let (s_short, n_short, tr_short) = wrap_thumb_text(dc, "screenshots", max_w, Some(2));
            assert_eq!((s_short.as_str(), n_short, tr_short), ("screenshots", 1, false));

            let user_w = label_width(dc, "UserImportant");
            let (s_user, n_user, tr_user) = wrap_thumb_text(dc, "UserImportant", max_w, Some(2));
            assert!(!tr_user, "UserImportant must NEVER be truncated: got {s_user:?}");
            let flat_user: String = s_user.chars().filter(|c| *c != '\n').collect();
            assert_eq!(flat_user, "UserImportant", "UserImportant must keep every character: got {s_user:?}");
            if user_w <= max_w {
                assert_eq!(s_user, "UserImportant");
                assert_eq!(n_user, 1, "UserImportant must fit on one line when font width ({user_w}) <= max_w ({max_w}): got {s_user:?}");
            } else {
                assert_eq!(n_user, 2, "wider UI fonts ({user_w} > {max_w}) must wrap cleanly to 2 lines: got {s_user:?}");
            }

            let (s_madoka, n_madoka, tr_madoka) = wrap_thumb_text(dc, "Puella Magi Madoka Magica Complete Collection", max_w, Some(2));
            assert_eq!(n_madoka, 2, "unselected long folder must fill BOTH lines: got {s_madoka:?}");
            assert!(tr_madoka && s_madoka.ends_with('…'), "long name exceeding 2 lines must end with ellipsis: {s_madoka:?}");
            let lines: Vec<&str> = s_madoka.lines().collect();
            assert_eq!(lines.len(), 2);
            assert!(lines[0].contains("Puella") && lines[1].len() >= 4, "both lines must carry full text: {lines:?}");

            // Delimiter break test uses a width measured against the active font so it stays locale-independent.
            let dash_w = label_width(dc, "MAGIA-backu");
            let (s_dash, n_dash, tr_dash) = wrap_thumb_text(dc, "MAGIA-backups", dash_w, Some(2));
            assert!(!tr_dash && n_dash == 2 && s_dash == "MAGIA-\nbackups", "expected clean dash break, got {s_dash:?}");

            let asset_w = label_width(dc, "asset_extra-ma");
            let (s_asset, n_asset, tr_asset) = wrap_thumb_text(dc, "asset_extra-master", asset_w, Some(2));
            assert!(!tr_asset && n_asset == 2 && s_asset == "asset_extra-\nmaster", "expected clean dash break, got {s_asset:?}");

            let long = "[SweetSub&EnkanRec&VCB-Studio] Magia Record [02][Ma10p_1080p][x265_flac].mkv";
            let (s_exp, n_exp, tr_exp) = wrap_thumb_text(dc, long, max_w, None);
            assert!(!tr_exp && n_exp >= 3);
            let flat_want: String = long.chars().filter(|c| !c.is_whitespace()).collect();
            let flat_got: String = s_exp.chars().filter(|c| !c.is_whitespace()).collect();
            assert_eq!(flat_got, flat_want, "expanded wrap must keep 100% of filename characters");

            SelectObject(dc, old);
            DeleteObject(f as HGDIOBJ);
            DeleteDC(dc);
            THUMB_PX.store(prev_thumb, Relaxed);
            init_scale();
        }
    }
}
