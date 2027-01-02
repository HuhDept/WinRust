//! rust-settings: drawing the window: colours, shapes, text and where things are.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

pub(super) use winrust_common::ui::{Ink, Theme, frame_color, mix, settings_theme as theme};
#[cfg(test)]
use winrust_common::ui::theme_for;

/// Fills `r`; `d` is the corner diameter (0 = square corners). Rounded shapes go through GDI+ for smooth edges;
/// a GDI+ graphics per call keeps the order with the GDI text in between and follows the DC's clip.
pub(super) unsafe fn shape(dc: HDC, r: RECT, color: u32, d: i32) {
    unsafe {
        if d <= 0 && !wheel::transparent(dc) {
            let b = CreateSolidBrush(color);
            FillRect(dc, &r, b);
            DeleteObject(b as _);
        } else {
            glass::with_canvas(dc, |g| glass::fill_rounded_on(g, r, color, 1.0, d));
        }
    }
}

pub(super) unsafe fn text(dc: HDC, font: isize, s: &str, r: RECT, color: u32, flags: u32) {
    unsafe {
        SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as _);
        winrust_common::dwrite::draw_text(dc, s, r, color, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    }
}

/// Draws a row label, optionally stacked with a muted subtitle inside `ROW_H`.
pub(super) fn row_label(ink: &mut Ink, label: &str, hint: Option<&str>, r: RECT, lr: RECT, fg: u32, dim: u32, p: &dyn Fn(i32) -> i32) {
    if let Some(h) = hint.filter(|s| !s.is_empty()) {
        ink.body(type_scale::BODY, label, RECT { top: r.top + p(control::HINT_INSET), bottom: r.top + p(control::LABEL_BOTTOM), ..lr }, fg, DT_LEFT);
        ink.body(type_scale::HELPER, h, RECT { top: r.top + p(control::HINT_TOP), bottom: r.bottom - p(control::HINT_INSET), ..lr }, dim, DT_LEFT);
    } else {
        ink.body(type_scale::BODY, label, lr, fg, DT_LEFT);
    }
}

/// Width of one line of `s` in `font` (device px).
pub(super) unsafe fn text_width(dc: HDC, font: isize, s: &str) -> i32 {
    unsafe {
        SelectObject(dc, font as _);
        winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0
    }
}

pub(crate) fn inset(r: RECT, n: i32) -> RECT {
    RECT { left: r.left + n, top: r.top + n, right: r.right - n, bottom: r.bottom - n }
}

/// Left and right edge of the content column (device px): at most `COL_MAX` wide, centred in the space beside the sidebar.
pub(super) fn col(cw: i32, dpi: i32) -> (i32, i32) {
    let p = |v: i32| v * dpi / 96;
    let avail = (cw - p(SIDE)).max(0);
    let w = (avail - p(2 * space::PAGE)).min(p(COL_MAX)).max(avail.min(p(200)));
    let l = p(SIDE) + (avail - w) / 2;
    (l, l + w)
}

/// The rows include a margin for antialiasing. The damage also covers both positions of the thumb.
#[derive(Clone, Copy)]
struct ScrollArea {
    client: (i32, i32),
    rows: RECT,
    damage: RECT,
}

impl ScrollArea {
    fn new(cw: i32, ch: i32, dpi: i32) -> Option<Self> {
        let p = |v| v * dpi / 96;
        let (left, right) = col(cw, dpi);
        if left <= p(SIDE + 8) || right > cw - p(16) || ch <= p(HEAD) { return None; }
        let rows = RECT { left: left - p(8), top: p(HEAD), right: right + p(8), bottom: ch };
        Some(Self { client: (cw, ch), rows, damage: RECT { right: cw, ..rows } })
    }

    unsafe fn clip(self, mem: HDC) -> bool {
        let r = self.damage;
        unsafe { IntersectClipRect(mem, r.left, r.top, r.right, r.bottom) > 1 }
    }

    unsafe fn invalidate(hwnd: HWND, band: Option<Self>) {
        unsafe { InvalidateRect(hwnd, band.as_ref().map_or(null(), |b| &b.damage), 0); }
    }

    fn matches(self, rc: RECT, update: RECT) -> bool {
        let r = self.damage;
        (r.left, r.top, r.right, r.bottom) == (update.left, update.top, update.right, update.bottom)
            && (r.right, r.bottom) == (rc.right, rc.bottom)
    }
}

/// Return to the compact list or the parent of a nested page.
pub(super) fn show_back(a: &App) -> bool {
    !a.home && (mini::back() || (a.page == BT_PAGE && bt::picker_open()) || nested(a.page))
}

// The parent link uses the measured text width from the last header paint.
thread_local! { static PARENT_WIDTH: std::cell::Cell<i32> = const { std::cell::Cell::new(0) }; }

pub(super) fn nested(page: usize) -> bool {
    (page == SECURITY_PAGE && !security::is_home()) || (page == TOPBAR_PAGE && !topbar_opts::is_home())
}

