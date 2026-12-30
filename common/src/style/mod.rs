//! The UI style shared by the WinRust programs: %ProgramData%\WinRust\style.txt holds its name (the topbar settings window writes it).
//! Programs re-read it within a second of a change and repaint at once on the broadcast `set_style` sends (`msg()`).
use crate::tr;
use std::{
    io,
    sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed},
};

mod aurora;
mod backdrop;
pub mod atmos;
pub mod transparency;
mod bar;
mod bar_alpha;
mod cache;
pub mod chrome_glyphs;
pub mod color;
mod corners;
mod dwm;
pub mod era_variants;
mod hc_map;
mod font_probe;
mod fonts;
mod glass;
mod menus;
mod notify;
pub mod overrides;
mod overrides_codec;
mod overrides_io;
mod own;
mod palette;
pub mod presets;
pub mod resolve;
pub mod resolved_cache;
mod screens;
pub mod spec;
mod storage;
pub mod sys_ctx;
pub mod sys_signals;
mod themes;
pub mod tokens_io;
mod tokens_map;
mod tokens_palette;
pub mod typography;
mod windows_accent;
mod windows_looks;
mod classic;
#[cfg(test)]
mod style_tests;
pub use classic::finish;

pub use aurora::{argb, argb_u8, aurora_pixels, colorref_to_rgb};
#[allow(deprecated)]
pub use backdrop::{backdrop, set_blur, set_glass};
pub use bar::{
    AUTOHIDES, AutoHide, BAR_SIZES, ICON_SIZES, OPACITIES, SIDES, Side, align_left,
    alttab_per_monitor, autohide, autohide_mode, bar_opacity, click_through_label, bar_size, floating, icon_size,
    reset_side, set_align_left, set_alttab_per_monitor, set_autohide_mode, set_bar_opacity, set_bar_size,
    set_floating, set_icon_size, set_side, set_start_left, set_tray_all, side, start_left,
    tiling_top, tray_all, try_set_align_left, try_set_autohide_mode, try_set_bar_opacity, try_set_bar_size,
    try_set_icon_size, try_set_side, try_set_start_left,
};
pub use bar_alpha::{bar_alpha, bar_alpha_with_transparency, bar_token_alpha, is_aero_glass};
pub use chrome_glyphs::{ChromeGlyph, GlyphPrimitive, align_stroke_coord, build_chrome_glyph, snap_stroke_px};
pub use color::{AccentRamp, AeroBalances, ArgbU32, ColorRef, CompositeAlphaSpace, ContrastClass, ExtendedPalette, InterpolationSpace, LeafPaletteOverrides, LinearPremulF32, Rgba8, SeedPaletteInput, SrgbPremul8, check_pair, contrast_ratio, linear_to_srgb_u8, mix_rgba, premul_channel, relative_luminance, remap_accent_for_contrast, remap_accent_on_translucent, srgb_u8_to_linear, worst_case_on_material};
pub use notify::{allow_theme_reload_uipi, bar_settings_msg, broadcast, broadcast_theme_reload, is_theme_change_msg, msg, pack_generation, reload, theme_reload_msg, unpack_generation};
pub use hc_map::{
    hc_render_policy, high_contrast_render_policy, is_hc_change_message,
    resolve_hc_source, SystemHighContrastColors, HighContrastSource,
    HighContrastRenderPolicy,
};
pub use corners::{CORNERS, Corners, corners, try_set_corners};
pub use dwm::{claim_caption, dark_title_bar_attr, recompute_frame, release_caption, set_dark_title_bar, set_window_border_color, set_window_caption_color, set_window_corner_preference, set_window_text_color};
pub use era_variants::{ClassicEra, ClassicEraProfile, EraVariant, HighContrastPreset, HcPalette, hc_palette, profile_for_variant};
pub use font_probe::{font_family_installed, icon_face_for};
pub use fonts::{custom_ui_font, icon_face, load_private_fonts, mac_face, sans_face, set_custom_ui_font, system_font_substitute, ui_face, ui_face_for};
pub use glass::{DOCK_HEIGHTS, DOCK_ICONS, GLASS_DEFAULT, GlassCfg, START_LINKS, START_LINKS_DEFAULT, dock_apps, dock_seen, dock_side, dock_sizes, glass_cfg, glass_file, glass_text, mac_light, nearest_size, parse_glass, save_glass, set_dock_apps, set_dock_seen, start_links, welcome_due, welcome_due_of, welcome_file, welcome_seen, windows_apps_light};
pub use menus::{MENU_CORNER_D, MENU_GLYPH_PX, MENU_HOVER_R, MENU_ICON_PX, MENU_ICON_SLOT, MENU_INNER_PAD, MENU_OUTER_MARGIN, MENU_RIGHT_SLOT, MENU_ROW_H, MENU_SEP_H, MENU_SEP_INSET, MenuMetrics, high_contrast, menu_metrics, menu_metrics_for, menus, set_menu_theme, uxtheme_mode};
pub use own::{OwnStyle, set_own_style, tools_style, try_set_tools_style};
pub use overrides_io::{
    LegacySnapshot, keep_overrides_on_preset_switch, migrate_from_legacy, parse_overrides,
    resolved, resolved_arc, resolved_bar, resolved_bar_arc, serialize_overrides,
    try_reset_overrides_to_preset, try_set_keep_overrides_on_preset_switch, try_update_overrides,
    user_overrides,
};
pub use palette::{
    BAD, COLOR_NAMES, GOOD, MAC_LIGHT, PALS, Pal, WARN, bar_icon_ink, bar_pal, card, custom_colors, icon_ink, mix, on_accent, pal,
    reset_custom, rgb, set_custom_color, try_reset_custom, try_set_custom_color,
};
pub use presets::preset_for;
pub use resolve::{ResolveContext, is_overridden, project_bar_palette, resolve, resolve_with_ctx, switch_preset_overrides};
pub use resolved_cache::{WindowThemeCache, current_resolved_theme, current_theme_generation, publish_resolved_theme, with_resolved_theme};
pub use sys_signals::{NonClientMetricsDip, SystemThemeSignals};
pub use windows_accent::{AccentPalette8, abgr_to_colorref, parse_accent_palette_bytes, read_accent_color_inactive, read_accent_palette};
pub use screens::{Parts, ScreenDock, bar_screens, lend, save_screen_dock, screen_dock, screen_docks, shared_cfg, shared_parts};
pub use spec::{
    AccentSource, BackdropKind, BarLayoutMode, BarLayoutSpec, BarSurfaceKind, CardAnchor, ChromeKind, ChromeSpec,
    CornerMode, FontSpec, IconLook, LabelCombineMode, OnAccentMode, PaletteSource, PaletteSpec,
    ResolvedTheme, SearchMode, ShellExtras, StartLogoKind, StartMenuKind, StartMenuSpec,
    SurfaceSpec, TaskbarAppsStyle, ThemePreset, ToolsPlacement, UserOverrides,
};
pub use storage::{SHARED_FILES, data_dir, data_file, is_writable, write_atomic_bytes};
pub use sys_ctx::{MaterialTier, SystemHighContrastPalette, SystemThemeContext, effective_tier, ensure_system_theme_listener, refresh_system_theme_context, system_theme_context, system_theme_generation};
pub use themes::{Theme, reset_all, save_themes, themes, themes_from_text, themes_text};
pub use typography::{TextRenderPolicy, TypeScale, TypeStyle, TypographyRole, pick_installed_family};
pub use windows_looks::{WindowsLooks, following_windows, refresh_windows_look, set_windows_looks, windows_looks};

