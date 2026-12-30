//! Verified 96 DPI colour palettes for all 18 classic Windows era sub-variants.
//!
//! Taskbar tokens (`taskbar_*`) are set independently from window titlebar tokens (`titlebar_*`)
//! to match historical Windows shells faithfully (e.g. Win8.1 dark taskbar + `#70AEE8` titlebar).

use super::EraVariant;
use crate::style::{
    BarSurfaceKind, CardAnchor, ChromeKind, OnAccentMode, Pal,
    color::{AccentRamp, CompositeAlphaSpace, ExtendedPalette, InterpolationSpace, Rgba8, SrgbPremul8},
};

const WHITE: Rgba8 = Rgba8::opaque(255, 255, 255);
const BLACK: Rgba8 = Rgba8::opaque(0, 0, 0);

const fn rgb8(r: u8, g: u8, b: u8) -> Rgba8 { Rgba8::opaque(r, g, b) }

fn flatten_over(c: Rgba8, bg: Rgba8) -> Rgba8 {
    if c.a == 255 { c } else { SrgbPremul8::from_rgba(c).over_opaque(bg.with_alpha(255)) }
}

fn base_ext(
    bg: Rgba8, text: Rgba8, accent: Rgba8, line: Rgba8, hover: Rgba8, active: Rgba8, dim: Rgba8,
    light: bool, chrome: ChromeKind, surface: BarSurfaceKind, blend_space: InterpolationSpace,
) -> ExtendedPalette {
    let pal = Pal {
        bg: bg.to_colorref().raw(), line: flatten_over(line, bg).to_colorref().raw(),
        hover: flatten_over(hover, bg).to_colorref().raw(), active: flatten_over(active, bg).to_colorref().raw(),
        accent: accent.to_colorref().raw(), text: flatten_over(text, bg).to_colorref().raw(),
        dim: flatten_over(dim, bg).to_colorref().raw(),
    };
    let mut ext = ExtendedPalette::derive_from(
        pal, light, OnAccentMode::Auto,
        if light { CardAnchor::PureWhite } else { CardAnchor::MixBgText },
        surface, chrome,
    );
    ext.stroke_default = line;
    ext.control_hover = hover;
    ext.control_pressed = active;
    ext.text_primary = text;
    ext.text_secondary = dim;
    ext.blend_space = blend_space;
    ext.composite_space = CompositeAlphaSpace::SrgbPremul;
    ext.accent_ramp = AccentRamp::derive(accent, blend_space);
    ext.on_accent = if crate::style::color::contrast_ratio(WHITE, accent) >= 4.5 { WHITE } else { BLACK };
    ext
}

#[allow(clippy::too_many_arguments)]
fn xp_palette(
    taskbar_bg: Rgba8, taskbar_fg: Rgba8, taskbar_systray_bg: Rgba8, taskbar_start_btn_bg: Rgba8,
    taskbar_btn_border: Rgba8, title_active_bg: Rgba8, title_active_fg: Rgba8,
    title_inactive_bg: Rgba8, title_inactive_fg: Rgba8, accent: Rgba8, border: Rgba8,
    dialog: Rgba8, elevated: Rgba8,
) -> ExtendedPalette {
    let mut ext = base_ext(
        WHITE, BLACK, accent, border, rgb8(0xF2, 0xC9, 0x77),
        rgb8(0xE6, 0x8B, 0x2C), rgb8(0x54, 0x54, 0x4C),
        true, ChromeKind::WinXpLuna, BarSurfaceKind::WinXpLuna, InterpolationSpace::Srgb,
    );
    ext.window_client = WHITE;
    ext.dialog_surface = dialog;
    ext.elevated_pane = elevated;
    ext.stroke_secondary = rgb8(0xAC, 0xA8, 0x99);
    ext.divider = rgb8(0xAC, 0xA8, 0x99);
    ext.text_disabled = rgb8(0x71, 0x6F, 0x64);
    ext.titlebar_active_bg = title_active_bg;
    ext.titlebar_active_fg = title_active_fg;
    ext.titlebar_inactive_bg = title_inactive_bg;
    ext.titlebar_inactive_fg = title_inactive_fg;
    ext.taskbar_bg = taskbar_bg;
    ext.taskbar_fg = taskbar_fg;
    ext.taskbar_systray_bg = taskbar_systray_bg;
    ext.taskbar_start_btn_bg = taskbar_start_btn_bg;
    ext.taskbar_btn_border = taskbar_btn_border;
    ext.close_default_bg = rgb8(0xDE, 0x5C, 0x2F);
    ext.close_hover_bg = rgb8(0xFF, 0x33, 0x00);
    ext.semantic_success = rgb8(0x22, 0xC0, 0x20);
    ext.semantic_warning = rgb8(0xFF, 0xCC, 0x00);
    ext.semantic_error = rgb8(0xFF, 0x33, 0x00);
    ext
}