pub(super) fn back_rect(cw: i32, dpi: i32, page: usize) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let l = col(cw, dpi).0;
    if nested(page) {
        return RECT { left: l - p(space::TIGHT), top: p(space::TIGHT), right: (l + p(tokens::nav::BACK_WIDTH) + PARENT_WIDTH.get()).min(chrome::title_right(cw, dpi)), bottom: p(tokens::nav::BACK_SIZE) };
    }
    RECT { left: l - p(space::TIGHT), top: p((HEAD - tokens::nav::BACK_SIZE) / 2), right: l + p(tokens::nav::BACK_WIDTH), bottom: p((HEAD + tokens::nav::BACK_SIZE) / 2) }
}

pub(super) mod storage;
mod form;
pub(super) use form::{combo_rect, highlight, icon_label};
mod slider;
pub(super) use slider::track;
#[cfg(test)]
pub(super) use slider::slider_value;
use slider::paint_slider;

/// Fits the displays into `bx`, with room around them to drag a display to the other side.
pub(super) fn arr_map(mons: &[display::Mon], bx: RECT) -> Map {
    let l = mons.iter().map(|m| m.x).min().unwrap_or(0);
    let t = mons.iter().map(|m| m.y).min().unwrap_or(0);
    let r = mons.iter().map(|m| m.x + m.w).max().unwrap_or(1);
    let b = mons.iter().map(|m| m.y + m.h).max().unwrap_or(1);
    let (w, h) = (((r - l) as f32 * 1.8).max(1.0), ((b - t) as f32 * 1.8).max(1.0));
    let s = ((bx.right - bx.left) as f32 / w).min((bx.bottom - bx.top) as f32 / h).max(0.0001);
    Map { s, cx: (l + r) as f32 / 2.0, cy: (t + b) as f32 / 2.0, ox: (bx.left + bx.right) as f32 / 2.0, oy: (bx.top + bx.bottom) as f32 / 2.0 }
}

/// The picture's rectangle on screen (device px), from the page's first arrangement slot.
pub(super) fn arr_box(a: &App, cw: i32) -> Option<RECT> {
    let p = |v: i32| (v as f64 * (a.dpi as f64 / 96.0)) as i32;
    let rows = &a.pages.get(a.page)?.rows;
    let i = rows.iter().position(|r| matches!(r, Row::Arrange(0)))?;
    let (cl, cr) = col(cw, a.dpi);
    let top = p(ROWS_TOP + row_top(rows, i) - a.scroll);
    Some(arr_bounds(cl, cr, top, a.dpi))
}

fn arr_bounds(left: i32, right: i32, top: i32, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    RECT { left: left + p(space::PANEL), top: top + p(10), right: right - p(space::PANEL), bottom: top + p(ROW_H * 4) - p(10) }
}

fn window_alpha(themed: bool, transparency: u8) -> u8 {
    if !themed { return 255; }
    let percent = transparency.min(winrust_common::style::atmos::MAX_TRANSPARENCY);
    (255 * (100 - u32::from(percent)) / 100) as u8
}

pub(super) unsafe fn frame(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Dwm::*;
    let t = theme();
    let compact = mini::active();
    let set = |attr: i32, v: u32| unsafe { DwmSetWindowAttribute(hwnd,attr as u32,&v as *const u32 as _,4) };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE,!t.light as u32);
    // DWM draws its own smaller corners outside our shaped popup. Only the
    // normal window should have a non-client border and compositor rounding.
    set(DWMWA_BORDER_COLOR, if compact { DWMWA_COLOR_NONE } else { frame_color(&t) });
    let corner = if compact || t.square { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
    set(DWMWA_WINDOW_CORNER_PREFERENCE,corner as u32);
    // The Settings window starts opaque. Remove layering again when the preset is disabled.
    let alpha = window_alpha(t.themed, winrust_common::style::atmos::config().transparency);
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let opaque = ex & !WS_EX_LAYERED;
        let next = if alpha < 255 { opaque | WS_EX_LAYERED } else { opaque };
        if ex != next { SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32); }
        if alpha < 255 && SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA) == 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, opaque as i32);
        }
    }
}

/// (Re)creates the fonts when the style's face (Segoe UI Variable / Consolas) differs from the one in use.
/// 0 body, 1 page title, 2 icons, 3 small text, 4 section headers, 5 small icons, 6 caption buttons.
pub(super) fn refresh_fonts() {
    thread_local! {
        static LAST_FACE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }
    let mono = winrust_common::style::style().mono() || winrust_common::style::atmos::current().is_some();
    let face = winrust_common::style::ui_face();
    APP.with_borrow_mut(|a| {
        let same_face = LAST_FACE.with_borrow(|f| f.as_str() == face);
        if a.fonts[0] != 0 && a.mono == mono && same_face && a.fonts_dpi == a.dpi {
            return;
        }
        let new = winrust_common::ui::fonts(a.dpi, face);
        for f in a.fonts.into_iter().filter(|&f| f != 0) {
            unsafe { DeleteObject(f as _) };
        }
        (a.fonts, a.mono) = (new, mono);
        a.fonts_dpi = a.dpi;
        LAST_FACE.with_borrow_mut(|f| {
            f.clear();
            f.push_str(face);
        });
    });
}

