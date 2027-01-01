//! Pure mapping helpers from JSON palette tokens to `ExtendedPalette`.

use serde_json::{Map, Value};

use super::{
    BarSurfaceKind, CardAnchor, ChromeKind, OnAccentMode, Pal,
    color::{AccentRamp, ExtendedPalette, InterpolationSpace, Rgba8},
    rgb,
    tokens_io::TokensError,
};

/// Parses a single color entry like `{ "hex": "#FFFFFF", "alpha": 0.6 }` into `Rgba8`.
pub(super) fn parse_color_obj(val: &Value, key: &str) -> Result<Option<Rgba8>, TokensError> {
    let Some(obj) = val.as_object() else {
        return Ok(None);
    };
    let Some(hex) = obj.get("hex").and_then(Value::as_str) else {
        return Ok(None);
    };
    let Some(base) = Rgba8::from_hex_str(hex) else {
        return Err(TokensError::InvalidColor(format!("{key}: invalid hex '{hex}'")));
    };
    let alpha = match obj.get("alpha").and_then(Value::as_f64) {
        Some(a) if a.is_finite() => (a.clamp(0.0, 1.0) * 255.0).round() as u8,
        Some(_) => return Err(TokensError::InvalidColor(format!("{key}: non-finite alpha"))),
        None => base.a,
    };
    Ok(Some(base.with_alpha(alpha)))
}

fn parse_hex_field(obj: &Map<String, Value>, field: &str, key: &str) -> Result<Option<Rgba8>, TokensError> {
    let Some(hex) = obj.get(field).and_then(Value::as_str) else {
        return Ok(None);
    };
    Rgba8::from_hex_str(hex)
        .map(Some)
        .ok_or_else(|| TokensError::InvalidColor(format!("{key}.{field}: invalid hex '{hex}'")))
}

fn base_palette_for(is_light: bool, blend_space: InterpolationSpace) -> ExtendedPalette {
    let base = if is_light {
        Pal {
            bg: rgb(243, 243, 243),
            line: rgb(218, 218, 218),
            hover: rgb(233, 233, 233),
            active: rgb(222, 222, 222),
            accent: rgb(0, 120, 212),
            text: rgb(0, 0, 0),
            dim: rgb(96, 96, 96),
        }
    } else {
        Pal {
            bg: rgb(32, 32, 32),
            line: rgb(58, 58, 58),
            hover: rgb(46, 46, 46),
            active: rgb(58, 58, 58),
            accent: rgb(96, 205, 255),
            text: rgb(255, 255, 255),
            dim: rgb(180, 180, 180),
        }
    };
    let mut pal = ExtendedPalette::derive_from(
        base,
        is_light,
        OnAccentMode::Auto,
        CardAnchor::MixBgText,
        BarSurfaceKind::Frosted,
        ChromeKind::Modern,
    );
    pal.blend_space = blend_space;
    pal
}

/// Maps a JSON palette object (either `palette` or `palette_modes.{light,dark}`) to `ExtendedPalette`.
pub(super) fn map_palette(
    obj: &Map<String, Value>,
    is_light: bool,
    blend_space: InterpolationSpace,
) -> Result<ExtendedPalette, TokensError> {
    let mut p = base_palette_for(is_light, blend_space);
    let mut accent_changed = false;

    for (k, v) in obj {
        let Some(c) = parse_color_obj(v, k)? else {
            continue;
        };
        match k.as_str() {
            "window_client_bg" | "solid_base" => p.window_client = c,
            "dialog_surface_bg" | "solid_base_alt" | "explorer_main_bg" => p.dialog_surface = c,
            "elevated_pane_bg" | "explorer_nav_bg" => p.elevated_pane = c,
            "layer_default" | "chrome_low" => p.layer_default = c,
            "card_default" | "chrome_medium" => p.card_default = c,
            "smoke_scrim" => p.smoke_scrim = c,
            "control_rest" | "chrome_medium_low" => p.control_rest = c,
            "control_hover" | "hover_accent_ring" => p.control_hover = c,
            "control_pressed" => p.control_pressed = c,
            "subtle_hover" => p.subtle_hover = c,
            "subtle_pressed" => p.subtle_pressed = c,
            "border_input" | "border_active" | "border_window_outer" | "control_stroke_default" => {
                p.stroke_default = c;
            }
            "control_stroke_secondary" | "border_window_inner_rim" => p.stroke_secondary = c,
            "divider_default" => p.divider = c,
            "text_primary" | "text_primary_desktop" => p.text_primary = c,
            "text_secondary" => p.text_secondary = c,
            "text_tertiary" => p.text_tertiary = c,
            "text_disabled" => p.text_disabled = c,
            "titlebar_active_bg" => p.titlebar_active_bg = c,
            "titlebar_active_fg" | "text_primary_metro" => p.titlebar_active_fg = c,
            "titlebar_inactive_bg" | "aero_basic_inactive_caption" => p.titlebar_inactive_bg = c,
            "titlebar_inactive_fg" => p.titlebar_inactive_fg = c,
            "close_button_bg" | "close_default_bg" => p.close_default_bg = c,
            "close_hover_bg" => p.close_hover_bg = c,
            "close_pressed_bg" => p.close_pressed_bg = c,
            "close_hover_glow" => p.close_hover_glow = c,
            "semantic_success" => {
                p.semantic_success = c;
                if let Some(bg) = v.as_object().and_then(|o| parse_hex_field(o, "bg_hex", k).transpose()).transpose()? {
                    p.semantic_success_bg = bg;
                }
            }
            "semantic_info" => p.semantic_info = c,
            "semantic_warning" | "semantic_caution" => {
                p.semantic_warning = c;
                if let Some(bg) = v.as_object().and_then(|o| parse_hex_field(o, "bg_hex", k).transpose()).transpose()? {
                    p.semantic_warning_bg = bg;
                }
            }
            "semantic_error" | "semantic_critical" => {
                p.semantic_error = c;
                if let Some(bg) = v.as_object().and_then(|o| parse_hex_field(o, "bg_hex", k).transpose()).transpose()? {
                    p.semantic_error_bg = bg;
                }
            }
            "accent_selection" | "accent_default" | "brand_accent" => {
                p.accent_ramp = AccentRamp::derive(c, blend_space);
                accent_changed = true;
            }
            "aero_basic_active_caption" if !accent_changed => {
                p.titlebar_active_bg = c;
            }
            _ => {}
        }
    }
    Ok(p)
}