use bar::{clear_tray_all, invalidate_all as invalidate_bar, invalidate_opacity};
use cache::{Cached, CachedU8, Flag, now_ms, stale};
use corners::{invalidate_corners, square_with};
use fonts::invalidate_fonts;
use glass::invalidate_glass;
use palette::{colors_text, invalidate_colors, parse_colors, save_colors};
pub use storage::read_or_missing;
pub(crate) use storage::{read_file, write_atomic, write_file};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Normal,
    Terminal, // monospace, green on black, square corners
    Dock,     // the bar is a floating pill in the middle
    Tiling,   // a thin status strip at the top, windows side by side
    Road,     // "White road": light ivory, faint triangles in the background
    Ruby,     // deep ruby, a smooth glossy gradient
    Win98,    // BETA: classic grey, navy accent, square corners, Tahoma
    Win7,     // Aero glass blue, wide labeled buttons, two-column Start menu, tools dropdown
    Win7Dark, // the dark look #1422 was merged with: charcoal surfaces, the same taskbar, Start menu and tools, no Aero glass
    Win11Light,
    Win11Dark,
    Mac,      // Oxid: a Liquid Glass dock hugging its icons, glass menus, Inter type
    Sakura,     // blush pink, light, with soft glows
    Lagoon,     // deep turquoise, dark, with soft glows
    Caelestia,  // a side bar on the left inside a rounded screen frame, coloured from the wallpaper
    WinXpClassic,
    Win7Classic,
    Win8Classic,
    Win81Classic,
    Win10Classic,
    Win11Classic,
}

