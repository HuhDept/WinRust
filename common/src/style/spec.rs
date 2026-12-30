//! Declarative theme preset schema, user override bag, and fully resolved theme representation.
//!
//! Every built-in `Style` is described as a pure `ThemePreset` over one shared set of properties.
//! `UserOverrides` lets the user override any property on any preset: no preset may veto `Some(v)`.
//!
//! Precedence at resolution: `windows_looks` (Follow Windows) > `overrides.custom_colors` > `colors.txt` >
//! the preset or era default. The legacy `.txt` mirrors (corners, side, align-left, start-left, floating,
//! bar-opacity, ui-font) are folded into the first `overrides.txt` write; once that file exists they are
//! ignored.

use super::{
    Pal, Side, Style,
    color::{AeroBalances, ExtendedPalette},
    era_variants::EraVariant,
    overrides::{A11yMediaOverrides, ExplorerOverrides, MaterialsOverrides, ShellOverrides},
    sys_ctx::MaterialTier,
    typography::TypeScale,
};
use crate::{motion::MotionPolicy, ui_metrics::GeometrySpec};

/// How a preset sources its base colours before user custom-colour overrides are applied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteSource { Static, Adaptive, WallpaperDynamic }

/// Where the accent colour may come from. `Preset` is the default: the preset's own accent, unless the
/// user painted slot 4 of `custom_colors` (`colors.txt`) — a custom accent always wins.
/// `System` takes the Windows accent (the DWM colourisation) when there is no custom accent.
/// `Custom` means the custom colours are the source; without one the preset's accent stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccentSource { Preset, System, Custom }

/// How foreground text/glyphs drawn over an accent fill are chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnAccentMode { Auto, AlwaysWhite, AlwaysBg }

/// How raised card/tile surfaces are derived from the base palette.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardAnchor { PureWhite, MixBgText }

/// Palette behaviour declared by a preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PaletteSpec {
    pub base: Pal,
    pub light: bool,
    pub source: PaletteSource,
    pub on_accent: OnAccentMode,
    pub card_anchor: CardAnchor,
    pub derive_shades_on_custom: bool,
}

/// Background material of the taskbar / dock surface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarSurfaceKind { Frosted, Solid, Win98Bevel, WinXpLuna, Win7Aero, Win7Dark, LiquidGlass, CaelestiaBar }

/// Window/control chrome finish (`classic::finish` and DWM chrome).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChromeKind { Modern, Win98Bevel, WinXpLuna, Win7Gloss, Glass }

/// Decorative window/panel backdrop drawn behind surfaces (`backdrop.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackdropKind { None, RoadFaceted, RubyGradient, TintedGlows([u32; 3]), LiquidGlass }

/// Surface and material defaults declared by a preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SurfaceSpec {
    pub bar_surface: BarSurfaceKind,
    pub window_chrome: ChromeKind,
    pub backdrop: BackdropKind,
    pub bar_opacity: u8,
    pub opaque_maximized: bool,
    pub flyout_shadow_in_light: bool,
}

/// Resolved corner geometry for windows, cards, and bar buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CornerMode { Round, Square }

/// UI typography preference declared by a preset or chosen by the user.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FontSpec { SystemSans, Monospace, Tahoma, Inter, Custom(String) }

/// Icon visual family used by the bar and shell controls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconLook { Fluent, Terminal, Tiling, Road, Ruby, Classic98, Aero7, Oxid }

impl IconLook {
    /// Resource look index matching `LOOKS` in `scripts/make-icons.mjs`.
    pub const fn to_resource_look(self, light: bool) -> u16 {
        match self {
            Self::Fluent | Self::Oxid => light as u16,
            Self::Terminal => 2,
            Self::Tiling => 3,
            Self::Road => 4,
            Self::Ruby => 5,
            Self::Classic98 => 6,
            Self::Aero7 => 7,
        }
    }
}

/// Chrome, corners, typography, and icon defaults declared by a preset.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChromeSpec {
    pub corners: CornerMode,
    pub font: FontSpec,
    pub icon_look: IconLook,
    pub allow_app_light_dark_toggle: bool,
}

