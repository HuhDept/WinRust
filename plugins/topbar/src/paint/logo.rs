//! Start button navigation metrics and Start/Windows logo rendering.

use super::*;

/// Persisted user choice for the Start button logo (`topbar-start-icon.txt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum StartLogoStyle {
    FollowTheme = 0,
    Win10 = 1,
    Win11 = 2,
    Custom = 3,
}

impl StartLogoStyle {
    pub(crate) fn from_opt(v: u32) -> Self {
        match v {
            1 => Self::Win10,
            2 => Self::Win11,
            3 => Self::Custom,
            _ => Self::FollowTheme,
        }
    }

    #[cfg(test)]
    pub(crate) fn next(self) -> Self {
        match self {
            Self::FollowTheme => Self::Win10,
            Self::Win10 => Self::Win11,
            Self::Win11 => Self::Custom,
            Self::Custom => Self::FollowTheme,
        }
    }
}

/// Concrete Start logo artwork to draw after applying theme fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedStartLogo {
    Win7Orb,
    WinXpPill,
    Win8Perspective,
    Win98Flag,
    Mac,
    Terminal,
    Minimal,
    Win10,
    Win11,
    Custom,
}

pub(crate) fn resolve_start_logo(opt_val: u32, theme_logo: i18n::style::StartLogoKind) -> ResolvedStartLogo {
    match StartLogoStyle::from_opt(opt_val) {
        StartLogoStyle::FollowTheme => match theme_logo {
            i18n::style::StartLogoKind::Win11 => ResolvedStartLogo::Win11,
            i18n::style::StartLogoKind::Win8Perspective => ResolvedStartLogo::Win8Perspective,
            i18n::style::StartLogoKind::Win7Orb => ResolvedStartLogo::Win7Orb,
            i18n::style::StartLogoKind::WinXpPill => ResolvedStartLogo::WinXpPill,
            i18n::style::StartLogoKind::Win98Flag => ResolvedStartLogo::Win98Flag,
            i18n::style::StartLogoKind::Mac => ResolvedStartLogo::Mac,
            i18n::style::StartLogoKind::Terminal => ResolvedStartLogo::Terminal,
            i18n::style::StartLogoKind::Minimal => ResolvedStartLogo::Minimal,
        },
        StartLogoStyle::Win10 => ResolvedStartLogo::Win10,
        StartLogoStyle::Win11 => ResolvedStartLogo::Win11,
        StartLogoStyle::Custom => ResolvedStartLogo::Custom,
    }
}

/// Resolves the active Start logo with proper precedence:
/// `user_overrides.start_logo` > `Custom` image > classic era signature logo > legacy `Opt::StartLogo` > preset.
pub(crate) fn effective_start_logo(
    opt_val: u32,
    theme_logo: i18n::style::StartLogoKind,
    user_override: Option<i18n::style::StartLogoKind>,
    is_classic_era: bool,
) -> ResolvedStartLogo {
    if let Some(ov) = user_override {
        return resolve_start_logo(0, ov);
    }
    if StartLogoStyle::from_opt(opt_val) == StartLogoStyle::Custom {
        return ResolvedStartLogo::Custom;
    }
    if is_classic_era
        && matches!(
            theme_logo,
            i18n::style::StartLogoKind::WinXpPill
                | i18n::style::StartLogoKind::Win7Orb
                | i18n::style::StartLogoKind::Win8Perspective
                | i18n::style::StartLogoKind::Win98Flag
        )
    {
        return resolve_start_logo(0, theme_logo);
    }
    resolve_start_logo(opt_val, theme_logo)
}

/// Pure helper: whether the Win8 hot-corner Start button is currently revealed
/// (`true` when hovered or Start menu is open, or when hot-corner hiding is disabled).
pub(crate) fn start_hot_corner_revealed(hot_corner: bool, start_hovered: bool, start_open: bool) -> bool {
    !hot_corner || start_hovered || start_open
}

/// Hot-corner trigger width (px) at the start edge when `start_button_hot_corner` hides Start at rest.
pub(crate) fn start_hot_corner_trigger_px(scale: f32) -> i32 {
    (12.0 * scale.max(0.5)).round() as i32
}