fn win7_palette(variant: EraVariant) -> ExtendedPalette {
    let mut ext = base_ext(
        WHITE, BLACK, rgb8(0x00, 0x66, 0xCC), rgb8(0xA8, 0xB8, 0xCC),
        rgb8(0xE5, 0xF3, 0xFB), rgb8(0xCB, 0xE8, 0xF6), rgb8(0x5A, 0x5A, 0x5A),
        true, ChromeKind::Win7Gloss, BarSurfaceKind::Win7Aero, InterpolationSpace::Srgb,
    );
    ext.window_client = WHITE;
    ext.dialog_surface = rgb8(0xF0, 0xF0, 0xF0);
    ext.stroke_secondary = rgb8(0x8E, 0x8F, 0x8F);
    ext.divider = rgb8(0xCF, 0xCF, 0xCF);
    ext.text_disabled = rgb8(0x6D, 0x6D, 0x6D);
    ext.close_default_bg = rgb8(0xD5, 0x4F, 0x36);
    ext.close_hover_bg = rgb8(0xD4, 0x28, 0x09);
    ext.close_hover_glow = rgb8(0xE6, 0x8E, 0x75);
    ext.close_pressed_bg = rgb8(0x7D, 0x0D, 0x01);
    ext.titlebar_active_fg = BLACK;
    ext.taskbar_fg = BLACK;
    ext.taskbar_start_btn_bg = rgb8(0x33, 0x99, 0xFF);
    match variant {
        EraVariant::Win7AeroGlass => {
            ext.titlebar_active_bg = Rgba8::new(0x74, 0xB8, 0xFC, 107); // 0.42
            ext.titlebar_inactive_bg = Rgba8::new(0xB9, 0xD1, 0xEA, 107);
            ext.titlebar_inactive_fg = rgb8(0x43, 0x4E, 0x54);
            // Translucent dark-blue Aero Glass Superbar with white text/icons.
            ext.taskbar_bg = Rgba8::new(28, 52, 78, 205);
            ext.taskbar_fg = WHITE;
            ext.taskbar_systray_bg = Rgba8::new(24, 46, 70, 215);
            ext.taskbar_btn_border = Rgba8::new(255, 255, 255, 110);
        }
        EraVariant::Win7AeroOpaque => {
            ext.titlebar_active_bg = rgb8(0xC4, 0xD9, 0xEE);
            ext.titlebar_inactive_bg = rgb8(0xEB, 0xEB, 0xEB);
            ext.titlebar_inactive_fg = rgb8(0x6D, 0x6D, 0x6D);
            ext.taskbar_bg = rgb8(0xC4, 0xD9, 0xEE);
            ext.taskbar_systray_bg = rgb8(0xB6, 0xCE, 0xE7);
            ext.taskbar_btn_border = rgb8(0x8E, 0xA8, 0xC4);
        }
        _ => {
            ext.titlebar_active_bg = rgb8(0x99, 0xB4, 0xD1);
            ext.titlebar_inactive_bg = rgb8(0xD7, 0xE4, 0xF2);
            ext.titlebar_inactive_fg = rgb8(0x43, 0x4E, 0x54);
            ext.taskbar_bg = rgb8(0x99, 0xB4, 0xD1);
            ext.taskbar_systray_bg = rgb8(0x8C, 0xA7, 0xC4);
            ext.taskbar_btn_border = rgb8(0x6E, 0x86, 0xA0);
        }
    }
    ext
}