mod cache;
mod menu_ui;
mod paint;
mod popups;
pub(crate) mod prompt;
mod rows;
mod same;
mod values;
mod video;
pub(super) mod wheel;

pub(super) use cache::clear_caches;
#[cfg(test)]
pub(super) use cache::scaled_wallpaper;
pub(super) use popups::{message_rect, mode_panel, prompt_layout};
pub(super) use menu_ui::{menu_row, paint_detail, paint_item};
pub(super) use paint::{invalidate_sidebar, invalidate_scroll, paint, prepare_large};
pub(super) use same::page_unchanged;
pub(super) use values::stale;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparency_is_opt_in_and_never_hides_the_window() {
        assert_eq!(window_alpha(false, 35), 255);
        assert_eq!(window_alpha(true, 0), 255);
        assert_eq!(window_alpha(true, 20), 204);
        assert_eq!(window_alpha(true, 35), 165);
        assert_eq!(window_alpha(true, 255), 165);
    }

    #[test]
    fn the_content_column_stays_beside_the_sidebar_at_every_scale() {
        for dpi in [96, 120, 144, 192] {
            for w in [680, 940, 1010, 2200] {
                let (l, r) = col(w * dpi / 96, dpi);
                assert!(l >= SIDE * dpi / 96 && r <= w * dpi / 96 && r > l && r - l <= COL_MAX * dpi / 96);
                let (tl, tr) = track(w * dpi / 96, dpi);
                assert!(l < tl && tl < tr && tr < r);
            }
        }
    }

    #[test]
    fn theme_uses_palette_background_or_an_explicit_solid_override() {
        use winrust_common::style::{ALL, PALS, Style};
        let pal = |s: Style| &PALS[ALL.iter().position(|&v| v == s).unwrap()];
        let norm = pal(Style::Normal);
        let card_dark = mix(norm.bg, norm.text, 0.06);

        let solid = theme_for(norm, Style::Normal, None, card_dark);
        assert_eq!(solid.bg, rgb(22, 22, 24));
        assert_eq!(solid.card, card_dark);

        let custom = rgb(16, 32, 48);
        let solid_custom = theme_for(norm, Style::Normal, Some(custom), mix(custom, norm.text, 0.06));
        assert_eq!(solid_custom.bg, custom);

        let light = theme_for(pal(Style::Win11Light), Style::Win11Light, None, rgb(255, 255, 255));
        assert!(light.light);
        assert_eq!(light.bg, rgb(243, 243, 243));
        assert_eq!(light.card, rgb(255, 255, 255));
    }
}

/// Button focus is separate from the input underline. A short inset marker
/// leaves the silhouette intact, even on a filled primary action.
pub(crate) fn focus_mark(r: RECT, dpi: i32) -> RECT {
    let px = |v: i32| (v*dpi/96).max(1);
    let mid = (r.left+r.right)/2;
    let half = px(tokens::dialog::FOCUS_WIDTH/2).min((r.right-r.left)/3);
    let bottom = r.bottom-px(tokens::dialog::FOCUS_GAP);
    RECT { left:mid-half, right:mid+half, top:bottom-px(text_entry::UNDERLINE), bottom }
}

pub(crate) unsafe fn button_focus(item: &windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT, t: &Theme, dpi: i32, fg: u32) {
    use windows_sys::Win32::UI::Controls::{ODS_FOCUS, ODS_NOFOCUSRECT};
    if item.itemState & ODS_FOCUS == 0 { return; }
    unsafe {
        let hidden = item.itemState & ODS_NOFOCUSRECT != 0
            || SendMessageW(item.hwndItem, WM_QUERYUISTATE,0,0) & UISF_HIDEFOCUS as isize != 0;
        if hidden && !t.contrast { return; }
        let mark = focus_mark(item.rcItem,dpi);
        shape(item.hDC,mark,fg,if t.square {0} else {mark.bottom-mark.top});
    }
}

#[test]
fn action_focus_stays_inside_the_fill() {
    for dpi in [96,120,144,168,192] {
        for width in [FIELD_H,tokens::dialog::BUTTON,tokens::dialog::WIDTH] {
            let r = RECT {left:0,top:0,right:width*dpi/96,bottom:FIELD_H*dpi/96};
            let m = focus_mark(r,dpi);
            assert!(0 < m.left && m.left < m.right && m.right < r.right);
            assert!((m.left-(r.right-m.right)).abs()<=1);
            assert!(m.top > r.bottom*3/4 && m.bottom < r.bottom);
        }
    }
}