/// Whether the active bar is in Windows 8 hot-corner mode (Start hidden until corner hover).
pub(crate) fn is_start_hot_corner() -> bool {
    !vert() && !mac_dock() && i18n::style::resolved_bar().start_button_hot_corner
}

fn active_start_logo() -> ResolvedStartLogo {
    let r = i18n::style::resolved_bar();
    let ov = i18n::style::user_overrides().start_logo;
    effective_start_logo(opt(Opt::StartLogo), r.start_logo, ov, r.era_variant.is_some())
}

/// Pure helper computing the reserved Start button width in physical px.
pub(crate) fn start_button_width_for(
    resolved: ResolvedStartLogo,
    show_text: bool,
    vertical: bool,
    label_w_dip: i32,
    scale: f32,
    default_bw: i32,
) -> i32 {
    if !vertical && resolved == ResolvedStartLogo::WinXpPill {
        let dip = super::logo_classic::xp_pill_width_dip(show_text, label_w_dip);
        return ((dip as f32 * scale.max(0.5)).round() as i32).max(default_bw);
    }
    if !vertical && resolved == ResolvedStartLogo::Win7Orb {
        return ((40.0 * scale.max(0.5)).round() as i32).max(default_bw);
    }
    default_bw
}

/// Reserved width (px) of the Start button for the active theme and scale.
pub(crate) fn start_button_width(default_bw: i32) -> i32 {
    let r = i18n::style::resolved_bar();
    let resolved = active_start_logo();
    let label_chars = super::logo_classic::xp_start_label().chars().count() as i32;
    let label_w_dip = (label_chars * 8).clamp(36, 96);
    start_button_width_for(resolved, r.start_pill_show_text, vert(), label_w_dip, display_scale(), default_bw)
}

/// Whether the active Start button is rendered as `WinXpPill` on a horizontal bar.
pub(crate) fn is_xp_start_pill() -> bool {
    !vert() && active_start_logo() == ResolvedStartLogo::WinXpPill
}

/// Whether the active Start button is rendered as `Win7Orb`.
pub(crate) fn is_win7_start_orb() -> bool {
    active_start_logo() == ResolvedStartLogo::Win7Orb
}

/// Computes `(tile_px, gap_px)` for the four-square Windows 11 Start logo.
/// At 100% scale with Auto (`nav_px == None`), draws a 21 px logo (two 10 px tiles + 1 px gap)
/// when space permits, while respecting fixed navigation sizes and never clipping or overlapping.
pub(crate) fn win11_metrics(slot: i32, nav_px: Option<i32>, scale: f32, hover: f32, press: f32) -> (i32, i32) {
    let scale = scale.max(0.5);
    let gap = (scale as i32).max(1);
    let margin = (scale as i32).max(1);
    let max_total = (slot - 2 * margin).max(1);
    let max_tile = ((max_total - gap) / 2).max(1);
    let auto_tile = ((10.0 * scale).round() as i32).max(1);
    let base = app_icon::start_tile(nav_px, gap, auto_tile);
    let t = (base as f32 * (1.0 + 0.12 * hover) * (1.0 - 0.2 * press)).round() as i32;
    (t.clamp(1, max_tile), gap)
}

/// Computes the side length in pixels for the four perspective panes of the Windows 10 Start logo.
pub(crate) fn win10_side(slot: i32, nav_px: Option<i32>, scale: f32, hover: f32, press: f32, in_orb: bool) -> f32 {
    let scale = scale.max(0.5);
    let margin = (scale as i32).max(1);
    let max_side = (slot - 2 * margin).max(1) as f32;
    let min_side = 6.0f32.min(max_side);
    let base = if in_orb {
        slot as f32 * 0.40
    } else if let Some(px) = nav_px {
        px as f32
    } else {
        slot as f32 * 0.48
    };
    (base * (1.0 + 0.08 * hover) * (1.0 - 0.10 * press)).clamp(min_side, max_side)
}

