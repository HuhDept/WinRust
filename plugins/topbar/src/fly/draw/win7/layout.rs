//! Win7 Start menu pure geometry and OS Aero Glass / Opaque backdrop selection.

use super::*;
use i18n::materials::{BackdropRequest, apply_os_backdrop, select_os_backdrop};
use i18n::style::{
    BarSurfaceKind, EraVariant, ResolvedTheme,
    sys_ctx::{effective_tier, system_theme_context},
};

/// Logical y of the bottom of the columns' content (above the footer).
pub(super) fn content_bottom(h: i32) -> i32 { h - FOOTER_H - FOOTER_PAD }

/// Logical y of the bottom of the "All Programs" / "Back" toggle row.
fn all_programs_bottom(h: i32) -> i32 {
    content_bottom(h) - if show_start_search() { SEARCH_H + SEARCH_GAP } else { 0 }
}

/// Logical y of the bottom of the list area (above "All Programs" toggle and search box).
pub(super) fn rows_bottom(h: i32) -> i32 {
    all_programs_bottom(h) - ALL_PROGS_H - ALL_PROGS_GAP
}

/// Logical height of the list area: the rows the left column shows at once.
pub(crate) fn rows_avail(h: i32) -> i32 { (rows_bottom(h) - TOP_MARGIN).max(0) }

/// Largest scroll offset in logical px for `rows` rows at the panel height `h`.
pub(crate) fn max_scroll(h: i32, rows: usize) -> i32 { (rows as i32 * ROW_H - rows_avail(h)).max(0) }

/// The right column's x (physical px).
pub(super) fn right_x() -> i32 { sc(MARGIN + LEFT_W + GAP) }

/// The right column's right edge (physical px).
fn right_edge(w: i32) -> i32 { sc(w - MARGIN) }

/// The row rect for the `i`th item in the left column (scrolled by `sy` logical px).
pub(crate) fn left_row(i: usize, sy: i32) -> RECT {
    let top = sc(TOP_MARGIN) + i as i32 * sc(ROW_H) - sc(sy);
    RECT { left: sc(MARGIN), top, right: sc(MARGIN + LEFT_W), bottom: top + sc(ROW_H) }
}

/// The visible part of a row rect inside the list area, or None when the row is scrolled fully out of view.
pub(crate) fn row_clip(rc: RECT, h: i32) -> Option<RECT> {
    let top = rc.top.max(sc(TOP_MARGIN));
    let bottom = rc.bottom.min(sc(rows_bottom(h)));
    (bottom > top).then_some(RECT { top, bottom, ..rc })
}

/// The x of the divider between the columns (physical px).
pub(super) fn divider_x() -> i32 { sc(MARGIN + LEFT_W + GAP / 2) }

/// Where the scrollbar of the list ends at the right (logical px): the line between the columns.
pub(crate) fn list_end() -> i32 { MARGIN + LEFT_W + GAP / 2 }

/// The expandable "All Programs ▸" / "◂ Back" toggle button rect at the bottom of the left list.
pub(crate) fn all_programs_rect(h: i32) -> RECT {
    let bottom = sc(all_programs_bottom(h));
    RECT { left: sc(MARGIN), top: bottom - sc(ALL_PROGS_H), right: sc(MARGIN + LEFT_W), bottom }
}

/// The search box rect at the bottom of the left column, above the footer.
pub(crate) fn search_rect(h: i32) -> RECT {
    let bottom = sc(content_bottom(h));
    RECT { left: sc(MARGIN), top: bottom - sc(SEARCH_H), right: sc(MARGIN + LEFT_W), bottom }
}

/// The on-screen-keyboard glyph button at the right end of the search box.
pub(crate) fn keyboard_rect(h: i32) -> RECT {
    let sr = search_rect(h);
    RECT { left: sr.right - sc(KEYBOARD_W), top: sr.top, right: sr.right, bottom: sr.bottom }
}