fn win8_family_palette(is_81: bool) -> ExtendedPalette {
    let mut ext = base_ext(
        WHITE, BLACK, rgb8(0x00, 0x72, 0xC6),
        if is_81 { rgb8(0x42, 0x7E, 0xBC) } else { rgb8(0xB4, 0xB4, 0xB4) },
        rgb8(0xE5, 0xF3, 0xFB), rgb8(0xCC, 0xE8, 0xFF), rgb8(0x5E, 0x5E, 0x5E),
        true, ChromeKind::Modern, BarSurfaceKind::Solid, InterpolationSpace::Srgb,
    );
    ext.window_client = WHITE;
    ext.dialog_surface = rgb8(0xF0, 0xF0, 0xF0);
    ext.divider = rgb8(0xD4, 0xD4, 0xD4);
    ext.titlebar_inactive_bg = rgb8(0xEB, 0xEB, 0xEB);
    ext.titlebar_inactive_fg = rgb8(0x5A, 0x5A, 0x5A);
    ext.close_default_bg = rgb8(0xC7, 0x50, 0x50);
    ext.close_hover_bg = rgb8(0xE0, 0x43, 0x43);
    ext.taskbar_fg = WHITE;
    ext.taskbar_btn_border = Rgba8::new(255, 255, 255, 36); // rgba(#FFFFFF, 0.14)
    if is_81 {
        // Dark translucent taskbar + sky-blue window titlebar (#70AEE8 with #101822 text >= 4.5:1).
        ext.taskbar_bg = Rgba8::new(24, 28, 34, 220);
        ext.taskbar_systray_bg = Rgba8::new(24, 28, 34, 232);
        ext.taskbar_start_btn_bg = WHITE;
        ext.titlebar_active_bg = rgb8(0x70, 0xAE, 0xE8);
        ext.titlebar_active_fg = rgb8(0x10, 0x18, 0x22);
    } else {
        // Slightly deeper than #2672EC (ratio 4.47) to meet WCAG AA >= 4.5:1 with #FFFFFF text.
        ext.taskbar_bg = Rgba8::new(0x1B, 0x1F, 0x26, 224);
        ext.taskbar_systray_bg = Rgba8::new(0x17, 0x1B, 0x21, 236);
        ext.taskbar_start_btn_bg = Rgba8::new(0, 0, 0, 0);
        ext.titlebar_active_bg = rgb8(0x20, 0x6B, 0xE6);
        ext.titlebar_active_fg = WHITE;
    }
    ext
}

fn win10_palette(dark: bool) -> ExtendedPalette {
    let accent = rgb8(0x00, 0x78, 0xD7);
    if dark {
        let mut ext = base_ext(
            BLACK, WHITE, accent, rgb8(0x33, 0x33, 0x33), rgb8(0x2B, 0x2B, 0x2B),
            rgb8(0x3A, 0x3A, 0x3A), Rgba8::new(255, 255, 255, 178),
            false, ChromeKind::Modern, BarSurfaceKind::Frosted, InterpolationSpace::Linear,
        );
        ext.dialog_surface = rgb8(0x20, 0x20, 0x20);
        ext.elevated_pane = rgb8(0x1F, 0x1F, 0x1F);
        ext.divider = rgb8(0x33, 0x33, 0x33);
        ext.taskbar_bg = Rgba8::new(0x10, 0x10, 0x10, 217);
        ext.taskbar_fg = WHITE;
        ext.taskbar_systray_bg = Rgba8::new(0x10, 0x10, 0x10, 228);
        ext.taskbar_start_btn_bg = WHITE;
        ext.taskbar_btn_border = Rgba8::new(255, 255, 255, 32);
        ext.titlebar_active_bg = rgb8(0x1F, 0x1F, 0x1F);
        ext.titlebar_active_fg = WHITE;
        ext.close_hover_bg = rgb8(0xE8, 0x11, 0x23);
        ext.semantic_success = rgb8(0x12, 0x8B, 0x44);
        ext.semantic_info = rgb8(0x2C, 0x71, 0xB9);
        ext.semantic_warning = rgb8(0xFD, 0xC2, 0x14);
        ext.semantic_error = rgb8(0xD8, 0x24, 0x29);
        ext
    } else {
        let mut ext = base_ext(
            WHITE, BLACK, accent, rgb8(0xCC, 0xCC, 0xCC), rgb8(0xE6, 0xE6, 0xE6),
            rgb8(0xCC, 0xCC, 0xCC), Rgba8::new(0, 0, 0, 166),
            true, ChromeKind::Modern, BarSurfaceKind::Frosted, InterpolationSpace::Linear,
        );
        ext.dialog_surface = rgb8(0xF2, 0xF2, 0xF2);
        ext.elevated_pane = rgb8(0xE6, 0xE6, 0xE6);
        ext.divider = rgb8(0xD4, 0xD4, 0xD4);
        ext.taskbar_bg = Rgba8::new(0xEE, 0xEE, 0xEE, 224);
        ext.taskbar_fg = BLACK;
        ext.taskbar_systray_bg = Rgba8::new(0xE6, 0xE6, 0xE6, 232);
        ext.taskbar_start_btn_bg = BLACK;
        ext.taskbar_btn_border = Rgba8::new(0, 0, 0, 32);
        ext.titlebar_active_bg = WHITE;
        ext.titlebar_active_fg = BLACK;
        ext.close_hover_bg = rgb8(0xE8, 0x11, 0x23);
        ext
    }
}