/// The Start logo follows only a fixed button size; "Use Icons" keeps its own scale.
/// Use the same scaled size on each bar without changing hit targets.
pub(crate) fn navigation_px(r: RECT) -> Option<i32> {
    app_icon::navigation_px(opt(Opt::NavigationIconPx), display_scale(), (r.right - r.left).min(r.bottom - r.top))
}

/// The size of glyph buttons on this bar: "Use Icons" follows the Icons percentage of the app icon size (#3763).
pub(crate) fn glyph_px(r: RECT) -> Option<i32> {
    let icons = i18n::style::icon_size();
    let (w, h) = crate::barmon::screen_px();
    let app = app_icon::logical(i18n::style::bar_size(), icons, opt(Opt::AppIconPx), w, h, display_scale());
    app_icon::glyph_px(opt(Opt::NavigationIconPx), app, icons, display_scale(), (r.right - r.left).min(r.bottom - r.top))
}

unsafe fn draw_resolved_logo(dc: HDC, r: RECT, hover: f32, press: f32, kind: ResolvedStartLogo) {
    match kind {
        ResolvedStartLogo::Win7Orb => super::logo_classic::win7_orb_logo(dc, r, hover, press),
        ResolvedStartLogo::WinXpPill => super::logo_classic::winxp_pill_logo(dc, r, hover, press),
        ResolvedStartLogo::Win8Perspective => win10_logo(dc, r, hover, press, false),
        ResolvedStartLogo::Win98Flag => super::logo_classic::win98_flag_logo(dc, r, hover, press),
        ResolvedStartLogo::Mac => super::logo_classic::mac_logo(dc, r, hover, press),
        ResolvedStartLogo::Terminal => super::logo_classic::terminal_logo(dc, r, hover, press),
        ResolvedStartLogo::Minimal => super::logo_classic::minimal_logo(dc, r, hover, press),
        ResolvedStartLogo::Win10 => win10_logo(dc, r, hover, press, false),
        ResolvedStartLogo::Win11 | ResolvedStartLogo::Custom => win11_logo(dc, r, hover, press),
    }
}

pub(crate) unsafe fn start_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let theme_logo = i18n::style::resolved_bar().start_logo;
    match active_start_logo() {
        ResolvedStartLogo::Custom if start_icon::draw(dc, r, hover, press) => {}
        ResolvedStartLogo::Custom => draw_resolved_logo(dc, r, hover, press, resolve_start_logo(0, theme_logo)),
        other => draw_resolved_logo(dc, r, hover, press, other),
    }
}

/// The Windows 11 Start logo: four flat accent-tinted squares, growing gently on hover and squeezing on click.
unsafe fn win11_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let p = i18n::style::bar_pal();
    let slot = (r.right - r.left).min(r.bottom - r.top);
    let (t, gap) = win11_metrics(slot, navigation_px(r), display_scale(), hover, press);
    let total = 2 * t + gap;
    let x0 = (r.left + r.right - total) / 2;
    let y0 = (r.top + r.bottom - total) / 2;
    let step = t + gap;
    let tint = [mix(p.accent, p.text, 0.35), mix(p.accent, p.text, 0.15), mix(p.accent, p.text, 0.15), p.accent];
    for (k, (dx, dy)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
        let (px, py) = (x0 + dx * step, y0 + dy * step);
        unsafe { fill(dc, RECT { left: px, top: py, right: px + t, bottom: py + t }, tint[k], sc(3)) };
    }
}