/// Top floating avatar frame in the right column (B4: strictly inscribed inside window bounds,
/// never inflating `ACCENT_ENABLE_BLURBEHIND`).
pub(crate) fn avatar_rect(w: i32) -> RECT {
    let sz = sc(AVATAR_SIZE);
    let cx = (right_x() + right_edge(w)) / 2;
    RECT { left: cx - sz / 2, top: sc(TOP_MARGIN), right: cx + sz / 2, bottom: sc(TOP_MARGIN) + sz }
}

/// Username label rect centered in the right column directly beneath the avatar.
pub(crate) fn user_label_rect(w: i32) -> RECT {
    let av = avatar_rect(w);
    let top = av.bottom + sc(USER_LABEL_GAP);
    RECT { left: right_x(), top, right: right_edge(w), bottom: top + sc(USER_LABEL_H) }
}

/// Size of the Win7 tools dropdown strip (logical px): one cell per enabled tool.
pub(crate) fn tools_size() -> (i32, i32) {
    let n = crate::tools_keys().len().max(1) as i32;
    (TOOL_PAD * 2 + n * TOOL_W, TOOLS_H)
}

/// The rect of tool `i` in the Win7 tools dropdown strip.
pub(crate) fn tool_rect(i: usize) -> RECT {
    let top = sc(TOOL_PAD);
    let left = sc(TOOL_PAD) + i as i32 * sc(TOOL_W);
    RECT { left, top, right: left + sc(TOOL_W), bottom: sc(TOOLS_H - TOOL_PAD) }
}

/// The rect for link `j` in the right column.
pub(crate) fn link_rect(j: usize, w: i32) -> RECT {
    let top = sc(LINK_TOP) + j as i32 * sc(LINK_H);
    RECT { left: right_x(), top, right: right_edge(w), bottom: top + sc(LINK_H) }
}

/// How many links fit in the right column above the shut-down button.
pub(crate) fn link_count(h: i32, total: usize) -> usize {
    let avail = shutdown_rect(WIN7_W, h).top - sc(8) - sc(LINK_TOP);
    ((avail / sc(LINK_H).max(1)).max(0) as usize).min(total)
}

/// The shut-down split button rect at bottom right, above the footer.
pub(super) fn shutdown_rect(w: i32, h: i32) -> RECT {
    let bottom = sc(content_bottom(h));
    RECT { left: right_x(), top: bottom - sc(SHUTDOWN_H), right: right_edge(w), bottom }
}

/// The main part of the shut-down button (asks before it shuts down).
pub(crate) fn shutdown_main_rect(w: i32, h: i32) -> RECT {
    let rc = shutdown_rect(w, h);
    RECT { right: rc.right - sc(SHUTDOWN_ARROW_W), ..rc }
}

/// The arrow part of the shut-down button (opens the power menu).
pub(crate) fn shutdown_arrow_rect(w: i32, h: i32) -> RECT {
    let rc = shutdown_rect(w, h);
    RECT { left: rc.right - sc(SHUTDOWN_ARROW_W), ..rc }
}

/// The two buttons of the power confirmation: (Cancel, action). They take the shut-down button's place.
pub(crate) fn confirm_rects(w: i32, h: i32) -> (RECT, RECT) {
    let rc = shutdown_rect(w, h);
    let mid = (rc.left + rc.right) / 2;
    let gap = sc(2);
    (RECT { left: rc.left, right: mid - gap, ..rc }, RECT { left: mid + gap, right: rc.right, ..rc })
}

/// The power menu popup rect, right-aligned above the shut-down button, for `n` entries.
pub(crate) fn power_menu_rect(w: i32, h: i32, n: usize) -> RECT {
    let right = right_edge(w);
    let bottom = shutdown_rect(w, h).top - sc(6);
    let height = n as i32 * sc(POWER_ROW_H) + 2 * sc(POWER_MENU_PAD);
    RECT { left: right - sc(POWER_MENU_W), top: bottom - height, right, bottom }
}

