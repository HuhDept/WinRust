//! Win7-style Start menu (Aero Glass Tier 2 / Aero Opaque Tier 1) and tools dropdown.
//! Left column: pinned/recent apps or expanded "All Programs" view, toggle bar, and instant search box.
//! Right column: top B4-inscribed user avatar, system links, split shut-down button, and footer hint.

use super::*;
use crate::mac::draw_icon;
use winrust_common::style::Pal;

/// The panel's width in logical px: wide enough for two columns plus margins.
pub(crate) const WIN7_W: i32 = 584;
/// The shortest panel height in logical px. `start_h()` does not go under it while the room allows it.
pub(crate) const WIN7_MIN_H: i32 = 340;
/// The tallest panel height in logical px.
pub(crate) const WIN7_MAX_H: i32 = 560;

/// Left column width: pinned + programs.
const LEFT_W: i32 = 300;
/// Gap between the two columns.
const GAP: i32 = 12;
/// Margins around the panel.
const MARGIN: i32 = 24;
/// Top margin inside the columns.
pub(crate) const TOP_MARGIN: i32 = 20;
/// Height of one row in the left column (pinned item or program row).
pub(crate) const ROW_H: i32 = 40;
/// Height of the "All Programs" / "Back" toggle row above the search box.
const ALL_PROGS_H: i32 = 30;
const ALL_PROGS_GAP: i32 = 6;
/// Height of the search box at the bottom of the left column.
const SEARCH_H: i32 = 40;
/// Gap between the list area and the search box.
const SEARCH_GAP: i32 = 8;
/// Footer strip at the bottom of the panel (hint text).
const FOOTER_H: i32 = 30;
const FOOTER_PAD: i32 = 6;
/// B4-compliant top avatar size inside the right column (strictly within the window bounds).
const AVATAR_SIZE: i32 = 48;
/// Username label directly below the right-column avatar.
const USER_LABEL_GAP: i32 = 4;
const USER_LABEL_H: i32 = 22;
/// Height of one link row in the right column.
const LINK_H: i32 = 32;
/// Top margin for the links column (below the B4-inscribed avatar and username label).
const LINK_TOP: i32 = TOP_MARGIN + AVATAR_SIZE + USER_LABEL_GAP + USER_LABEL_H + 8;
/// Height of the shut-down split button at bottom right.
const SHUTDOWN_H: i32 = 44;
/// Width of the arrow part of the shut-down button (opens the power menu).
const SHUTDOWN_ARROW_W: i32 = 30;
/// Power menu popup: width, row height and inner padding (logical px).
const POWER_MENU_W: i32 = 184;
const POWER_ROW_H: i32 = 34;
const POWER_MENU_PAD: i32 = 4;
/// Width of the on-screen-keyboard button at the right end of the search box.
const KEYBOARD_W: i32 = 40;
/// Win7 tools dropdown strip: height, cell width and inner padding (logical px).
const TOOLS_H: i32 = 56;
const TOOL_W: i32 = 46;
const TOOL_PAD: i32 = 6;

mod layout;
mod paint;