/// The Windows 10 Start logo: four light panes in a gentle perspective (the right side a little taller), growing on
/// hover and squeezing on click. Tinted to match the active theme's text and accent colours.
unsafe fn win10_logo(dc: HDC, r: RECT, hover: f32, press: f32, in_orb: bool) {
    use windows_sys::Win32::Graphics::GdiPlus::{GdipFillPolygonI, Point};
    let p = i18n::style::bar_pal();
    let slot = (r.right - r.left).min(r.bottom - r.top);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let side = win10_side(slot, navigation_px(r), display_scale(), hover, press, in_orb);
    let col = mix(i18n::style::bar_icon_ink(), p.accent, (0.55 * hover).min(1.0));
    let (x0, x1) = (cx - side / 2.0, cx + side / 2.0);
    let (tl, bl) = (cy - side * 0.42, cy + side * 0.42);
    let (tr, br) = (cy - side * 0.50, cy + side * 0.50);
    let gap = (side * 0.085).max(1.0);
    let half = gap / 2.0;
    let xm = (x0 + x1) / 2.0;
    let edge = |x: f32| {
        let t = ((x - x0) / side).clamp(0.0, 1.0);
        (tl + (tr - tl) * t, bl + (br - bl) * t)
    };
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        // no GDI+: four plain panes, better than nothing
        let q = side * 0.42;
        for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let l = (cx + sx * (q + gap) / 2.0 - q / 2.0).round() as i32;
            let t = (cy + sy * (q + gap) / 2.0 - q / 2.0).round() as i32;
            fill(dc, RECT { left: l, top: t, right: l + q.round() as i32, bottom: t + q.round() as i32 }, col, 0);
        }
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut br: *mut GpSolidFill = null_mut();
    let argb = 0xFF00_0000 | (col & 255) << 16 | (col & 0xFF00) | (col >> 16 & 255);
    GdipCreateSolidFill(argb, &mut br);
    let pane = |xa: f32, xb: f32, top: bool| {
        if br.is_null() {
            return;
        }
        let (ta, ba) = edge(xa);
        let (tb, bb) = edge(xb);
        let (ma, mb) = ((ta + ba) / 2.0, (tb + bb) / 2.0);
        let q = |x: f32, y: f32| Point { X: x.round() as i32, Y: y.round() as i32 };
        let pts = if top { [q(xa, ta), q(xb, tb), q(xb, mb - half), q(xa, ma - half)] } else { [q(xa, ma + half), q(xb, mb + half), q(xb, bb), q(xa, ba)] };
        GdipFillPolygonI(g, br as *mut GpBrush, pts.as_ptr(), 4, FillModeAlternate);
    };
    for (xa, xb) in [(x0, xm - half), (xm + half, x1)] {
        pane(xa, xb, true);
        pane(xa, xb, false);
    }
    if !br.is_null() {
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_start_logo_dispatches_all_modes_and_out_of_range() {
        use i18n::style::StartLogoKind;
        assert_eq!(resolve_start_logo(0, StartLogoKind::Win7Orb), ResolvedStartLogo::Win7Orb);
        assert_eq!(resolve_start_logo(0, StartLogoKind::Win11), ResolvedStartLogo::Win11);
        assert_eq!(resolve_start_logo(1, StartLogoKind::Win7Orb), ResolvedStartLogo::Win10);
        assert_eq!(resolve_start_logo(1, StartLogoKind::Win11), ResolvedStartLogo::Win10);
        assert_eq!(resolve_start_logo(2, StartLogoKind::Win7Orb), ResolvedStartLogo::Win11);
        assert_eq!(resolve_start_logo(2, StartLogoKind::Win11), ResolvedStartLogo::Win11);
        assert_eq!(resolve_start_logo(3, StartLogoKind::Win7Orb), ResolvedStartLogo::Custom);
        assert_eq!(resolve_start_logo(3, StartLogoKind::Win11), ResolvedStartLogo::Custom);
        for bad in [4, 99, u32::MAX] {
            assert_eq!(resolve_start_logo(bad, StartLogoKind::Win7Orb), ResolvedStartLogo::Win7Orb);
            assert_eq!(resolve_start_logo(bad, StartLogoKind::Win11), ResolvedStartLogo::Win11);
        }
    }

    #[test]
    fn resolve_start_logo_maps_all_seven_start_logo_kinds_distinctly() {
        use i18n::style::StartLogoKind;
        let cases = [
            (StartLogoKind::Win11, ResolvedStartLogo::Win11),
            (StartLogoKind::Win8Perspective, ResolvedStartLogo::Win8Perspective),
            (StartLogoKind::Win7Orb, ResolvedStartLogo::Win7Orb),
            (StartLogoKind::WinXpPill, ResolvedStartLogo::WinXpPill),
            (StartLogoKind::Win98Flag, ResolvedStartLogo::Win98Flag),
            (StartLogoKind::Mac, ResolvedStartLogo::Mac),
            (StartLogoKind::Terminal, ResolvedStartLogo::Terminal),
            (StartLogoKind::Minimal, ResolvedStartLogo::Minimal),
        ];
        for (kind, expected) in cases {
            assert_eq!(resolve_start_logo(0, kind), expected, "{kind:?} must map to its own renderer");
        }
        assert!(!start_hot_corner_revealed(true, false, false));
        assert!(start_hot_corner_revealed(true, true, false));
        assert!(start_hot_corner_revealed(true, false, true));
        assert!(start_hot_corner_revealed(false, false, false));
        assert_eq!(start_hot_corner_trigger_px(1.0), 12);
        assert_eq!(start_hot_corner_trigger_px(1.5), 18);
    }

    #[test]
    fn effective_start_logo_preserves_classic_xp_and_win7_logos_over_legacy_opt() {
        use i18n::style::StartLogoKind;
        // Classic era WinXpPill and Win7Orb are NOT hijacked by a stale legacy Opt::StartLogo (Win10=1 or Win11=2).
        assert_eq!(effective_start_logo(2, StartLogoKind::WinXpPill, None, true), ResolvedStartLogo::WinXpPill);
        assert_eq!(effective_start_logo(1, StartLogoKind::WinXpPill, None, true), ResolvedStartLogo::WinXpPill);
        assert_eq!(effective_start_logo(2, StartLogoKind::Win7Orb, None, true), ResolvedStartLogo::Win7Orb);
        assert_eq!(effective_start_logo(1, StartLogoKind::Win7Orb, None, true), ResolvedStartLogo::Win7Orb);
        // Explicit UserOverrides.start_logo always wins (universal overridability).
        assert_eq!(
            effective_start_logo(2, StartLogoKind::WinXpPill, Some(StartLogoKind::Win11), true),
            ResolvedStartLogo::Win11
        );
        // Custom image file still wins when no explicit UserOverrides.start_logo is set.
        assert_eq!(effective_start_logo(3, StartLogoKind::WinXpPill, None, true), ResolvedStartLogo::Custom);
        // Non-classic presets still honour legacy Opt::StartLogo.
        assert_eq!(effective_start_logo(1, StartLogoKind::Win11, None, false), ResolvedStartLogo::Win10);
        assert_eq!(effective_start_logo(2, StartLogoKind::Win7Orb, None, false), ResolvedStartLogo::Win11);
    }

    #[test]
    fn xp_pill_reserves_elastic_width_for_hit_testing_when_text_shown() {
        let with_text = start_button_width_for(ResolvedStartLogo::WinXpPill, true, false, 48, 1.0, 40);
        assert!((96..=140).contains(&with_text), "with_text={with_text}");
        let icon_only = start_button_width_for(ResolvedStartLogo::WinXpPill, false, false, 48, 1.0, 40);
        assert_eq!(icon_only, 40);
        // Vertical bar keeps default slot width
        assert_eq!(start_button_width_for(ResolvedStartLogo::WinXpPill, true, true, 48, 1.0, 40), 40);
        // Win7Orb reserves at least 40 DIP scaled
        assert_eq!(start_button_width_for(ResolvedStartLogo::Win7Orb, true, false, 48, 1.0, 36), 40);
        assert_eq!(start_button_width_for(ResolvedStartLogo::Win7Orb, true, false, 48, 1.5, 40), 60);
    }

    #[test]
    fn start_logo_style_cycles_in_order_and_falls_back_on_invalid() {
        let s0 = StartLogoStyle::from_opt(0);
        assert_eq!(s0, StartLogoStyle::FollowTheme);
        let s1 = s0.next();
        assert_eq!(s1, StartLogoStyle::Win10);
        assert_eq!(s1 as u32, 1);
        let s2 = s1.next();
        assert_eq!(s2, StartLogoStyle::Win11);
        assert_eq!(s2 as u32, 2);
        let s3 = s2.next();
        assert_eq!(s3, StartLogoStyle::Custom);
        assert_eq!(s3 as u32, 3);
        assert_eq!(s3.next(), StartLogoStyle::FollowTheme);
        assert_eq!(StartLogoStyle::from_opt(42), StartLogoStyle::FollowTheme);
    }

    #[test]
    fn win11_metrics_draws_21px_at_100_percent_auto_and_respects_fixed_and_narrow_slots() {
        // 100% scale, Auto, normal 48 px bar (slot ~ 40 px): 2 * 10 + 1 = 21 px
        let (t, gap) = win11_metrics(40, None, 1.0, 0.0, 0.0);
        assert_eq!((t, gap), (10, 1));
        assert_eq!(2 * t + gap, 21);

        // 200% scale, Auto: 2 * 20 + 2 = 42 px
        let (t2, gap2) = win11_metrics(80, None, 2.0, 0.0, 0.0);
        assert_eq!((t2, gap2), (20, 2));
        assert_eq!(2 * t2 + gap2, 42);

        // Fixed navigation icon size takes precedence via app_icon::start_tile
        let (tf, gf) = win11_metrics(40, Some(24), 1.0, 0.0, 0.0);
        assert_eq!(tf, app_icon::start_tile(Some(24), gf, 10));
        assert_eq!((tf, gf), (11, 1));
        let (ts, gs) = win11_metrics(40, Some(16), 1.0, 0.0, 0.0);
        assert_eq!((ts, gs), (7, 1));

        // Narrow and tiny bar slots clamp without clipping or overlapping
        for slot in [6, 12, 18, 22] {
            let (tn, gn) = win11_metrics(slot, None, 1.0, 1.0, 0.0);
            assert!(tn >= 1 && gn >= 1);
            assert!(2 * tn + gn <= slot - 2, "slot={slot} total={} > {}", 2 * tn + gn, slot - 2);
        }
        let (tmin, gmin) = win11_metrics(2, None, 1.0, 0.0, 0.0);
        assert_eq!((tmin, gmin), (1, 1));
    }

    #[test]
    fn start_logo_keeps_its_own_auto_size_when_button_icons_use_icons() {
        // "Use Icons" (0) keeps None on the Start path, without reading the user's AppData setting.
        let auto = app_icon::navigation_px(0, 1.0, 48);
        assert_eq!(auto, None);
        let (t, gap) = win11_metrics(40, auto, 1.0, 0.0, 0.0);
        assert_eq!((2 * t + gap, gap), (21, 1));
        let (t150, gap150) = win11_metrics(60, app_icon::navigation_px(0, 1.5, 72), 1.5, 0.0, 0.0);
        assert_eq!((2 * t150 + gap150, gap150), (31, 1)); // 150% scale with 60% Icons stays 31 px
        assert!((win10_side(40, auto, 1.0, 0.0, 0.0, false) - 19.2).abs() < 0.01);
    }

    #[test]
    fn win10_side_respects_orb_auto_fixed_and_narrow_bounds() {
        // Win7 orb keeps original 0.40 proportion
        assert!((win10_side(40, None, 1.0, 0.0, 0.0, true) - 16.0).abs() < 0.01);
        // Standalone Auto scales cleanly and stays inside slot
        let auto = win10_side(40, None, 1.0, 0.0, 0.0, false);
        assert!((16.0..=24.0).contains(&auto), "auto={auto}");
        // Fixed navigation icon size overrides Auto when standalone
        assert!((win10_side(40, Some(28), 1.0, 0.0, 0.0, false) - 28.0).abs() < 0.01);
        // Narrow slots clamp within slot - 2*margin
        for slot in [8, 14, 20] {
            let s = win10_side(slot, Some(32), 1.0, 1.0, 0.0, false);
            assert!(s <= (slot - 2) as f32 && s >= 1.0, "slot={slot} side={s}");
        }
    }
}