/// The rect of entry `i` of the power menu.
pub(crate) fn power_menu_row(menu: RECT, i: usize) -> RECT {
    let left = menu.left + sc(POWER_MENU_PAD);
    let right = menu.right - sc(POWER_MENU_PAD);
    let top = menu.top + sc(POWER_MENU_PAD) + i as i32 * sc(POWER_ROW_H);
    RECT { left, top, right, bottom: top + sc(POWER_ROW_H) }
}

/// How many power-menu entries fit above the shut-down button at height h.
pub(crate) fn power_menu_rows(w: i32, h: i32, total: usize) -> usize {
    let avail = shutdown_rect(w, h).top - sc(6) - sc(TOP_MARGIN) - 2 * sc(POWER_MENU_PAD);
    ((avail / sc(POWER_ROW_H).max(1)).max(0) as usize).min(total)
}

/// The footer strip rect at the bottom of the panel.
pub(super) fn footer_rect(w: i32, h: i32) -> RECT {
    RECT { left: sc(MARGIN), top: sc(h - FOOTER_H), right: sc(w - MARGIN), bottom: sc(h - FOOTER_PAD) }
}

/// Dark-blue premultiplied-alpha scrim (`rgba(14, 30, 52, 0.84)`) over the Win7 Aero backdrop.
pub(crate) const WIN7_SCRIM: i18n::style::color::Rgba8 = i18n::style::color::Rgba8::new(14, 30, 52, 214);

/// Maps the resolved theme to a Win7 Start `BackdropRequest` (Aero Glass vs Opaque).
pub(super) fn win7_backdrop_request(r: &ResolvedTheme) -> BackdropRequest {
    match r.bar_surface {
        BarSurfaceKind::Win7Aero => match r.era_variant {
            Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic) => BackdropRequest::None,
            _ => BackdropRequest::AeroGlass,
        },
        _ => BackdropRequest::None,
    }
}

/// Returns `true` when the active Win7 Start menu requests a live DWM Aero Glass backdrop.
pub(crate) fn uses_aero_backdrop() -> bool {
    win7_backdrop_request(&i18n::style::resolved_bar()) != BackdropRequest::None
}

/// Pure rule: whether the Win7 Start left column shows the expanded All Programs list.
#[cfg(test)]
pub(crate) const fn is_all_programs_view(all_programs_expanded: bool, query_empty: bool) -> bool {
    all_programs_expanded || !query_empty
}

/// Resolved colors for the Win7 Start menu (dark-blue Aero Glass/Opaque outer & right column + white left column).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Win7StartPalette {
    pub(crate) frame_bg: u32,
    pub(crate) frame_rgba: i18n::style::color::Rgba8,
    pub(crate) left_bg: u32,
    pub(crate) left_fg: u32,
    pub(crate) left_dim: u32,
    pub(crate) right_fg: u32,
    pub(crate) right_dim: u32,
}

/// Computes the Win7 Start menu palette from `ResolvedTheme` without branching on `Style::*`.
pub(crate) fn win7_start_palette(r: &ResolvedTheme) -> Win7StartPalette {
    let ext = &r.extended_palette;
    if r.bar_surface == BarSurfaceKind::Win7Aero {
        let frame_rgba = WIN7_SCRIM;
        return Win7StartPalette {
            frame_bg: frame_rgba.to_colorref().raw(),
            frame_rgba,
            left_bg: rgb(0xFF, 0xFF, 0xFF),
            left_fg: rgb(0x00, 0x00, 0x00),
            left_dim: rgb(0x55, 0x55, 0x55),
            right_fg: rgb(0xFF, 0xFF, 0xFF),
            right_dim: rgb(0xDC, 0xEA, 0xF8),
        };
    }
    let frame_rgba = if r.light {
        i18n::style::color::Rgba8::new(28, 52, 78, 235)
    } else {
        ext.elevated_pane.with_alpha(240)
    };
    let frame_bg = frame_rgba.to_colorref().raw();
    Win7StartPalette {
        frame_bg,
        frame_rgba,
        left_bg: if r.light { rgb(0xFF, 0xFF, 0xFF) } else { ext.window_client.to_colorref().raw() },
        left_fg: if r.light { rgb(0x00, 0x00, 0x00) } else { ext.text_primary.to_colorref().raw() },
        left_dim: if r.light { rgb(0x55, 0x55, 0x55) } else { ext.text_secondary.to_colorref().raw() },
        right_fg: if r.light { rgb(0xFF, 0xFF, 0xFF) } else { ext.text_primary.to_colorref().raw() },
        right_dim: if r.light { rgb(0xDC, 0xEA, 0xF8) } else { mix(ext.text_primary.to_colorref().raw(), frame_bg, 0.25) },
    }
}