fn win11_palette(dark: bool) -> ExtendedPalette {
    if dark {
        let mut ext = base_ext(
            rgb8(0x20, 0x20, 0x20), WHITE, rgb8(0x60, 0xCD, 0xFF),
            Rgba8::new(255, 255, 255, 28), Rgba8::new(255, 255, 255, 21),
            Rgba8::new(255, 255, 255, 12), Rgba8::new(255, 255, 255, 197),
            false, ChromeKind::Modern, BarSurfaceKind::Frosted, InterpolationSpace::Linear,
        );
        ext.dialog_surface = rgb8(0x20, 0x20, 0x20);
        ext.elevated_pane = rgb8(0x0A, 0x0A, 0x0A);
        ext.layer_default = Rgba8::new(0x3A, 0x3A, 0x3A, 76);
        ext.card_default = Rgba8::new(255, 255, 255, 13); // #2B2B2B over #202020 in SrgbPremul8
        ext.stroke_secondary = Rgba8::new(255, 255, 255, 42);
        ext.divider = Rgba8::new(255, 255, 255, 24);
        ext.taskbar_bg = Rgba8::new(0x1C, 0x1C, 0x1C, 224);
        ext.taskbar_fg = WHITE;
        ext.taskbar_systray_bg = Rgba8::new(0x1C, 0x1C, 0x1C, 232);
        ext.taskbar_start_btn_bg = rgb8(0x60, 0xCD, 0xFF);
        ext.taskbar_btn_border = Rgba8::new(255, 255, 255, 24);
        ext.titlebar_active_bg = rgb8(0x20, 0x20, 0x20);
        ext.titlebar_active_fg = WHITE;
        ext.smoke_scrim = Rgba8::new(0, 0, 0, 77);
        ext
    } else {
        let mut ext = base_ext(
            rgb8(0xF3, 0xF3, 0xF3), Rgba8::new(0, 0, 0, 228), rgb8(0x00, 0x67, 0xC0),
            Rgba8::new(0, 0, 0, 38), Rgba8::new(0, 0, 0, 12),
            Rgba8::new(0, 0, 0, 24), Rgba8::new(0, 0, 0, 158),
            true, ChromeKind::Modern, BarSurfaceKind::Frosted, InterpolationSpace::Linear,
        );
        ext.dialog_surface = rgb8(0xF3, 0xF3, 0xF3);
        ext.elevated_pane = rgb8(0xDA, 0xDA, 0xDA);
        ext.layer_default = Rgba8::new(255, 255, 255, 128);
        ext.card_default = Rgba8::new(255, 255, 255, 179);
        ext.stroke_secondary = Rgba8::new(0, 0, 0, 56);
        ext.divider = Rgba8::new(0, 0, 0, 26);
        ext.taskbar_bg = Rgba8::new(0xEE, 0xEE, 0xEE, 224);
        ext.taskbar_fg = Rgba8::new(0, 0, 0, 228);
        ext.taskbar_systray_bg = Rgba8::new(0xEE, 0xEE, 0xEE, 232);
        ext.taskbar_start_btn_bg = rgb8(0x00, 0x67, 0xC0);
        ext.taskbar_btn_border = Rgba8::new(0, 0, 0, 24);
        ext.titlebar_active_bg = rgb8(0xF3, 0xF3, 0xF3);
        ext.titlebar_active_fg = Rgba8::new(0, 0, 0, 228);
        ext.smoke_scrim = Rgba8::new(0, 0, 0, 77);
        ext
    }
}

fn win11_hc(bg: Rgba8, fg: Rgba8, accent: Rgba8, light: bool) -> ExtendedPalette {
    let mut ext = base_ext(
        bg, fg, accent, fg, accent, accent, fg,
        light, ChromeKind::Modern, BarSurfaceKind::Solid, InterpolationSpace::Srgb,
    );
    ext.window_client = bg;
    ext.dialog_surface = bg;
    ext.elevated_pane = bg;
    ext.card_default = bg;
    ext.text_primary = fg;
    ext.text_secondary = fg;
    ext.taskbar_bg = bg;
    ext.taskbar_fg = fg;
    ext.taskbar_systray_bg = bg;
    ext.taskbar_start_btn_bg = accent;
    ext.taskbar_btn_border = fg;
    ext.titlebar_active_bg = bg;
    ext.titlebar_active_fg = fg;
    ext
}

