//! rust-settings: drawing the window: colours, shapes, text and where things are.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

/// `a` -> `b` by `t` (0..1), per channel.
pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| ((a >> s & 255) as f32 * (1.0 - t) + (b >> s & 255) as f32 * t) as u32;
    ch(0) | ch(8) << 8 | ch(16) << 16
}

/// The colours of the shared WinRust style, derived once per paint.
#[derive(Clone, Copy)]
pub(crate) struct Theme {
    pub(crate) bg: u32,
    pub(crate) card: u32,
    pub(crate) sep: u32,
    pub(crate) hover: u32,
    pub(crate) accent: u32,
    pub(crate) fg: u32,
    pub(crate) dim: u32,
    pub(crate) off: u32,
    pub(crate) square: bool,
    pub(crate) glass: bool, // translucent cards over the aurora, see glass.rs
    pub(crate) light: bool,
    pub(crate) themed: bool,
    pub(crate) good: u32,
    pub(crate) online: Option<u32>,
    pub(crate) warn: u32,
    pub(crate) bad: u32,
    pub(crate) on_accent: u32,
}

pub(super) fn theme_for_surface(p: &winrust_common::style::Pal, light: bool, square: bool, backdrop: winrust_common::style::BackdropKind, custom_bg: Option<u32>, aurora_on: bool, card: u32) -> Theme {
    use winrust_common::style as st;
    let (good, warn, bad) = (st::GOOD, st::WARN, st::BAD);
    let (glass, white) = (glass::use_aurora(backdrop, aurora_on), rgb(255, 255, 255));
    if !glass {
        let bg = glass::solid_base_color(p.bg, custom_bg);
        let up = |t: f32| mix(bg, p.text, t);
        return Theme { bg, card, sep: up(0.1), hover: mix(card, p.text, 0.045), accent: p.accent, fg: p.text, dim: p.dim, off: up(0.2), square, glass, light, themed: false, online: None, good, warn, bad, on_accent: white };
    }
    // the slate of the glass, unless the user picked a background; the solid colours stand in where nothing shines through
    let bg = glass::solid_base_color(if light { rgb(220, 228, 242) } else { rgb(34, 40, 58) }, custom_bg);
    let card = mix(bg, white, if light { 0.72 } else { 0.10 });
    let accent = if light { p.accent } else { mix(p.accent, white, 0.42) };
    Theme { bg, card, sep: mix(card, p.text, 0.14), hover: mix(card, p.text, 0.08), accent, fg: p.text, dim: mix(bg, p.text, 0.66), off: mix(card, p.text, 0.22), square, glass, light, themed: false, online: None, good, warn, bad, on_accent: white }
}

pub(super) fn theme_from_resolved(r: &winrust_common::style::ResolvedTheme, custom_bg: Option<u32>, aurora_on: bool) -> Theme {
    use winrust_common::style::{ColorRef, CornerMode, Rgba8, contrast_ratio};
    let ext = &r.extended_palette;
    let bg_solid = controls_classic::settings_surface_bg(r, custom_bg);
    let card = controls_classic::flatten_rgba(ext.card_default, bg_solid);
    let mut p = r.pal;
    p.bg = bg_solid;
    p.text = controls_classic::flatten_rgba(ext.text_primary, card);
    p.dim = controls_classic::flatten_rgba(ext.text_secondary, card);
    let (card_rgba, fg_rgba) = (ColorRef::from_raw(card).to_rgba8(), ColorRef::from_raw(p.text).to_rgba8());
    if contrast_ratio(fg_rgba, card_rgba) < 4.5 {
        let (black, white) = (Rgba8::opaque(0, 0, 0), Rgba8::opaque(255, 255, 255));
        p.text = if contrast_ratio(black, card_rgba) >= contrast_ratio(white, card_rgba) { black } else { white }.to_colorref().raw();
    }
    theme_for_surface(&p, r.light, r.corners == CornerMode::Square, r.backdrop, custom_bg, aurora_on && r.era_variant.is_none(), card)
}

#[cfg(test)]
pub(super) fn theme_for(p: &winrust_common::style::Pal, s: winrust_common::style::Style, custom_bg: Option<u32>, aurora_on: bool, card: u32) -> Theme {
    theme_for_surface(p, s.light(), s.square(), winrust_common::style::preset_for(s).surface.backdrop, custom_bg, aurora_on, card)
}