/// Fills a physical-pixel rectangle with a real-alpha GDI+ `SolidBrush` (preserving DWM backdrop alpha).
pub(super) unsafe fn fill_rgba(dc: HDC, x: i32, y: i32, w: i32, h: i32, c: i18n::style::color::Rgba8, copy: bool) {
    use windows_sys::Win32::Graphics::GdiPlus::{
        CompositingModeSourceCopy, GdipCreateFromHDC, GdipCreateSolidFill, GdipDeleteBrush,
        GdipDeleteGraphics, GdipFillRectangle, GdipSetCompositingMode, GpBrush,
    };
    let mut g = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    if copy { GdipSetCompositingMode(g, CompositingModeSourceCopy); }
    let argb = ((c.a as u32) << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
    let mut br = null_mut();
    if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() {
        GdipFillRectangle(g, br as *mut GpBrush, x as f32, y as f32, w as f32, h as f32);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

/// Applies real OS Aero Glass (Tier 2) or Aero Opaque fallback (Tier 1/0) to the Win7 Start HWND.
pub(crate) unsafe fn sync_backdrop(hw: HWND) {
    let r = i18n::style::resolved_bar();
    let req = win7_backdrop_request(&r);
    let ctx = system_theme_context();
    let tier = effective_tier(&ctx, r.material_tier, false, false);
    let fallback = win7_start_palette(&r).frame_rgba.to_colorref();
    let build = winrust_common::reg::get_text(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(22621);
    let action = select_os_backdrop(build, req, tier, false, false, fallback);
    let _ = apply_os_backdrop(hw as isize, action);
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::style::{Style, UserOverrides, resolve};

    #[test]
    fn all_programs_toggle_and_win7_rects_obey_b4_and_bounds() {
        assert!(!is_all_programs_view(false, true));
        assert!(is_all_programs_view(true, true));
        assert!(is_all_programs_view(false, false));

        for h in [WIN7_MIN_H, 460, WIN7_MAX_H] {
            let sr = search_rect(h);
            let ap = all_programs_rect(h);
            let av = avatar_rect(WIN7_W);
            let main = shutdown_main_rect(WIN7_W, h);
            let arrow = shutdown_arrow_rect(WIN7_W, h);

            assert!(sr.bottom <= sc(h) && sr.top < sr.bottom);
            assert!(ap.bottom <= sr.top && ap.top < ap.bottom);
            assert!(av.top >= 0 && av.bottom <= sc(h) && av.left >= 0 && av.right <= sc(WIN7_W));
            assert_eq!(main.right, arrow.left);
            assert!(main.left < main.right && arrow.left < arrow.right);
        }

        let empty = UserOverrides::default();
        assert_eq!(win7_backdrop_request(&resolve(Style::Win7Classic, &empty, &empty, true)), BackdropRequest::AeroGlass);
        let opaque = UserOverrides { era_variant: Some(EraVariant::Win7AeroOpaque), ..Default::default() };
        assert_eq!(win7_backdrop_request(&resolve(Style::Win7Classic, &empty, &opaque, true)), BackdropRequest::None);
    }
}