pub(super) fn palette_for(variant: EraVariant) -> ExtendedPalette {
    match variant {
        EraVariant::XpLunaBlue => xp_palette(
            rgb8(0x24, 0x5D, 0xDA), WHITE, rgb8(0x14, 0xA5, 0xF4), rgb8(0x31, 0xA4, 0x31), rgb8(0x0B, 0x3A, 0x9E),
            rgb8(0x00, 0x62, 0xEA), WHITE, rgb8(0x8E, 0xB6, 0xD9), rgb8(0xD2, 0xEC, 0xFF),
            rgb8(0x31, 0x6A, 0xC5), rgb8(0x7F, 0x9D, 0xB9), rgb8(0xEC, 0xE9, 0xD8), rgb8(0xD6, 0xDF, 0xF5),
        ),
        EraVariant::XpLunaOlive => xp_palette(
            rgb8(0x7E, 0x93, 0x56), rgb8(0x11, 0x18, 0x09), rgb8(0x9C, 0xB2, 0x6A), rgb8(0xCC, 0x66, 0x00), rgb8(0x52, 0x62, 0x34),
            rgb8(0x7E, 0x93, 0x56), rgb8(0x11, 0x18, 0x09), rgb8(0xC2, 0xC9, 0xAD), rgb8(0x4E, 0x54, 0x41),
            rgb8(0x5A, 0x72, 0x33), rgb8(0x8A, 0x9B, 0x68), rgb8(0xEC, 0xE9, 0xD8), rgb8(0xE8, 0xEC, 0xD6),
        ),
        EraVariant::XpLunaSilver => xp_palette(
            rgb8(0xB4, 0xB7, 0xC7), rgb8(0x10, 0x14, 0x20), rgb8(0xCC, 0xCF, 0xDD), rgb8(0x31, 0xA4, 0x31), rgb8(0x7A, 0x7E, 0x91),
            rgb8(0xB4, 0xB7, 0xC7), rgb8(0x10, 0x14, 0x20), rgb8(0xDD, 0xDE, 0xE5), rgb8(0x5C, 0x60, 0x6E),
            rgb8(0x4E, 0x54, 0x6D), rgb8(0x8E, 0x92, 0xA4), rgb8(0xEC, 0xE9, 0xD8), rgb8(0xE4, 0xE6, 0xEE),
        ),
        EraVariant::XpRoyale => xp_palette(
            rgb8(0x1C, 0x56, 0xB5), WHITE, rgb8(0x17, 0x82, 0xD6), rgb8(0x38, 0xA8, 0x38), rgb8(0x0D, 0x36, 0x78),
            rgb8(0x1C, 0x56, 0xB5), WHITE, rgb8(0x8E, 0xB0, 0xD6), rgb8(0xD8, 0xE8, 0xFA),
            rgb8(0x2B, 0x66, 0xC4), rgb8(0x7F, 0x9D, 0xB9), rgb8(0xEB, 0xEE, 0xF5), rgb8(0xD4, 0xE2, 0xF7),
        ),
        EraVariant::XpZune => xp_palette(
            rgb8(0x24, 0x24, 0x24), WHITE, rgb8(0x38, 0x38, 0x38), rgb8(0xE0, 0x6A, 0x00), rgb8(0x50, 0x50, 0x50),
            rgb8(0x24, 0x24, 0x24), WHITE, rgb8(0x70, 0x70, 0x70), rgb8(0xDF, 0xDF, 0xDF),
            rgb8(0xB8, 0x54, 0x00), rgb8(0x7A, 0x7A, 0x7A), rgb8(0xEC, 0xE9, 0xD8), rgb8(0xE2, 0xE2, 0xE2),
        ),
        EraVariant::Win7AeroGlass | EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic => win7_palette(variant),
        EraVariant::Win8Metro => win8_family_palette(false),
        EraVariant::Win81Modern => win8_family_palette(true),
        EraVariant::Win10FluentDark => win10_palette(true),
        EraVariant::Win10FluentLight => win10_palette(false),
        EraVariant::Win11FluentLight => win11_palette(false),
        EraVariant::Win11FluentDark => win11_palette(true),
        EraVariant::Win11HcAquatic => win11_hc(rgb8(0x20, 0x20, 0x20), WHITE, rgb8(0x75, 0xE9, 0xFC), false),
        EraVariant::Win11HcDesert => win11_hc(rgb8(0xFF, 0xFA, 0xEF), rgb8(0x20, 0x20, 0x20), rgb8(0x90, 0x39, 0x09), true),
        EraVariant::Win11HcDusk => win11_hc(rgb8(0x2D, 0x32, 0x36), WHITE, rgb8(0x00, 0x63, 0xB3), false),
        EraVariant::Win11HcNightSky => win11_hc(BLACK, WHITE, rgb8(0xD5, 0xB4, 0xFD), false),
    }
}