pub(super) fn theme() -> Theme {
    use winrust_common::style as st;
    if let Some(at) = st::atmos::current() {
        let (p, square) = (at.pal, st::resolved().corners == st::CornerMode::Square);
        return Theme {
            themed: true, online: Some(at.online), good: at.good, warn: at.warn, bad: at.bad, on_accent: p.bg,
            bg: p.bg, card: at.surface, sep: p.line, hover: p.hover, accent: p.accent,
            fg: p.text, dim: p.dim, off: mix(p.bg, p.text, 0.24), square, glass: false, light: false,
        };
    }
    theme_from_resolved(&st::resolved(), st::custom_colors().map(|c| c[0]), glass::aurora_enabled())
}

/// Fills `r`; `d` is the corner diameter (0 = square corners). Rounded shapes go through GDI+ for smooth edges;
/// a GDI+ graphics per call keeps the order with the GDI text in between and follows the DC's clip.
pub(super) unsafe fn shape(dc: HDC, r: RECT, color: u32, d: i32) {
    unsafe {
        if d <= 0 {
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
        ink.body(14.5, label, RECT { top: r.top + p(7), bottom: r.top + p(29), ..lr }, fg, DT_LEFT);
        ink.body(12.0, h, RECT { top: r.top + p(27), bottom: r.bottom - p(7), ..lr }, dim, DT_LEFT);
    } else {
        ink.body(14.5, label, lr, fg, DT_LEFT);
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
    let w = (avail - p(48)).min(p(COL_MAX)).max(avail.min(p(200)));
    let l = p(SIDE) + (avail - w) / 2;
    (l, l + w)
}

/// The rows include a margin for antialiasing. The damage also covers both positions of the thumb.
#[derive(Clone, Copy)]
struct ScrollArea {
    rows: RECT,
    damage: RECT,
}

impl ScrollArea {
    fn new(cw: i32, ch: i32, dpi: i32) -> Option<Self> {
        let p = |v| v * dpi / 96;
        let (left, right) = col(cw, dpi);
        if left <= p(SIDE + 8) || right > cw - p(16) || ch <= p(HEAD) { return None; }
        let rows = RECT { left: left - p(8), top: p(HEAD), right: right + p(8), bottom: ch };
        Some(Self { rows, damage: RECT { right: cw, ..rows } })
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
    !a.home && (mini::back() || (a.page == SECURITY_PAGE && !security::is_home()) || (a.page == TOPBAR_PAGE && !topbar_opts::is_home()))
}

pub(super) fn back_rect(cw: i32, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let l = col(cw, dpi).0;
    RECT { left: l - p(4), top: p(30), right: l + p(32), bottom: p(66) }
}

/// Left and right end of a row's slider for a client width `cw`.
pub(super) fn track(cw: i32, dpi: i32) -> (i32, i32) {
    let p = |v: i32| v * dpi / 96;
    let (l, r) = col(cw, dpi);
    (r - p(24) - p(240).min((r - l) / 2), r - p(24))
}

/// The volume (0..=1) a click or drag at `x` means.
pub(super) fn slider_value(x: i32, l: i32, r: i32) -> f32 {
    (((x - l) as f32 / (r - l).max(1) as f32).clamp(0.0, 1.0) * 100.0).round() / 100.0
}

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
    Some(RECT { left: cl + p(16), top: top + p(10), right: cr - p(16), bottom: top + p(ROW_H * 4) - p(10) })
}

fn window_alpha(themed: bool, transparency: u8) -> u8 {
    if !themed { return 255; }
    let percent = transparency.min(winrust_common::style::atmos::MAX_TRANSPARENCY);
    (255 * (100 - u32::from(percent)) / 100) as u8
}

/// Dark or light borders, the border's colour and round corners (Windows 11; older Windows ignores the calls).
#[allow(dead_code)]
pub(super) fn frame_color(t:&Theme) -> u32 {
    mix(t.bg,t.fg,if t.light {0.2} else {0.32})
}

pub(super) unsafe fn frame(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Dwm::*;
    let t = theme();
    let r = winrust_common::style::resolved();
    let compact = mini::active();
    chrome::bump_theme_gen();
    if !compact && r.use_native_window_frame {
        winrust_common::chrome::lite::apply_chrome_lite(hwnd as isize, &r);
    } else {
        let set = |attr: i32, v: u32| unsafe { DwmSetWindowAttribute(hwnd, attr as u32, &v as *const u32 as _, 4) };
        winrust_common::style::set_dark_title_bar(hwnd, !t.light);
        let border = if compact { DWMWA_COLOR_NONE } else if t.themed { t.sep } else { r.extended_palette.stroke_secondary.to_colorref().raw() };
        set(DWMWA_BORDER_COLOR, border);
        let corner = if compact || t.square || winrust_common::chrome::nc_frame::needs_top_rounded_rgn(&r.geometry, false) {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        set(DWMWA_WINDOW_CORNER_PREFERENCE, corner as u32);
    }
    unsafe { chrome_classic::sync_top_rounded_rgn(hwnd) };
    if !compact {
        let tier = winrust_common::style::effective_tier(&winrust_common::style::system_theme_context(), r.material_tier, false, false);
        let req = chrome_classic::backdrop_request_for(&r);
        let act = winrust_common::materials::select_os_backdrop(winrust_common::windows_build(), req, tier, false, false, r.extended_palette.window_client.to_colorref());
        let _ = winrust_common::materials::apply_os_backdrop(hwnd as isize, act);
    }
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
    let r = winrust_common::style::resolved();
    let mono = winrust_common::style::style().mono() || winrust_common::style::atmos::current().is_some();
    let body_f = controls_classic::resolve_role_font(&r, winrust_common::style::TypographyRole::Body, false);
    let title_f = controls_classic::resolve_role_font(&r, winrust_common::style::TypographyRole::Title, false);
    let face = body_f.family.as_str();
    APP.with_borrow_mut(|a| {
        let same_face = LAST_FACE.with_borrow(|f| f.as_str() == face);
        if a.fonts[0] != 0 && a.mono == mono && same_face && a.fonts_dpi == a.dpi {
            return;
        }
        let font = |h: f32, w: i32, face: &str| unsafe { CreateFontW(-((h * a.dpi as f32 / 96.0).round() as i32), 0, 0, 0, w, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) as isize };
        let icons = winrust_common::style::icon_face();
        let new = [font(14.5, body_f.weight as i32, face), font(25.0, title_f.weight as i32, &title_f.family), font(16.0, 400, icons), font(12.0, 400, face), font(14.5, 600, face), font(13.0, 400, icons), font(10.0, 400, icons)];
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

/// The floating bar at the bottom of the content column and, inside it, the text field of a prompt (device px).
pub(super) fn bar(cw: i32, ch: i32, dpi: i32) -> (RECT, RECT) {
    let p = |v: i32| v * dpi / 96;
    let (cl, cr) = col(cw, dpi);
    let w = (cr - cl).min(p(620));
    let l = cl + (cr - cl - w) / 2;
    let r = RECT { left: l, top: ch - p(78), right: l + w, bottom: ch - p(24) };
    let e = RECT { left: r.left + w * 11 / 20, top: r.top + p(12), right: r.right - p(12), bottom: r.bottom - p(12) };
    (r, e)
}
mod cache;
pub(crate) mod controls_classic;
mod ink;
mod menu_ui;
mod paint;
mod popups;
mod rows;
mod values;
mod video;

pub(super) use cache::clear_caches;
#[cfg(test)]
pub(super) use cache::scaled_wallpaper;
pub(super) use ink::Ink;
pub(super) use menu_ui::{menu_row, paint_detail, paint_item};
pub(super) use paint::{invalidate_sidebar, invalidate_scroll, paint, prepare_large};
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
    fn theme_switches_between_aurora_and_solid_background() {
        use winrust_common::style::{ALL, PALS, Style};
        let pal = |s: Style| &PALS[ALL.iter().position(|&v| v == s).unwrap()];
        let norm = pal(Style::Normal);
        let card_dark = mix(norm.bg, norm.text, 0.06);

        let aurora = theme_for(norm, Style::Normal, None, true, card_dark);
        assert!(aurora.glass);
        assert_eq!(aurora.bg, rgb(34, 40, 58));

        let solid = theme_for(norm, Style::Normal, None, false, card_dark);
        assert!(!solid.glass);
        assert_eq!(solid.bg, rgb(22, 22, 24));
        assert_eq!(solid.card, card_dark);

        let custom = rgb(16, 32, 48);
        let solid_custom = theme_for(norm, Style::Normal, Some(custom), false, mix(custom, norm.text, 0.06));
        assert!(!solid_custom.glass);
        assert_eq!(solid_custom.bg, custom);

        let light = theme_for(pal(Style::Win11Light), Style::Win11Light, None, false, rgb(255, 255, 255));
        assert!(!light.glass && light.light);
        assert_eq!(light.bg, rgb(243, 243, 243));
        assert_eq!(light.card, rgb(255, 255, 255));
    }
}