/// Overall geometry mode of the taskbar / dock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarLayoutMode { FullWidth, FloatingDock, MacDock, TopStrip, VerticalRail }

/// Where auxiliary bar tools (settings, quick actions, etc.) are placed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolsPlacement { LeftLead, RightBeforeTray, Win7Dropdown, DockMinimal, CaelestiaVertical }

/// How running application buttons combine icons and titles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LabelCombineMode { Icons, Titles, Combined }

/// How Search is presented on the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchMode { Hidden, Icon, Pill }

/// How running application buttons are rendered on the taskbar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarAppsStyle { IconOnly, WideTextButtons }

/// Taskbar layout defaults declared by a preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BarLayoutSpec {
    pub side: Side,
    pub layout_mode: BarLayoutMode,
    pub tools_placement: ToolsPlacement,
    pub label_combine: LabelCombineMode,
    pub taskbar_apps_style: TaskbarAppsStyle,
    pub search_mode: SearchMode,
    /// `None` defers to the OS default (`!win11_default_center`).
    pub align_left: Option<bool>,
    pub start_left: bool,
    pub floating: bool,
    pub float_over_fullscreen: bool,
    pub dock_reserves_space: bool,
    pub gear_on_bar: bool,
    pub show_desktop_sliver: bool,
}

/// Start menu layout family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartMenuKind { Win11, Win7, WinXpCascade, Mac, Metro, Win10Hybrid }

/// Emblem shown on the Start button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartLogoKind { Win11, Win8Perspective, Win7Orb, WinXpPill, Win98Flag, Mac, Terminal, Minimal }

/// Start menu defaults declared by a preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StartMenuSpec {
    pub mode: StartMenuKind,
    pub logo: StartLogoKind,
    pub start_pill_show_text: bool,
    pub start_orb_protrude: bool,
    /// When `true` (Windows 8 default), the Start button hides at rest and reveals on hot-corner hover.
    pub start_button_hot_corner: bool,
    pub show_favorites: bool,
    pub show_recent: bool,
    pub show_links: bool,
    pub show_vpn_tile: bool,
}

/// Optional shell chrome extras associated with a preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShellExtras {
    pub dock_shelf: bool,
    pub desktop_frame: bool,
    pub island_dashboard: bool,
}

/// Complete declarative definition of a built-in theme preset.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ThemePreset {
    pub style: Style,
    pub palette: PaletteSpec,
    pub surface: SurfaceSpec,
    pub chrome: ChromeSpec,
    pub bar: BarLayoutSpec,
    pub start: StartMenuSpec,
    pub extras: ShellExtras,
}

/// Sparse user overrides layered over any `ThemePreset`.
///
/// `None` inherits from the lower layer; `Some(v)` unconditionally wins.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct UserOverrides {
    /// When `true`, switching presets preserves existing overrides instead of resetting them.
    pub keep_overrides_on_preset_switch: bool,
    pub light: Option<bool>,
    pub palette_source: Option<PaletteSource>,
    pub accent_source: Option<AccentSource>,
    pub custom_colors: Option<[u32; 8]>,
    pub on_accent: Option<OnAccentMode>,
    pub card_anchor: Option<CardAnchor>,
    pub derive_shades_on_custom: Option<bool>,
    pub bar_surface: Option<BarSurfaceKind>,
    pub window_chrome: Option<ChromeKind>,
    pub backdrop: Option<BackdropKind>,
    pub bar_opacity: Option<u8>,
    pub opaque_maximized: Option<bool>,
    pub flyout_shadow_in_light: Option<bool>,
    pub corners: Option<CornerMode>,
    pub font: Option<FontSpec>,
    pub icon_look: Option<IconLook>,
    pub allow_app_light_dark_toggle: Option<bool>,
    pub side: Option<Side>,
    pub layout_mode: Option<BarLayoutMode>,
    pub tools_placement: Option<ToolsPlacement>,
    pub label_combine: Option<LabelCombineMode>,
    pub taskbar_apps_style: Option<TaskbarAppsStyle>,
    pub search_mode: Option<SearchMode>,
    pub align_left: Option<bool>,
    pub start_left: Option<bool>,
    pub floating: Option<bool>,
    pub float_over_fullscreen: Option<bool>,
    pub dock_reserves_space: Option<bool>,
    pub gear_on_bar: Option<bool>,
    pub show_desktop_sliver: Option<bool>,
    pub start_mode: Option<StartMenuKind>,
    pub start_logo: Option<StartLogoKind>,
    pub start_pill_show_text: Option<bool>,
    pub start_orb_protrude: Option<bool>,
    pub start_button_hot_corner: Option<bool>,
    pub show_favorites: Option<bool>,
    pub show_recent: Option<bool>,
    pub show_links: Option<bool>,
    pub show_vpn_tile: Option<bool>,
    pub dock_shelf: Option<bool>,
    pub desktop_frame: Option<bool>,
    pub island_dashboard: Option<bool>,
    /// Forces the OS native window frame instead of Custom Chrome when `Some(true)`.
    pub use_native_window_frame: Option<bool>,
    /// Optional explicit material tier (`None` = automatic from `SystemThemeContext`).
    pub material_tier: Option<MaterialTier>,
    /// Optional historical Windows era sub-variant override.
    pub era_variant: Option<EraVariant>,
    /// Shell-specific overrides (opt-in).
    pub shell: Option<ShellOverrides>,
    /// Materials-specific overrides (opt-in).
    pub materials: Option<MaterialsOverrides>,
    /// Explorer-specific overrides (opt-in).
    pub explorer: Option<ExplorerOverrides>,
    /// A11y/media-specific overrides (opt-in).
    pub a11y_media: Option<A11yMediaOverrides>,
}