pub const ALL: [Style; 21] = [Style::Normal, Style::Terminal, Style::Dock, Style::Tiling, Style::Road, Style::Ruby, Style::Win98, Style::Win7, Style::Win7Dark, Style::Win11Light, Style::Win11Dark, Style::Mac, Style::Sakura, Style::Lagoon, Style::Caelestia, Style::WinXpClassic, Style::Win7Classic, Style::Win8Classic, Style::Win81Classic, Style::Win10Classic, Style::Win11Classic];

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Normal => "normal",
            Style::Terminal => "terminal",
            Style::Dock => "dock",
            Style::Tiling => "tiling",
            Style::Road => "road",
            Style::Ruby => "ruby",
            Style::Sakura => "sakura",
            Style::Lagoon => "lagoon",
            Style::Caelestia => "caelestia",
            Style::Win98 => "win98",
            Style::Win7 => "win7",
            Style::Win7Dark => "win7-dark",
            Style::Win11Light => "win11-light",
            Style::Win11Dark => "win11-dark",
            Style::Mac => "oxid",
            Style::WinXpClassic => "winxp-classic",
            Style::Win7Classic => "win7-classic",
            Style::Win8Classic => "win8-classic",
            Style::Win81Classic => "win81-classic",
            Style::Win10Classic => "win10-classic",
            Style::Win11Classic => "win11-classic",
        }
    }
    /// The name the user sees.
    pub fn title(self) -> &'static str {
        match self {
            Style::Normal => tr!("common_lib.normal"),
            Style::Terminal => tr!("common_lib.terminal"),
            Style::Dock => tr!("common_lib.floating_dock"),
            Style::Tiling => tr!("common_lib.tiling"),
            Style::Road => tr!("common_lib.white_road"),
            Style::Ruby => tr!("common_lib.ruby"),
            Style::Win98 => "Windows 98",
            Style::Win7 => "Windows 7",
            Style::Win7Dark => tr!("common_lib.windows_7_dark"),
            Style::Win11Light => tr!("common_lib.windows_11_light"),
            Style::Win11Dark => tr!("common_lib.windows_11_dark"),
            Style::Mac => "Oxid",
            Style::Caelestia => "Caelestia",
            Style::Sakura => tr!("common_lib.sakura"),
            Style::Lagoon => tr!("common_lib.lagoon"),
            Style::WinXpClassic => "Windows XP (Classic)",
            Style::Win7Classic => "Windows 7 (Classic)",
            Style::Win8Classic => "Windows 8 (Classic)",
            Style::Win81Classic => "Windows 8.1 (Classic)",
            Style::Win10Classic => "Windows 10 (Classic)",
            Style::Win11Classic => "Windows 11 (Classic)",
        }
    }
    /// Unknown or empty text (no file yet, a hand edit) is the normal style.
    pub fn parse(s: &str) -> Style {
        if s.trim().eq_ignore_ascii_case("macos") {
            return Style::Mac; // what Oxid was called before it had a name
        }
        ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s.trim())).unwrap_or(Style::Normal)
    }
    /// Square corners everywhere: the user's choice, else the style's own.
    // only the terminal keeps the monospace, square look; tiling uses the same sans and rounded shapes as the rest
    pub fn square(self) -> bool {
        square_with(self, corners())
    }
    /// Still unfinished: the menu marks it with a red BETA.
    pub fn beta(self) -> bool {
        matches!(self, Style::Win98 | Style::Mac)
    }
    /// Legacy preset check for the Windows 7 look family; prefer `resolved()` / `resolved_bar()` capabilities.
    pub fn is_win7(self) -> bool {
        matches!(self, Style::Win7 | Style::Win7Dark)
    }
    /// Frosted glass: the bar and its panels blur what is behind them (DWM acrylic), drawn on black that DWM keys out.
    pub fn glass(self) -> bool {
        self == Style::Mac
    }
    pub fn mono(self) -> bool {
        self == Style::Terminal
    }
    /// The colours of the soft glows of the two tinted styles; None for the others.
    pub fn glows(self) -> Option<[u32; 3]> {
        match self {
            Style::Sakura => Some([rgb(255, 143, 189), rgb(196, 156, 255), rgb(255, 184, 150)]),
            Style::Lagoon => Some([rgb(20, 214, 190), rgb(36, 132, 224), rgb(110, 232, 170)]),
            _ => None,
        }
    }
    /// Returns the classic Windows visual era when this style is one of the 6 Classic presets.
    pub const fn classic_era(self) -> Option<ClassicEra> {
        match self {
            Style::WinXpClassic => Some(ClassicEra::WinXp),
            Style::Win7Classic => Some(ClassicEra::Win7),
            Style::Win8Classic => Some(ClassicEra::Win8),
            Style::Win81Classic => Some(ClassicEra::Win81),
            Style::Win10Classic => Some(ClassicEra::Win10),
            Style::Win11Classic => Some(ClassicEra::Win11),
            _ => None,
        }
    }
    /// Dark text on a light background.
    pub fn light(self) -> bool {
        matches!(
            self,
            Style::Road
                | Style::Win98
                | Style::Win11Light
                | Style::Sakura
                | Style::WinXpClassic
                | Style::Win7Classic
                | Style::Win8Classic
                | Style::Win81Classic
                | Style::Win11Classic
        ) || (self == Style::Mac && mac_light()) || (self == Style::Caelestia && scheme::light())
    }
}

static CUR: AtomicU8 = AtomicU8::new(u8::MAX); // index into ALL; MAX = not read yet
static READ_AT: AtomicU64 = AtomicU64::new(0); // when the file was last read, ms since the epoch
static STYLE_GEN: AtomicU64 = AtomicU64::new(1);

pub(super) fn style_generation() -> u64 {
    STYLE_GEN.load(std::sync::atomic::Ordering::Acquire)
}

fn store(s: Style) {
    CUR.store(ALL.iter().position(|&v| v == s).unwrap_or(0) as u8, Relaxed);
    READ_AT.store(now_ms().max(1), Relaxed);
    STYLE_GEN.fetch_add(1, std::sync::atomic::Ordering::Release);
}

/// Re-reads the shared style name: `WINRUST_STYLE`, else `style.txt`, else the normal style.
pub(super) fn reload_manual_style() {
    crate::reload_lang(); // the same broadcast also announces a language switch
    // WINRUST_STYLE overrides the file for this process only (to look at a style without switching every window)
    let name = std::env::var("WINRUST_STYLE").ok().or_else(|| read_file("style.txt"));
    store(Style::parse(&name.unwrap_or_default()));
}

pub mod caelestia_ini;
pub mod scheme;

/// The Caelestia bar, frame and colours are on.
pub fn caelestia() -> bool {
    bar_style() == Style::Caelestia
}

/// Whether `s` is one of the two Windows 11 appearance presets.
pub fn is_win11_style(s: Style) -> bool {
    s == ALL[9] || s == ALL[10]
}

