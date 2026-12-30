//! The UI style shared by the WinRust programs: %ProgramData%\WinRust\style.txt holds its name (the topbar settings window writes it).
//! Programs re-read it within a second of a change and repaint at once on the broadcast `set_style` sends (`msg()`).
use std::{
    io,
    sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed},
};

mod aurora;
mod backdrop;
pub mod atmos;
mod bar;
mod cache;
pub mod caelestia_ini;
pub mod chrome_glyphs;
mod classic;
pub mod color;
mod corners;
mod dwm;
pub mod era_variants;
mod font_probe;
mod fonts;
mod glass;
mod menus;
mod notify;
mod overrides_codec;
mod overrides_io;
mod own;
mod palette;
pub mod presets;
pub mod resolve;
pub mod scheme;
mod screens;
pub mod spec;
mod storage;
pub mod sys_ctx;
mod themes;
pub mod typography;
mod windows_looks;
#[cfg(test)]
mod style_tests;

pub use aurora::{argb, argb_u8, aurora_pixels, colorref_to_rgb};
pub use backdrop::{backdrop, set_blur, set_glass};
pub use bar::{
    AUTOHIDES, AutoHide, BAR_SIZES, ICON_SIZES, OPACITIES, SIDES, Side, align_left,
    alttab_per_monitor, autohide, autohide_mode, bar_opacity, bar_size, floating, icon_size,
    reset_side, set_align_left, set_alttab_per_monitor, set_autohide_mode, set_bar_opacity, set_bar_size,
    set_floating, set_icon_size, set_side, set_start_left, set_tray_all, side, start_left,
    tiling_top, tray_all, try_set_align_left, try_set_autohide_mode, try_set_bar_opacity, try_set_bar_size,
    try_set_icon_size, try_set_side, try_set_start_left,
};
pub use classic::finish;
pub use chrome_glyphs::{ChromeGlyph, GlyphPrimitive, align_stroke_coord, build_chrome_glyph, snap_stroke_px};
pub use color::{
    AccentRamp, AeroBalances, ArgbU32, ColorRef, CompositeAlphaSpace, ContrastClass,
    ExtendedPalette, InterpolationSpace, LeafPaletteOverrides, LinearPremulF32, Rgba8,
    SeedPaletteInput, SrgbPremul8, check_pair, contrast_ratio, linear_to_srgb_u8, mix_rgba,
    premul_channel, relative_luminance, srgb_u8_to_linear, worst_case_on_material,
};
pub use corners::{CORNERS, Corners, corners, try_set_corners};
pub use dwm::{dark_title_bar_attr, set_dark_title_bar};
pub use era_variants::{ClassicEra, ClassicEraProfile, EraVariant, profile_for_variant};
pub use font_probe::icon_face_for;
pub use fonts::{
    custom_ui_font, icon_face, load_private_fonts, mac_face, sans_face,
    set_custom_ui_font, system_font_substitute, ui_face, ui_face_for,
};
pub use glass::{
    DOCK_HEIGHTS, DOCK_ICONS, GLASS_DEFAULT, GlassCfg, START_LINKS, START_LINKS_DEFAULT,
    dock_apps, dock_seen, dock_side, dock_sizes, glass_cfg, glass_file, glass_text, mac_light,
    nearest_size, parse_glass, save_glass, set_dock_apps, set_dock_seen, start_links, welcome_due,
    welcome_due_of, welcome_file, welcome_seen, windows_apps_light,
};
pub use menus::{
    MENU_CORNER_D, MENU_GLYPH_PX, MENU_HOVER_R, MENU_ICON_PX, MENU_ICON_SLOT, MENU_INNER_PAD,
    MENU_OUTER_MARGIN, MENU_RIGHT_SLOT, MENU_ROW_H, MENU_SEP_H, MENU_SEP_INSET, MenuMetrics,
    high_contrast, menu_metrics, menu_metrics_for, menus, set_menu_theme, uxtheme_mode,
};
pub use notify::{bar_settings_msg, broadcast, msg, reload};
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
pub use screens::{Parts, ScreenDock, bar_screens, lend, save_screen_dock, screen_dock, screen_docks, shared_cfg, shared_parts};
pub use spec::{
    BackdropKind, BarLayoutMode, BarLayoutSpec, BarSurfaceKind, CardAnchor, ChromeKind, ChromeSpec,
    CornerMode, FontSpec, IconLook, LabelCombineMode, OnAccentMode, PaletteSource, PaletteSpec,
    ResolvedTheme, SearchMode, ShellExtras, StartLogoKind, StartMenuKind, StartMenuSpec,
    SurfaceSpec, TaskbarAppsStyle, ThemePreset, ToolsPlacement, UserOverrides,
};
pub use storage::{SHARED_FILES, data_dir, data_file, is_writable, read_or_missing, write_atomic_bytes};
pub use sys_ctx::{
    MaterialTier, SystemHighContrastPalette, SystemThemeContext, effective_tier,
    ensure_system_theme_listener, refresh_system_theme_context, system_theme_context,
    system_theme_generation,
};
pub use themes::{Theme, reset_all, save_themes, themes, themes_from_text, themes_text};
pub use typography::{TextRenderPolicy, TypeScale, TypeStyle, TypographyRole, pick_installed_family};
pub use windows_looks::{
    WindowsLooks, following_windows, refresh_windows_look, set_windows_looks, windows_looks,
};