pub(crate) use layout::{
    all_programs_rect, confirm_rects, keyboard_rect, left_row, link_count, link_rect,
    list_end, max_scroll, power_menu_rect, power_menu_row, power_menu_rows, row_clip, rows_avail,
    search_rect, shutdown_arrow_rect, shutdown_main_rect, sync_backdrop, tool_rect, tools_size,
    uses_aero_backdrop,
};
pub(crate) use paint::{paint_start_win7, paint_tools};
#[cfg(test)]
use layout::{
    WIN7_SCRIM, avatar_rect, footer_rect, rows_bottom, shutdown_rect, user_label_rect,
    win7_start_palette,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_row_is_40_px_and_stacked() {
        let r0 = left_row(0, 0);
        let r1 = left_row(1, 0);
        assert_eq!(r0.top, sc(TOP_MARGIN));
        assert_eq!(r0.bottom - r0.top, sc(ROW_H));
        assert_eq!(r1.top - r0.top, sc(ROW_H));
        assert_eq!(left_row(0, 40).top, r0.top - sc(40));
    }

    #[test]
    fn search_box_and_all_programs_toggle_sit_above_footer_at_every_height() {
        for h in [WIN7_MAX_H, 480, 420, WIN7_MIN_H] {
            let sr = search_rect(h);
            assert_eq!(sr.bottom, sc(h - FOOTER_H - FOOTER_PAD));
            assert_eq!(sr.bottom - sr.top, sc(SEARCH_H));
            assert_eq!(sr.left, sc(MARGIN));
            assert_eq!(sr.right, sc(MARGIN + LEFT_W));
            assert!(sr.bottom <= sc(h), "search box stays inside a {h} px panel");
            let kb = keyboard_rect(h);
            assert_eq!(kb.right, sr.right);
            assert_eq!(kb.left, sr.right - sc(KEYBOARD_W));

            let ap = all_programs_rect(h);
            assert_eq!(ap.left, sr.left);
            assert_eq!(ap.right, sr.right);
            assert_eq!(ap.bottom - ap.top, sc(ALL_PROGS_H));
            assert!(ap.bottom <= sr.top, "All Programs toggle clears search box at {h} px");
            assert!(sc(rows_bottom(h)) <= ap.top, "app list clears All Programs toggle at {h} px");
        }
    }

    #[test]
    fn avatar_and_user_label_sit_in_right_column_never_bottom_left() {
        for h in [WIN7_MAX_H, 480, 420, WIN7_MIN_H] {
            let av = avatar_rect(WIN7_W);
            let ul = user_label_rect(WIN7_W);
            let l0 = link_rect(0, WIN7_W);
            let ft = footer_rect(WIN7_W, h);
            let sr = search_rect(h);
            assert!(av.top >= 0, "avatar must never protrude above blur rect (B4)");
            assert!(av.left >= sc(MARGIN + LEFT_W + GAP));
            assert!(av.right <= sc(WIN7_W - MARGIN));
            assert!(ul.left >= sc(MARGIN + LEFT_W + GAP), "user label must be in right column");
            assert!(ul.right <= sc(WIN7_W - MARGIN));
            assert!(ul.top >= av.bottom, "user label sits directly below avatar");
            assert!(ul.bottom <= l0.top, "user label clears first system link");
            assert!(ul.bottom < sr.top && ul.bottom < ft.top, "user label is not in bottom-left search/footer area");
        }
    }

    #[test]
    fn win7_aero_palette_keeps_dark_blue_right_pane_and_white_left_pane() {
        use i18n::style::{EraVariant, Style, UserOverrides, resolve};
        let empty = UserOverrides::default();
        for ov in [
            empty.clone(),
            UserOverrides { era_variant: Some(EraVariant::Win7AeroOpaque), ..Default::default() },
        ] {
            let wp = win7_start_palette(&resolve(Style::Win7Classic, &empty, &ov, true));
            // Dark-blue Aero frame/right column with crisp white text.
            assert!(wp.frame_rgba.r < 60 && wp.frame_rgba.b > wp.frame_rgba.r);
            assert_eq!(wp.right_fg, rgb(0xFF, 0xFF, 0xFF));
            // Pure white left column with pure black text.
            assert_eq!(wp.left_bg, rgb(0xFF, 0xFF, 0xFF));
            assert_eq!(wp.left_fg, rgb(0x00, 0x00, 0x00));
        }
    }

    #[test]
    fn link_rows_are_stacked_in_the_right_column() {
        let l0 = link_rect(0, WIN7_W);
        let l1 = link_rect(1, WIN7_W);
        assert_eq!(l0.top, sc(LINK_TOP));
        assert_eq!(l1.top - l0.top, sc(LINK_H));
        assert_eq!(l0.left, sc(MARGIN + LEFT_W + GAP));
        assert_eq!(l0.right, sc(WIN7_W - MARGIN));
    }

    #[test]
    fn only_links_that_clear_the_shut_down_button_are_kept() {
        for h in [WIN7_MAX_H, 480, 420, WIN7_MIN_H] {
            let n = link_count(h, 8);
            let sd = shutdown_rect(WIN7_W, h);
            if n > 0 {
                let last = link_rect(n - 1, WIN7_W);
                assert!(last.bottom <= sd.top - sc(8), "link {n} clears the button at {h} px");
            }
            let next = link_rect(n, WIN7_W);
            assert!(n == 8 || next.bottom > sd.top - sc(8));
        }
    }

    #[test]
    fn shutdown_button_is_at_bottom_right_inside_the_panel() {
        for h in [WIN7_MAX_H, 480, 420, WIN7_MIN_H] {
            let sr = shutdown_rect(WIN7_W, h);
            assert_eq!(sr.bottom, sc(h - FOOTER_H - FOOTER_PAD));
            assert_eq!(sr.bottom - sr.top, sc(SHUTDOWN_H));
            assert_eq!(sr.right, sc(WIN7_W - MARGIN));
            assert_eq!(sr.left, sc(MARGIN + LEFT_W + GAP));
            assert!(sr.top >= sc(TOP_MARGIN) && sr.bottom <= sc(h));
            let main = shutdown_main_rect(WIN7_W, h);
            let arrow = shutdown_arrow_rect(WIN7_W, h);
            assert_eq!(main.left, sr.left);
            assert_eq!(main.right, arrow.left);
            assert_eq!(arrow.right, sr.right);
            let (cancel, go) = confirm_rects(WIN7_W, h);
            assert_eq!(cancel.left, sr.left);
            assert_eq!(go.right, sr.right);
            assert!(cancel.right < go.left && cancel.bottom == sr.bottom && go.top == sr.top);
        }
    }

    #[test]
    fn rows_clip_to_the_list_area_and_scroll_to_the_last_row() {
        let h = 420;
        assert!(row_clip(left_row(0, 40), h).is_none());
        let partial = row_clip(left_row(0, 30), h).expect("half-visible row");
        assert_eq!(partial.top, sc(TOP_MARGIN));
        assert_eq!(partial.bottom, sc(TOP_MARGIN - 30 + ROW_H));
        let rows = 30;
        let max_y = max_scroll(h, rows);
        assert!(max_y > 0);
        assert_eq!(left_row(rows - 1, max_y).bottom, sc(rows_bottom(h)));
        assert_eq!(max_scroll(h, 2), 0);
    }

    #[test]
    fn power_menu_opens_inside_the_panel_above_the_button() {
        for h in [WIN7_MAX_H, 480, 420, WIN7_MIN_H] {
            for n in [4usize, 5] {
                let menu = power_menu_rect(WIN7_W, h, n);
                let sd = shutdown_rect(WIN7_W, h);
                assert!(menu.left >= 0 && menu.top >= 0 && menu.right <= sc(WIN7_W) && menu.bottom <= sc(h));
                assert_eq!(menu.right, sd.right);
                assert!(menu.bottom <= sd.top - sc(6));
                let last = power_menu_row(menu, n - 1);
                assert!(last.bottom <= menu.bottom && last.left >= menu.left && last.right <= menu.right);
                assert_eq!(power_menu_row(menu, 0).top, menu.top + sc(POWER_MENU_PAD));
                assert_eq!(power_menu_rows(WIN7_W, h, n), n, "all power entries fit at {h} px");
            }
        }
    }

    #[test]
    fn a_tiny_panel_cuts_the_power_menu_to_fit() {
        let h = 200;
        let n = power_menu_rows(WIN7_W, h, 5);
        assert!((1..5).contains(&n));
        let menu = power_menu_rect(WIN7_W, h, n);
        assert!(menu.top >= sc(TOP_MARGIN) && menu.bottom <= shutdown_rect(WIN7_W, h).top - sc(6));
    }

    #[test]
    fn win7_scrim_over_pure_white_meets_contrast_targets() {
        use i18n::style::color::{Rgba8, SrgbPremul8, contrast_ratio};
        let white = Rgba8::opaque(0xFF, 0xFF, 0xFF);
        let right_dim = Rgba8::opaque(0xDC, 0xEA, 0xF8);
        let composited = SrgbPremul8::from_rgba(WIN7_SCRIM).over_opaque(white);
        let white_ratio = contrast_ratio(white, composited);
        let dim_ratio = contrast_ratio(right_dim, composited);
        assert!(white_ratio >= 9.0, "white on Win7 scrim over #FFFFFF contrast {white_ratio:.2} < 9.0");
        assert!(dim_ratio >= 7.5, "right_dim on Win7 scrim over #FFFFFF contrast {dim_ratio:.2} < 7.5");
    }

    #[test]
    fn tools_dropdown_is_a_single_row_of_cells() {
        let r0 = tool_rect(0);
        let r1 = tool_rect(1);
        assert_eq!(r1.left, r0.right);
        assert_eq!(r1.top, r0.top);
        assert_eq!(r1.bottom, r0.bottom);
        let (w, h) = tools_size();
        assert_eq!(w, TOOL_PAD * 2 + crate::tools_keys().len().max(1) as i32 * TOOL_W);
        assert_eq!(h, TOOLS_H);
    }
}