impl UserOverrides {
    /// Returns `true` when no theme property override is set (ignoring `keep_overrides_on_preset_switch`).
    pub fn is_empty(&self) -> bool {
        !self.has_property_overrides()
    }

    /// Returns `true` when at least one theme property override is set.
    pub fn has_property_overrides(&self) -> bool {
        let mut normalized = self.clone();
        normalized.keep_overrides_on_preset_switch = false;
        super::overrides::codec::normalize_domains(&mut normalized);
        normalized != Self::default()
    }
}

/// Fully resolved, immutable theme snapshot with no optional effective properties.
#[derive(Clone, PartialEq, Debug)]
pub struct ResolvedTheme {
    pub style: Style,
    pub pal: Pal,
    pub extended_palette: ExtendedPalette,
    pub type_scale: TypeScale,
    pub geometry: GeometrySpec,
    pub motion: MotionPolicy,
    pub light: bool,
    pub palette_source: PaletteSource,
    pub on_accent: OnAccentMode,
    pub card_anchor: CardAnchor,
    pub derive_shades_on_custom: bool,
    pub bar_surface: BarSurfaceKind,
    pub window_chrome: ChromeKind,
    pub backdrop: BackdropKind,
    pub bar_opacity: u8,
    pub opaque_maximized: bool,
    pub flyout_shadow_in_light: bool,
    pub corners: CornerMode,
    pub font: FontSpec,
    pub icon_look: IconLook,
    pub allow_app_light_dark_toggle: bool,
    pub side: Side,
    pub layout_mode: BarLayoutMode,
    pub tools_placement: ToolsPlacement,
    pub label_combine: LabelCombineMode,
    pub taskbar_apps_style: TaskbarAppsStyle,
    pub search_mode: SearchMode,
    pub align_left: bool,
    pub start_left: bool,
    pub floating: bool,
    pub float_over_fullscreen: bool,
    pub dock_reserves_space: bool,
    pub gear_on_bar: bool,
    pub show_desktop_sliver: bool,
    pub start_mode: StartMenuKind,
    pub start_logo: StartLogoKind,
    pub start_pill_show_text: bool,
    pub start_orb_protrude: bool,
    pub start_button_hot_corner: bool,
    pub show_favorites: bool,
    pub show_recent: bool,
    pub show_links: bool,
    pub show_vpn_tile: bool,
    pub dock_shelf: bool,
    pub desktop_frame: bool,
    pub island_dashboard: bool,
    pub use_native_window_frame: bool,
    pub material_tier: Option<MaterialTier>,
    pub era_variant: Option<EraVariant>,
    pub aero_balances: Option<AeroBalances>,
    pub aero_text_glow_dip: u16,
}