use bar::{clear_tray_all, invalidate_all as invalidate_bar, invalidate_opacity};
use cache::{Cached, CachedU8, Flag, now_ms, stale};
use corners::{invalidate_corners, square_with};
use fonts::invalidate_fonts;
use glass::invalidate_glass;
use palette::{colors_text, invalidate_colors, parse_colors, read_colors, save_colors};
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
    Sakura,   // blush pink, light, with soft glows
    Lagoon,   // deep turquoise, dark, with soft glows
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
            Style::Normal => crate::t!("Обычный", "Normal", ar: "عادي", ja: "通常", pt: "Normal", zh: "正常", es: "Normal", tw: "標準", ko: "기본", uk: "Звичайний", de: "Normal", pl: "Zwykły"),
            Style::Terminal => crate::t!("Терминал", "Terminal", ar: "الوحدة الطرفية", ja: "ターミナル", pt: "Terminal", zh: "终端", es: "Terminal", tw: "終端機", ko: "터미널", uk: "Термінал", de: "Terminal", pl: "Terminal"),
            Style::Dock => crate::t!("Плавающий док", "Floating dock", ar: "رصيف عائم", ja: "フローティング ドック", pt: "Dock flutuante", zh: "悬浮停靠", es: "Dock flotante", de: "Schwebendes Dock", fr: "Dock flottant", tr: "Yüzen dock", tw: "浮動 Dock", ko: "플로팅 도크", uk: "Плавучий док", pl: "Pływający dok"),
            Style::Tiling => crate::t!("Тайлинг", "Tiling", ar: "التجانب", ja: "タイル表示", pt: "Lado a lado", zh: "平铺", es: "Mosaico", de: "Kacheln", fr: "Mosaïque", tr: "Döşeme", tw: "並排", ko: "창 타일링", uk: "Тайлінг", pl: "Kafelkowy"),
            Style::Road => crate::t!("Белая дорога", "White road", ar: "الطريق الأبيض", ja: "白い道", pt: "Estrada branca", zh: "白色道路", es: "Camino blanco", de: "Weiße Straße", fr: "Route blanche", tr: "Beyaz yol", tw: "白色道路", ko: "화이트 로드", uk: "Біла дорога", pl: "Biała droga"),
            Style::Ruby => crate::t!("Рубин", "Ruby", ar: "ياقوتي", ja: "ルビー", pt: "Rubi", zh: "红宝石", es: "Rubí", de: "Rubin", fr: "Rubis", tr: "Yakut", tw: "紅寶石", ko: "루비", uk: "Рубін", pl: "Rubin"),
            Style::Win98 => "Windows 98",
            Style::Win7 => "Windows 7",
            Style::Win7Dark => crate::t!("Windows 7 (тёмная)", "Windows 7 Dark", ar: "Windows 7 داكن", ja: "Windows 7 ダーク", pt: "Windows 7 escuro", zh: "Windows 7 深色", es: "Windows 7 oscuro", tw: "Windows 7 深色", uk: "Windows 7 (темна)", de: "Windows 7 (dunkel)", pl: "Windows 7 (ciemny)"),
            Style::Win11Light => crate::t!("Windows 11 (светлая)", "Windows 11 Light", ar: "Windows 11 فاتح", ja: "Windows 11 ライト", pt: "Windows 11 claro", zh: "Windows 11 浅色", es: "Windows 11 claro", tw: "Windows 11 淺色", uk: "Windows 11 (світла)", de: "Windows 11 (hell)", pl: "Windows 11 (jasny)"),
            Style::Win11Dark => crate::t!("Windows 11 (тёмная)", "Windows 11 Dark", ar: "Windows 11 داكن", ja: "Windows 11 ダーク", pt: "Windows 11 escuro", zh: "Windows 11 深色", es: "Windows 11 oscuro", tw: "Windows 11 深色", uk: "Windows 11 (темна)", de: "Windows 11 (dunkel)", pl: "Windows 11 (ciemny)"),
            Style::Mac => "Oxid",
            Style::Caelestia => "Caelestia",
            Style::Sakura => crate::t!("Сакура", "Sakura", ar: "ساكورا", ja: "さくら", pt: "Sakura", zh: "樱花", es: "Sakura", tw: "櫻花", uk: "Сакура", fr: "Sakura", de: "Sakura", tr: "Sakura", ko: "벚꽃", pl: "Sakura"),
            Style::Lagoon => crate::t!("Лагуна", "Lagoon", ar: "لاغون", ja: "ラグーン", pt: "Lagoa", zh: "泻湖", es: "Laguna", tw: "潟湖", uk: "Лагуна", fr: "Lagon", de: "Lagune", tr: "Lagün", ko: "라군", pl: "Laguna"),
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

fn reload_manual_style() {
    crate::reload_lang(); // the same broadcast also announces a language switch
    // WINRUST_STYLE overrides the file for this process only (to look at a style without switching every window)
    let name = std::env::var("WINRUST_STYLE").ok().or_else(|| read_file("style.txt"));
    store(Style::parse(&name.unwrap_or_default()));
}

/// The Caelestia bar, frame and colours are on.
pub fn caelestia() -> bool {
    bar_style() == Style::Caelestia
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