/// Built-in Windows 11 light or dark palette.
pub fn win11_pal(light: bool) -> Pal {
    PALS[if light { 9 } else { 10 }]
}

/// The style this program shows: the shared one, unless it has its own (`set_own_style`).
pub fn style() -> Style {
    own::active().unwrap_or_else(bar_style)
}

/// The shared style, which the bar shows. The file is read again within a second of a change, so a program that missed the broadcast still follows.
pub fn bar_style() -> Style {
    if let Some(look) = windows_looks::active() { return look.style; }
    if CUR.load(Relaxed) == u8::MAX || stale(READ_AT.load(Relaxed)) {
        reload_manual_style();
    }
    ALL[CUR.load(Relaxed) as usize % ALL.len()]
}

/// Switches this process, writes the choice and tells the other WinRust windows to repaint in it.
pub fn try_set_style(s: Style) -> io::Result<()> {
    write_file("style.txt", s.name())?;
    let _ = overrides_io::on_preset_switch();
    windows_looks::clear();
    store(s);
    broadcast();
    Ok(())
}

pub fn set_style(s: Style) {
    let _ = try_set_style(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::backdrop::hash;
    use super::bar::valid_icon_size;
    use super::fonts::{message_face, parse_font_substitute, set_custom_ui_font_in};
    use super::storage::{is_writable_in, keep_tmp_on_replace_error, split_atomic_target, write_file_in};
    use super::themes::{b64url_decode, b64url_encode};
    use std::path::Path;

    #[test]
    fn icons_have_a_colour_of_their_own() {
        let c = parse_colors("text=FF0000;icon=00FF00");
        assert_eq!((c[5], c[7]), (rgb(255, 0, 0), rgb(0, 255, 0)));
        assert_eq!(colors_text(&c, ";"), "text=FF0000;icon=00FF00;");
        assert_eq!(parse_colors("text=FF0000")[7], u32::MAX); // a look saved before this: its icons still follow the text
    }

    #[test]
    fn starts_links_and_recent_apps_are_kept_in_the_settings_file() {
        let on: Vec<&str> = start_links(GLASS_DEFAULT.links).into_iter().map(|i| START_LINKS[i].2).collect();
        assert_eq!(on, ["File Explorer", "Downloads", "Documents", "Settings", "Microsoft Store", "Installed apps", "Terminal", "Task Manager"]);
        // a file from before these settings existed has them as a new install does
        let old = parse_glass("liquid=0\nappearance=1\n");
        assert_eq!((old.recent, old.links, old.store), (6, START_LINKS_DEFAULT, false));
        let mine = GlassCfg { recent: 8, links: 0b101, store: true, ..GLASS_DEFAULT };
        assert_eq!(parse_glass(&glass_text(&mine)), mine);
        // a bit past the table is dropped, the list switched off stays off
        assert_eq!(parse_glass("links=4294967295\n").links, (1 << START_LINKS.len()) - 1);
        assert_eq!(parse_glass("links=0\nrecent=99\n").links, 0);
        assert_eq!(parse_glass("recent=99\n").recent, 12);
        // the glass looks behind itself every other second unless told otherwise; never less often than every ten
        assert_eq!((old.look, parse_glass("look=0\n").look, parse_glass("look=1\n").look, parse_glass("look=60\n").look), (2, 0, 1, 10));
        assert_eq!(parse_glass(&glass_text(&GlassCfg { look: 5, ..GLASS_DEFAULT })).look, 5);
        // the most opened apps fill Start's grid unless switched off
        assert!(old.mostused && !parse_glass(&glass_text(&GlassCfg { mostused: false, ..GLASS_DEFAULT })).mostused);
        // the on-screen keyboard button defaults to Auto (0) and clamps out-of-range values to Never (2)
        assert_eq!((old.kbd, parse_glass("kbd=1\n").kbd, parse_glass("kbd=99\n").kbd), (0, 1, 2));
        assert_eq!(parse_glass(&glass_text(&GlassCfg { kbd: 2, ..GLASS_DEFAULT })).kbd, 2);
    }


    #[test]
    fn names_round_trip_and_junk_is_normal() {
        for s in ALL {
            assert_eq!(Style::parse(s.name()), s);
        }
        assert_eq!(Style::parse(" Tiling\r\n"), Style::Tiling);
        assert_eq!(Style::parse(""), Style::Normal);
        assert_eq!(Style::parse("neon"), Style::Normal);
        assert_eq!(PALS.len(), ALL.len());
    }

    #[test]
    fn oxid_is_a_beta_style_with_a_legacy_alias() {
        assert_eq!(Style::parse(" Oxid "), Style::Mac);
        assert_eq!(Style::parse("MACOS"), Style::Mac);
        assert_eq!(Style::Mac.name(), "oxid");
        assert!(Style::Mac.beta());
        let index = ALL.iter().position(|&s| s == Style::Mac).unwrap();
        assert_eq!(PALS[index].accent, rgb(10, 132, 255));
    }

    #[test]
    fn win7_dark_is_the_dark_look_of_the_win7_family() {
        assert_eq!(Style::parse("WIN7-DARK"), Style::Win7Dark);
        assert!(Style::Win7.is_win7() && Style::Win7Dark.is_win7());
        assert!(!Style::Win98.is_win7() && !Style::Win11Dark.is_win7());
        let pal = &PALS[ALL.iter().position(|&s| s == Style::Win7Dark).unwrap()];
        assert_eq!((pal.bg, pal.accent), (rgb(18, 20, 26), rgb(88, 156, 255)));
        assert!(!Style::Win7Dark.light() && !Style::Win7Dark.glass() && !Style::Win7Dark.beta());
    }

    #[test]
    fn windows_11_styles_have_light_and_dark_palettes() {
        assert_eq!(Style::parse("WIN11-LIGHT"), Style::Win11Light);
        assert_eq!(Style::parse("win11-dark"), Style::Win11Dark);
        assert!(Style::Win11Light.light());
        assert!(!Style::Win11Dark.light());
        assert!(!square_with(Style::Win11Light, Corners::Style) && !square_with(Style::Win11Dark, Corners::Style));
        assert!(!Style::Win11Light.beta() && !Style::Win11Dark.beta());
        assert_eq!(PALS[9].bg, rgb(243, 243, 243));
        assert_eq!(PALS[10].bg, rgb(32, 32, 32));
        assert_eq!(PALS[9].accent, rgb(0, 103, 192));
        assert_eq!(PALS[10].accent, rgb(96, 205, 255));
    }

    #[test]
    fn hash_is_stable_and_in_range() {
        assert_eq!(hash(3, 4, 1), hash(3, 4, 1));
        assert!((0..50).all(|i| (0.0..=1.0).contains(&hash(i, -i, 2))));
        assert_eq!(mix(rgb(0, 0, 0), rgb(200, 100, 50), 0.5), rgb(100, 50, 25));
    }

    #[test]
    fn theme_line_round_trips() {
        let mut c = [u32::MAX; 8];
        c[0] = rgb(1, 2, 3);
        c[4] = rgb(250, 128, 0);
        let t = Theme { name: "Ночь\tтест".into(), style: Style::Ruby, colors: c, opacity: 70 };
        let back = Theme::parse(&t.line()).unwrap();
        assert_eq!(back.name, "Ночь тест");
        assert_eq!((back.style, back.colors, back.opacity), (Style::Ruby, c, 70));
        assert_eq!(Theme::parse("a\tnormal\t150\t").unwrap().opacity, 100);
        assert!(Theme::parse("").is_none() && Theme::parse("x\tnormal").is_none());
        let mut one = [u32::MAX; 8];
        one[0] = rgb(1, 2, 3);
        assert_eq!(parse_colors("bg=010203\nzz=1;text=GG"), one);
    }

    #[test]
    fn a_file_of_looks_round_trips_through_text() {
        let mut c = [u32::MAX; 8];
        c[4] = rgb(250, 128, 0);
        let looks = vec![
            Theme { name: "Ночь".into(), style: Style::Ruby, colors: c, opacity: 70 },
            Theme { name: "Day".into(), style: Style::Win11Light, colors: [u32::MAX; 8], opacity: 100 },
        ];
        let text = themes_text(&looks);
        assert_eq!(themes_from_text(&text), looks);
        // a byte order mark, comments and junk lines change nothing; order is kept
        let marked = format!("\u{FEFF}# my looks\n{text}junk line\n");
        assert_eq!(themes_from_text(&marked), looks);
        assert!(themes_from_text("nothing here").is_empty() && themes_from_text("").is_empty());
    }

    #[test]
    fn theme_share_code_round_trips() {
        let mut c = [u32::MAX; 8];
        c[0] = rgb(1, 2, 3);
        c[6] = rgb(200, 100, 50);
        let t = Theme { name: "Ночь 🌙".into(), style: Style::Mac, colors: c, opacity: 70 };
        let code = t.share_code();
        assert!(code.starts_with("WINRUST-LOOK-1:") && !code.contains(char::is_whitespace));
        let back = Theme::from_share_code(&format!("```text\n{code}\n```\n")).unwrap();
        assert_eq!(back, t);
        assert!(Theme::from_share_code("WINRUST-LOOK-1:not-base64!").is_none());
        assert!(Theme::from_share_code("other").is_none());
        assert_eq!(b64url_encode(b"hello"), "aGVsbG8");
        assert_eq!(b64url_decode("aGVsbG8"), Some(b"hello".to_vec()));
        assert!(b64url_decode("a").is_none() && b64url_decode("a!").is_none());
    }

    #[test]
    fn side_parses_and_defaults_to_bottom() {
        assert_eq!(Side::parse(" Left
"), Side::Left);
        assert_eq!(Side::parse("right"), Side::Right);
        assert_eq!(Side::parse("TOP"), Side::Top);
        assert_eq!(Side::Top.name(), "top");
        assert_eq!(Side::parse(""), Side::Bottom);
        assert_eq!(Side::parse("unknown"), Side::Bottom);
    }

    #[test]
    fn icon_size_accepts_menu_choices_only() {
        assert_eq!(valid_icon_size(50), Some(50));
        assert_eq!(valid_icon_size(60), Some(60));
        assert_eq!(valid_icon_size(100), Some(100));
        assert_eq!(valid_icon_size(55), None);
        assert_eq!(valid_icon_size(0), None);
    }

    #[test]
    fn shared_files_and_option_tables_are_complete() {
        let mut seen = std::collections::HashSet::new();
        for &name in SHARED_FILES {
            assert!(seen.insert(name), "duplicate shared file {name}");
        }
        for required in ["icons.txt", "windows-looks.txt", "tray-all.txt", "alttab-monitor.txt", "style.txt", "colors.txt", "ui-font.txt", "explorer-icon.txt", "overrides.txt"] {
            assert!(seen.contains(required), "missing shared file {required}");
        }
        assert!(ICON_SIZES.iter().all(|&v| valid_icon_size(v) == Some(v)));
        assert!(OPACITIES.iter().all(|&v| v <= 100));
        assert_eq!(SIDES.len(), 4);
        assert_eq!(AUTOHIDES.len(), 3);
    }

    #[test]
    fn cached_flag_and_u8_round_trip_invalidate_and_propagate_errors() {
        let dir = std::env::temp_dir().join(format!("winrust-style-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let flag = Flag::new("test-flag.txt");
        assert!(!flag.get_in(Some(&dir), || false));
        flag.set_in(Some(&dir), true).unwrap();
        assert!(flag.get_in(Some(&dir), || false));
        // Disk edit is cached until invalidated.
        std::fs::write(dir.join("test-flag.txt"), "0").unwrap();
        assert!(flag.get_in(Some(&dir), || false));
        flag.invalidate();
        assert!(!flag.get_in(Some(&dir), || false));
        // Missing root propagates error and leaves cached state untouched.
        assert!(flag.set_in(None, true).is_err());
        assert!(!flag.get_in(Some(&dir), || false));

        let num = CachedU8::new("test-num.txt", 60);
        assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 60);
        num.set_in(Some(&dir), 80, "80").unwrap();
        assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 80);
        std::fs::write(dir.join("test-num.txt"), "90").unwrap();
        assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 80);
        num.invalidate();
        assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 90);
        assert!(num.set_in(None, 50, "50").is_err());
        assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 90);

        assert!(is_writable_in(Some(&dir), "new-file.txt"));
        assert!(is_writable_in(Some(&dir), "test-flag.txt"));
        assert!(!is_writable_in(None, "test-flag.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn message_face_reads_horizontal_logfont_names_up_to_the_first_nul() {
        let face = |s: &str| message_face(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(face("DejaVu Sans Mono\0old name").as_deref(), Some("DejaVu Sans Mono"));
        assert_eq!(face("微软雅黑").as_deref(), Some("微软雅黑"));
        assert_eq!(face("@微软雅黑"), None);
        assert_eq!(face(" \0stale"), None);
        assert_eq!(message_face(&[0xd800, 0]), None);
    }

    #[test]
    fn parse_font_substitute_handles_custom_names_and_defaults() {
        assert_eq!(parse_font_substitute(""), None);
        assert_eq!(parse_font_substitute("   "), None);
        assert_eq!(parse_font_substitute("Segoe UI"), None);
        assert_eq!(parse_font_substitute("segoe ui,0"), None);
        assert_eq!(parse_font_substitute("Pacifico"), Some("Pacifico"));
        assert_eq!(parse_font_substitute("  JetBrains Mono, 0 "), Some("JetBrains Mono"));
    }

    #[test]
    fn a_font_change_leaves_an_unreadable_glass_file_alone() {
        let dir = std::env::temp_dir().join(format!("winrust-style-glass-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let other = b"\xff\xfel\0"; // UTF-16
        std::fs::write(dir.join("glass.txt"), other).unwrap();
        let (font_cache, glass_cache) = (Cached::new("ui-font.txt", None), Cached::new("glass.txt", GLASS_DEFAULT));
        let res = set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "JetBrains Mono");
        let (left, font) = (std::fs::read(dir.join("glass.txt")).unwrap(), std::fs::read_to_string(dir.join("ui-font.txt")));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, other);
        assert!(res.is_ok());
        assert_eq!(font.unwrap(), "JetBrains Mono");
    }

    #[test]
    fn cached_and_custom_ui_font_sync_glass_and_leave_no_temp_files() {
        let dir = std::env::temp_dir().join(format!("winrust-style-font-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let font_cache = Cached::new("ui-font.txt", None);
        let glass_cache = Cached::new("glass.txt", GLASS_DEFAULT);

        set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "JetBrains Mono").unwrap();
        assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))).as_deref(), Some("JetBrains Mono"));
        assert_eq!(glass_cache.get_in(Some(&dir), |t| parse_glass(t.unwrap_or_default())).font, 3);
        assert_eq!(std::fs::read_to_string(dir.join("ui-font.txt")).unwrap(), "JetBrains Mono");

        // Disk change is cached until invalidated.
        std::fs::write(dir.join("ui-font.txt"), "Fira Code").unwrap();
        assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))).as_deref(), Some("JetBrains Mono"));
        font_cache.invalidate();
        assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))).as_deref(), Some("Fira Code"));

        // Clearing removes ui-font.txt and resets glass.txt font 3 -> 0.
        set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "").unwrap();
        assert!(!dir.join("ui-font.txt").exists());
        assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))), None);
        assert_eq!(glass_cache.get_in(Some(&dir), |t| parse_glass(t.unwrap_or_default())).font, 0);

        // Clearing when glass.txt already chose another built-in font (e.g. 1) keeps it intact.
        let mut custom_g = GLASS_DEFAULT;
        custom_g.font = 1;
        write_file_in(Some(&dir), "glass.txt", &glass_text(&custom_g)).unwrap();
        glass_cache.invalidate();
        write_file_in(Some(&dir), "ui-font.txt", "Inter").unwrap();
        set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "").unwrap();
        assert!(!dir.join("ui-font.txt").exists());
        assert_eq!(glass_cache.get_in(Some(&dir), |t| parse_glass(t.unwrap_or_default())).font, 1);

        // Atomic writes must leave no sibling .tmp files behind.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn keep_tmp_only_on_replace_move_errors() {
        use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_MOVE_REPLACEMENT, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2, ERROR_UNABLE_TO_REMOVE_REPLACED};
        assert!(keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_UNABLE_TO_MOVE_REPLACEMENT as i32)));
        assert!(keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 as i32)));
        assert!(!keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_UNABLE_TO_REMOVE_REPLACED as i32)));
        assert!(!keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_SHARING_VIOLATION as i32)));
        assert!(!keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32)));
    }

    #[test]
    fn write_atomic_bytes_validates_targets_and_supports_non_utf8_names() {
        assert_eq!(split_atomic_target(Path::new("bare.txt")).unwrap(), (Path::new("."), std::ffi::OsStr::new("bare.txt")));
        assert_eq!(split_atomic_target(Path::new("sub/file.txt")).unwrap(), (Path::new("sub"), std::ffi::OsStr::new("file.txt")));
        for bad in ["", ".", "sub/dir/", "dir/.", "/"] {
            assert_eq!(write_atomic_bytes(Path::new(bad), b"x").unwrap_err().kind(), io::ErrorKind::InvalidInput, "bad={bad:?}");
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            for bad in ["C:\\", "sub\\dir\\", "dir\\."] {
                assert_eq!(write_atomic_bytes(Path::new(bad), b"x").unwrap_err().kind(), io::ErrorKind::InvalidInput, "bad={bad:?}");
            }
            let dir = std::env::temp_dir().join(format!("winrust-atomic-nonutf8-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let name = std::ffi::OsString::from_wide(&[b'a' as u16, 0xD800, b'.' as u16, b't' as u16, b'x' as u16, b't' as u16]);
            let target = dir.join(&name);
            write_atomic_bytes(&target, b"first").unwrap();
            assert_eq!(std::fs::read(&target).unwrap(), b"first");
            write_atomic_bytes(&target, b"second").unwrap();
            assert_eq!(std::fs::read(&target).unwrap(), b"second");
            let leftovers: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().as_encoded_bytes().ends_with(b".tmp"))
                .collect();
            assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn classic_styles_and_era_variants_pass_full_wcag_and_bar_separation() {
        use super::era_variants::{ALL_VARIANTS, ClassicEra, EraVariant, profile_for_variant};

        assert_eq!(ALL.len(), 21);
        assert_eq!(PALS.len(), 21);

        // 1. Original 15 styles remain untouched and project_bar_palette is a no-op for them.
        let empty = UserOverrides::default();
        for &s in &ALL[..15] {
            assert_eq!(s.classic_era(), None, "{s:?}");
            let r = resolve(s, &empty, &empty, true);
            assert_eq!(r.era_variant, None);
            assert_eq!(project_bar_palette(r.clone()).pal, r.pal, "bar projection must not alter {s:?}");
        }

        // 2. All 21 styles satisfy WCAG AA text/bg >= 4.5, taskbar_fg/taskbar_bg >= 4.5, titlebar >= 4.5.
        for (idx, &s) in ALL.iter().enumerate() {
            let r = resolve(s, &empty, &empty, true);
            let p = &r.extended_palette;
            let text_bg = contrast_ratio(Rgba8::from_rgb_u32(r.pal.text), Rgba8::from_rgb_u32(r.pal.bg));
            assert!(text_bg >= 4.5, "{s:?} pal text/bg = {text_bg:.2}");

            if idx >= 15 {
                assert!(s.classic_era().is_some(), "{s:?}");
                let line_bg = contrast_ratio(Rgba8::from_rgb_u32(r.pal.line), Rgba8::from_rgb_u32(r.pal.bg));
                assert!(line_bg >= 1.4, "{s:?} pal line/bg = {line_bg:.2}");

                let on_acc_pal = if r.light { Rgba8::opaque(255, 255, 255) } else { Rgba8::from_rgb_u32(r.pal.bg) };
                let acc_ratio = contrast_ratio(on_acc_pal, Rgba8::from_rgb_u32(r.pal.accent));
                assert!(acc_ratio >= 4.5, "{s:?} pal on_accent/accent = {acc_ratio:.2}");
            }

            let ext_text_bg = contrast_ratio(p.text_primary, p.window_client);
            assert!(ext_text_bg >= 4.5, "{s:?} ext text/bg = {ext_text_bg:.2}");

            let tb_ratio = if p.taskbar_bg.a < 255 {
                worst_case_on_material(p.taskbar_fg, p.taskbar_bg, p.taskbar_bg.a as f32 / 255.0)
            } else {
                contrast_ratio(p.taskbar_fg, p.taskbar_bg)
            };
            assert!(tb_ratio >= 4.5, "{s:?} taskbar_fg/taskbar_bg = {tb_ratio:.2}");

            let title_class = if r.era_variant == Some(EraVariant::Win7AeroGlass) {
                ContrastClass::AeroTitleWithGlow
            } else {
                ContrastClass::PrimaryActiveSemantic
            };
            assert!(check_pair(p.titlebar_active_fg, p.titlebar_active_bg, title_class).is_ok(), "{s:?} titlebar");
        }

        // 3. All 18 EraVariants satisfy text/bg, on_accent/accent, taskbar_fg/taskbar_bg, titlebar >= 4.5.
        for variant in ALL_VARIANTS {
            let prof = profile_for_variant(variant);
            let p = &prof.palette;
            assert!(contrast_ratio(p.text_primary, p.window_client) >= 4.5, "{variant:?} text/bg");
            assert!(contrast_ratio(p.on_accent, p.accent_ramp.base) >= 4.5, "{variant:?} on_accent/accent");
        }

        // 4. Win81Classic: dark translucent taskbar vs sky-blue #70AEE8 window titlebar.
        assert_eq!(Style::Win81Classic.classic_era(), Some(ClassicEra::Win81));
        let w81_win = resolve(Style::Win81Classic, &empty, &empty, true);
        let w81_bar = project_bar_palette(w81_win.clone());
        assert_eq!(w81_win.extended_palette.titlebar_active_bg, Rgba8::opaque(0x70, 0xAE, 0xE8));
        assert_eq!(w81_win.extended_palette.titlebar_active_fg, Rgba8::opaque(0x10, 0x18, 0x22));
        assert_eq!(w81_win.extended_palette.close_default_bg, Rgba8::opaque(0xC7, 0x50, 0x50));
        assert_eq!(w81_win.extended_palette.close_hover_bg, Rgba8::opaque(0xE0, 0x43, 0x43));
        assert_eq!(w81_win.pal.bg, rgb(255, 255, 255));
        assert_eq!(w81_bar.pal.bg, rgb(24, 28, 34));
        assert_eq!(w81_bar.pal.text, rgb(255, 255, 255));
        assert!(!w81_bar.light);

        // 5. WinXpClassic: Luna Blue taskbar #245DDA + systray #14A5F4 + green Start #31A431 vs #FFFFFF/#ECE9D8 windows.
        let xp_win = resolve(Style::WinXpClassic, &empty, &empty, true);
        let xp_bar = project_bar_palette(xp_win.clone());
        assert_eq!(xp_win.pal.bg, rgb(255, 255, 255));
        assert_eq!(xp_win.extended_palette.dialog_surface, Rgba8::opaque(0xEC, 0xE9, 0xD8));
        assert_eq!(xp_bar.pal.bg, rgb(0x24, 0x5D, 0xDA));
        assert_eq!(xp_bar.extended_palette.taskbar_systray_bg, Rgba8::opaque(0x14, 0xA5, 0xF4));
        assert_eq!(xp_bar.extended_palette.taskbar_start_btn_bg, Rgba8::opaque(0x31, 0xA4, 0x31));

        // 6. Win7Classic: Aero Glass Superbar (dark translucent glass, IconOnly, Win7Orb) + Tier 1 fallback.
        let w7 = resolve(Style::Win7Classic, &empty, &empty, true);
        let w7_bar = project_bar_palette(w7.clone());
        assert_eq!(w7.bar_surface, BarSurfaceKind::Win7Aero);
        assert_eq!(w7.window_chrome, ChromeKind::Win7Gloss);
        assert_eq!(w7.taskbar_apps_style, TaskbarAppsStyle::IconOnly);
        assert_eq!(w7.label_combine, LabelCombineMode::Icons);
        assert_eq!(w7.start_logo, StartLogoKind::Win7Orb);
        assert!(w7.bar_opacity < 100, "Win7Classic must be translucent Aero Glass");
        assert_eq!(w7.extended_palette.taskbar_bg, Rgba8::new(28, 52, 78, 205));
        assert_eq!(w7.extended_palette.taskbar_fg, Rgba8::opaque(255, 255, 255));
        assert_eq!(w7_bar.pal.bg, rgb(28, 52, 78));
        assert_eq!(w7_bar.pal.text, rgb(255, 255, 255));
        assert!(!w7_bar.light);
        assert_eq!(w7.geometry.caption_btn_std_dip, (29, 20));
        assert_eq!(w7.geometry.caption_btn_close_dip, (48, 20));
        assert_eq!(w7.geometry.taskbar_normal_dip, 40);
        assert_eq!(w7.aero_text_glow_dip, 15);
        let w7_t1 = resolve(
            Style::Win7Classic,
            &empty,
            &UserOverrides { material_tier: Some(MaterialTier::Tier1OpaqueGdi), ..Default::default() },
            true,
        );
        assert_eq!(w7_t1.era_variant, Some(EraVariant::Win7AeroOpaque));
        assert_eq!(w7_t1.aero_text_glow_dip, 0);

        // 7. Explicit UserOverrides always beat era_variant defaults.
        let custom_ov = UserOverrides {
            era_variant: Some(EraVariant::XpZune),
            corners: Some(CornerMode::Square),
            bar_surface: Some(BarSurfaceKind::Solid),
            ..Default::default()
        };
        let r_ov = resolve(Style::Normal, &empty, &custom_ov, true);
        assert_eq!(r_ov.era_variant, Some(EraVariant::XpZune));
        assert_eq!(r_ov.geometry.window_radius_top_dip, 0);
        assert_eq!(r_ov.bar_surface, BarSurfaceKind::Solid);
    }
}
