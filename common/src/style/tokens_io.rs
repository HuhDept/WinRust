//! Optional validated JSON design tokens loader (`schema_version: "1.x.x"`) and safe local texture checks.
//!
//! Intentionally avoids any `.msstyles` / PE binary parsing and uses `serde_json::Value` directly
//! (no `serde` derive dependency). All failures are typed and non-panicking.

use std::{
    fmt, fs,
    path::{Component, Path},
};

use serde_json::{Map, Value};

use super::{
    color::{ExtendedPalette, InterpolationSpace},
    tokens_map::{map_geometry, map_motion, map_typography, merge_json_value, parse_blend_space},
    tokens_palette::map_palette,
    typography::TypeScale,
};
use crate::{motion::MotionPolicy, ui_metrics::GeometrySpec};

/// Maximum accepted JSON token payload size (256 KiB).
pub const MAX_TOKENS_JSON_BYTES: usize = 256 * 1024;
/// Supported schema major version (`1.x.x`).
pub const SUPPORTED_SCHEMA_MAJOR: u32 = 1;
/// Maximum accepted local texture image size (16 MiB).
pub const MAX_LOCAL_TEXTURE_BYTES: u64 = 16 * 1024 * 1024;

/// Validation and parsing errors returned by [`parse_tokens_json`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TokensError {
    TooLarge { bytes: usize, max: usize },
    InvalidJson(String),
    UnsupportedSchema(String),
    MissingField(&'static str),
    UnknownEra(String),
    InvalidColor(String),
    InheritanceCycle(String),
}

impl fmt::Display for TokensError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes, max } => write!(f, "tokens payload too large: {bytes} > {max}"),
            Self::InvalidJson(msg) => write!(f, "invalid tokens JSON: {msg}"),
            Self::UnsupportedSchema(v) => write!(f, "unsupported schema_version: {v}"),
            Self::MissingField(field) => write!(f, "missing required field: {field}"),
            Self::UnknownEra(id) => write!(f, "unknown inherited era: {id}"),
            Self::InvalidColor(msg) => write!(f, "invalid color token: {msg}"),
            Self::InheritanceCycle(chain) => write!(f, "era inheritance cycle: {chain}"),
        }
    }
}

impl std::error::Error for TokensError {}

/// Fully resolved design tokens for a single era entry.
#[derive(Clone, PartialEq, Debug)]
pub struct ParsedEraTokens {
    pub id: String,
    pub display_name: String,
    pub blend_space: InterpolationSpace,
    pub palette: ExtendedPalette,
    pub geometry: GeometrySpec,
    pub type_scale: TypeScale,
    pub motion: MotionPolicy,
    pub palette_light: Option<ExtendedPalette>,
    pub palette_dark: Option<ExtendedPalette>,
}

/// Validated design token bundle containing metadata and resolved eras.
#[derive(Clone, PartialEq, Debug)]
pub struct TokenBundle {
    pub schema_version: String,
    pub reference_dpi: u32,
    pub eras: Vec<ParsedEraTokens>,
}

fn validate_schema_version(root: &Map<String, Value>) -> Result<String, TokensError> {
    let version = root
        .get("schema_version")
        .and_then(Value::as_str)
        .ok_or(TokensError::MissingField("schema_version"))?;
    let major = version
        .split('.')
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or_else(|| TokensError::UnsupportedSchema(version.to_string()))?;
    if major != SUPPORTED_SCHEMA_MAJOR {
        return Err(TokensError::UnsupportedSchema(version.to_string()));
    }
    Ok(version.to_string())
}

fn resolve_era_object(
    id: &str,
    eras: &Map<String, Value>,
    visiting: &mut Vec<String>,
) -> Result<Map<String, Value>, TokensError> {
    if visiting.iter().any(|v| v == id) {
        visiting.push(id.to_string());
        return Err(TokensError::InheritanceCycle(visiting.join(" -> ")));
    }
    let raw = eras.get(id).ok_or_else(|| TokensError::UnknownEra(id.to_string()))?;
    let obj = raw
        .as_object()
        .ok_or_else(|| TokensError::InvalidJson(format!("era '{id}' must be an object")))?;

    let mut merged = if let Some(parent_id) = obj
        .get("meta")
        .and_then(Value::as_object)
        .and_then(|m| m.get("inherits"))
        .and_then(Value::as_str)
    {
        visiting.push(id.to_string());
        let parent_obj = resolve_era_object(parent_id, eras, visiting)?;
        visiting.pop();
        let combined = merge_json_value(&Value::Object(parent_obj), raw);
        combined.as_object().cloned().unwrap_or_default()
    } else {
        obj.clone()
    };

    if let Some(geo_ov) = merged.remove("geometry_overrides") {
        let base_geo = merged.get("geometry").cloned().unwrap_or(Value::Object(Map::new()));
        merged.insert("geometry".to_string(), merge_json_value(&base_geo, &geo_ov));
    }
    if let Some(mo_ov) = merged.remove("motion_overrides") {
        let base_mo = merged.get("motion").cloned().unwrap_or(Value::Object(Map::new()));
        merged.insert("motion".to_string(), merge_json_value(&base_mo, &mo_ov));
    }
    Ok(merged)
}

fn build_era(id: &str, obj: &Map<String, Value>) -> Result<ParsedEraTokens, TokensError> {
    let meta = obj.get("meta").and_then(Value::as_object);
    let display_name = meta
        .and_then(|m| m.get("display_name"))
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_string();
    let blend_space = parse_blend_space(meta);

    let mut palette_light = None;
    let mut palette_dark = None;
    if let Some(modes) = obj.get("palette_modes").and_then(Value::as_object) {
        if let Some(lm) = modes.get("light").and_then(Value::as_object) {
            palette_light = Some(map_palette(lm, true, blend_space)?);
        }
        if let Some(dm) = modes.get("dark").and_then(Value::as_object) {
            palette_dark = Some(map_palette(dm, false, blend_space)?);
        }
    }

    let palette = if let Some(pal_obj) = obj.get("palette").and_then(Value::as_object) {
        let is_light = id.contains("xp") || id.contains("7_") || id.contains("8_");
        map_palette(pal_obj, is_light, blend_space)?
    } else if let Some(dark) = palette_dark {
        dark
    } else if let Some(light) = palette_light {
        light
    } else {
        return Err(TokensError::MissingField("palette"));
    };

    let geometry = map_geometry(obj.get("geometry").and_then(Value::as_object));
    let type_scale = map_typography(obj.get("typography").and_then(Value::as_object));
    let motion = map_motion(obj.get("motion").and_then(Value::as_object));

    Ok(ParsedEraTokens {
        id: id.to_string(),
        display_name,
        blend_space,
        palette,
        geometry,
        type_scale,
        motion,
        palette_light,
        palette_dark,
    })
}

/// Parses and validates a JSON design token bundle (`<= MAX_TOKENS_JSON_BYTES`, `schema_version` major 1).
pub fn parse_tokens_json(raw: &[u8]) -> Result<TokenBundle, TokensError> {
    if raw.len() > MAX_TOKENS_JSON_BYTES {
        return Err(TokensError::TooLarge { bytes: raw.len(), max: MAX_TOKENS_JSON_BYTES });
    }
    let val: Value = serde_json::from_slice(raw).map_err(|e| TokensError::InvalidJson(e.to_string()))?;
    let root = val
        .as_object()
        .ok_or_else(|| TokensError::InvalidJson("root value must be a JSON object".into()))?;
    let schema_version = validate_schema_version(root)?;
    let reference_dpi = root
        .get("reference_dpi")
        .and_then(Value::as_u64)
        .filter(|&v| v > 0 && v <= u32::MAX as u64)
        .unwrap_or(96) as u32;
    let eras_map = root
        .get("eras")
        .and_then(Value::as_object)
        .ok_or(TokensError::MissingField("eras"))?;

    let mut eras = Vec::with_capacity(eras_map.len());
    let mut visiting = Vec::new();
    for id in eras_map.keys() {
        visiting.clear();
        let resolved = resolve_era_object(id, eras_map, &mut visiting)?;
        eras.push(build_era(id, &resolved)?);
    }
    Ok(TokenBundle { schema_version, reference_dpi, eras })
}

/// Loads and validates a local JSON design token file, returning `None` on any error without panicking.
pub fn load_tokens_file_or_default(path: &Path) -> Option<TokenBundle> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_TOKENS_JSON_BYTES as u64 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    parse_tokens_json(&bytes).ok()
}

/// Validates that `path` is a safe local raster texture reference (`.png`/`.bmp`, no `..`, `<= 16 MiB`).
pub fn validate_local_texture_path(path: &Path) -> Result<(), &'static str> {
    if path.as_os_str().is_empty() {
        return Err("empty texture path");
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("parent directory traversal is not allowed");
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or("texture path must have a .png or .bmp extension")?;
    if !ext.eq_ignore_ascii_case("png") && !ext.eq_ignore_ascii_case("bmp") {
        return Err("only .png and .bmp local textures are allowed");
    }
    if let Ok(meta) = fs::metadata(path) {
        if !meta.is_file() {
            return Err("texture path must point to a regular file");
        }
        if meta.len() > MAX_LOCAL_TEXTURE_BYTES {
            return Err("local texture exceeds 16 MiB limit");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::Easing;
    use crate::style::color::Rgba8;
    use crate::style::typography::{TextRenderPolicy, TypographyRole};
    use crate::ui_metrics::TitleAlignment;

    const SIX_ERAS_FIXTURE: &str = r##"{
        "schema_version": "1.1.0",
        "reference_dpi": 96,
        "eras": {
            "win_xp_luna_blue": {
                "meta": { "display_name": "Windows XP — Luna Blue", "blend_color_space": "srgb" },
                "palette": {
                    "window_client_bg": { "hex": "#FFFFFF", "alpha": 1.0 },
                    "dialog_surface_bg": { "hex": "#ECE9D8", "alpha": 1.0 },
                    "accent_selection": { "hex": "#316AC5", "alpha": 1.0 }
                },
                "geometry": {
                    "base_grid_px": 1,
                    "taskbar": { "height_normal_px": 30 },
                    "window": { "titlebar_height_px": 28, "border_visible_px": 3, "corner_radius_top_px": 8, "corner_radius_bottom_px": 0 },
                    "controls": { "caption_btn_std_px": [21, 21], "caption_btn_close_px": [21, 21], "control_radius_px": 1 }
                },
                "typography": { "ui_family": "Tahoma", "titlebar_family": "Trebuchet MS", "body_size_px": 10.67, "title_size_px": 13.33, "title_weight": 700, "rendering": "gdi_standard_or_cleartype" },
                "motion": { "control_state_transition_ms": 0, "enter_curve": "step_end", "enter_duration_ms": 0, "exit_curve": "step_end", "exit_duration_ms": 0 }
            },
            "win_7_aero_glass": {
                "meta": { "display_name": "Windows 7 — Aero Glass", "blend_color_space": "srgb" },
                "palette": {
                    "window_client_bg": { "hex": "#FFFFFF", "alpha": 1.0 },
                    "dialog_surface_bg": { "hex": "#F0F0F0", "alpha": 1.0 },
                    "accent_selection": { "hex": "#3399FF", "alpha": 1.0 }
                },
                "geometry": {
                    "taskbar": { "height_normal_px": 40, "height_compact_px": 30, "show_desktop_width_px": 15 },
                    "window": { "titlebar_height_px": 30, "corner_radius_top_px": 6, "corner_radius_bottom_px": 6 },
                    "controls": { "caption_btn_std_px": [29, 20], "caption_btn_close_px": [48, 20], "caption_cluster_bottom_radius_px": 5 }
                },
                "typography": { "ui_family": "Segoe UI", "body_size_px": 12, "rendering": "directwrite_cleartype" },
                "motion": { "hover_delay_ms": 400, "control_state_transition_ms": 150 }
            },
            "win_8_metro": {
                "meta": { "display_name": "Windows 8 — Metro 1.0", "blend_color_space": "srgb" },
                "palette": {
                    "window_client_bg": { "hex": "#FFFFFF", "alpha": 1.0 },
                    "brand_accent": { "hex": "#00ADEF", "alpha": 1.0 },
                    "close_default_bg": { "hex": "#C75050", "alpha": 1.0 }
                },
                "geometry": {
                    "base_grid_px": 20,
                    "taskbar": { "height_normal_px": 40, "height_compact_px": 30 },
                    "window": { "titlebar_height_px": 30, "title_alignment": "center", "corner_radius_top_px": 0, "corner_radius_bottom_px": 0 },
                    "controls": { "caption_btn_std_px": [26, 20], "caption_btn_close_px": [45, 20], "control_radius_px": 0 }
                },
                "typography": { "ui_family": "Segoe UI", "desktop_body_size_px": 12, "metro_header_px": 56, "metro_subheader_px": 26.67, "rendering": "directwrite_cleartype" },
                "motion": { "enter_curve": [0.1, 0.9, 0.2, 1.0], "enter_duration_ms": 367, "fade_curve": "linear", "fade_duration_ms": 83 }
            },
            "win_8_1_update1": {
                "meta": { "display_name": "Windows 8.1 — Update 1", "inherits": "win_8_metro" },
                "geometry_overrides": { "base_grid_px": 5 },
                "motion_overrides": { "hover_delay_ms": 320 }
            },
            "win_10_fluent_dark": {
                "meta": { "display_name": "Windows 10 — Fluent Wave 1", "blend_color_space": "linear" },
                "palette": {
                    "window_client_bg": { "hex": "#000000", "alpha": 1.0 },
                    "explorer_main_bg": { "hex": "#202020", "alpha": 1.0 },
                    "text_secondary": { "hex": "#FFFFFF", "alpha": 0.60 },
                    "accent_default": { "hex": "#0078D7", "alpha": 1.0 }
                },
                "geometry": {
                    "base_grid_px": 4,
                    "taskbar": { "height_normal_px": 40, "height_compact_px": 30 },
                    "window": { "titlebar_height_px": 32, "corner_radius_top_px": 0, "corner_radius_bottom_px": 0 },
                    "controls": { "caption_btn_std_px": [46, 32], "caption_btn_close_px": [46, 32], "control_radius_px": 0 }
                },
                "typography": { "ui_family": "Segoe UI", "body_size_px": 14, "tooltip_size_px": 12, "line_height_ratio": 1.25, "rendering": "directwrite_grayscale_on_acrylic" }
            },
            "win_11_fluent2": {
                "meta": { "display_name": "Windows 11 — Fluent 2", "blend_color_space": "linear" },
                "palette_modes": {
                    "light": {
                        "solid_base": { "hex": "#F3F3F3", "alpha": 1.0 },
                        "text_primary": { "hex": "#000000", "alpha": 0.894 },
                        "accent_default": { "hex": "#0078D4", "alpha": 1.0 },
                        "semantic_success": { "hex": "#0F7B0F", "bg_hex": "#DFF6DD" }
                    },
                    "dark": {
                        "solid_base": { "hex": "#202020", "alpha": 1.0 },
                        "text_primary": { "hex": "#FFFFFF", "alpha": 1.0 },
                        "accent_default": { "hex": "#60CDFF", "alpha": 1.0 },
                        "semantic_critical": { "hex": "#FF99A4", "bg_hex": "#442726" }
                    }
                },
                "geometry": {
                    "base_grid_px": 4,
                    "taskbar": { "height_normal_px": 48, "height_compact_reg_px": 32, "app_icon_px": 24, "indicator_height_px": 3 },
                    "window": { "titlebar_compact_px": 32, "titlebar_expanded_px": 48, "corner_radius_top_px": 8, "corner_radius_bottom_px": 8 },
                    "controls": { "caption_btn_std_px": [46, 32], "caption_btn_close_px": [46, 32], "control_radius_px": 4, "overlay_radius_px": 8, "tooltip_radius_px": 4 }
                },
                "typography": { "ui_family": "Segoe UI Variable", "rendering": "directwrite_variable_opsz" },
                "motion": {
                    "direct_in": { "bezier": [0, 0, 0, 1], "durations_ms": [167, 250, 333] },
                    "point_to_point": { "bezier": [0.55, 0.55, 0, 1], "durations_ms": [167, 250, 333] },
                    "smooth_out": { "bezier": [1, 0, 1, 1], "duration_ms": 167 },
                    "fade_min": { "bezier": "linear", "duration_ms": 83 }
                }
            }
        }
    }"##;

    #[test]
    fn parses_all_six_eras_inheritance_and_palette_modes() {
        let bundle = parse_tokens_json(SIX_ERAS_FIXTURE.as_bytes()).unwrap();
        assert_eq!(bundle.schema_version, "1.1.0");
        assert_eq!(bundle.reference_dpi, 96);
        assert_eq!(bundle.eras.len(), 6);

        let by_id = |id: &str| bundle.eras.iter().find(|e| e.id == id).unwrap();

        let xp = by_id("win_xp_luna_blue");
        assert_eq!(xp.blend_space, InterpolationSpace::Srgb);
        assert_eq!(xp.palette.dialog_surface, Rgba8::opaque(0xEC, 0xE9, 0xD8));
        assert_eq!(xp.geometry.taskbar_normal_dip, 30);
        assert_eq!(xp.type_scale.style_for(TypographyRole::Body, false).render_policy, TextRenderPolicy::GdiClassic);
        assert_eq!(xp.motion.enter.duration_ms, 0);
        assert_eq!(xp.motion.enter.easing, Easing::StepEnd);

        let w81 = by_id("win_8_1_update1");
        assert_eq!(w81.geometry.base_grid_dip, 5);
        assert_eq!(w81.geometry.title_alignment, TitleAlignment::Center); // inherited from win_8_metro
        assert_eq!(w81.palette.accent_ramp.base, Rgba8::opaque(0x00, 0xAD, 0xEF));
        assert_eq!(w81.motion.enter.duration_ms, 367);
        assert_eq!(w81.motion.hover_delay_ms, 320);

        let w10 = by_id("win_10_fluent_dark");
        assert_eq!(w10.blend_space, InterpolationSpace::Linear);
        assert_eq!(w10.palette.text_secondary.a, 153); // 0.60 * 255
        assert_eq!(w10.type_scale.style_for(TypographyRole::Body, false).render_policy, TextRenderPolicy::DirectWriteGrayscale);

        let w11 = by_id("win_11_fluent2");
        assert_eq!(w11.blend_space, InterpolationSpace::Linear);
        let light = w11.palette_light.unwrap();
        let dark = w11.palette_dark.unwrap();
        assert_eq!(light.window_client, Rgba8::opaque(0xF3, 0xF3, 0xF3));
        assert_eq!(light.semantic_success_bg, Rgba8::opaque(0xDF, 0xF6, 0xDD));
        assert_eq!(dark.window_client, Rgba8::opaque(0x20, 0x20, 0x20));
        assert_eq!(dark.semantic_error_bg, Rgba8::opaque(0x44, 0x27, 0x26));
        assert_eq!(w11.motion.enter.duration_ms, 167);
        assert_eq!(w11.motion.enter.easing, Easing::WIN11_DIRECT_IN);
        assert_eq!(w11.motion.point_to_point.easing, Easing::WIN11_POINT_TO_POINT);
        assert_eq!(w11.motion.exit.easing, Easing::WIN11_SMOOTH_OUT);
        assert_eq!(w11.motion.fade.duration_ms, 83);
    }

    #[test]
    fn rejects_oversize_bad_schema_invalid_json_and_cycles() {
        let big = vec![b' '; MAX_TOKENS_JSON_BYTES + 1];
        assert!(matches!(parse_tokens_json(&big), Err(TokensError::TooLarge { .. })));
        assert!(matches!(parse_tokens_json(b"{not json"), Err(TokensError::InvalidJson(_))));
        assert!(matches!(
            parse_tokens_json(br#"{"schema_version":"2.0.0","eras":{}}"#),
            Err(TokensError::UnsupportedSchema(v)) if v == "2.0.0"
        ));
        let cycle = br#"{
            "schema_version": "1.1.0",
            "eras": {
                "a": { "meta": { "inherits": "b" }, "palette": {} },
                "b": { "meta": { "inherits": "a" }, "palette": {} }
            }
        }"#;
        assert!(matches!(parse_tokens_json(cycle), Err(TokensError::InheritanceCycle(_))));
        let missing_parent = br#"{
            "schema_version": "1.1.0",
            "eras": {
                "a": { "meta": { "inherits": "nope" }, "palette": {} }
            }
        }"#;
        assert!(matches!(parse_tokens_json(missing_parent), Err(TokensError::UnknownEra(id)) if id == "nope"));
        assert!(load_tokens_file_or_default(Path::new("does-not-exist-tokens.json")).is_none());
    }

    #[test]
    fn validate_local_texture_path_enforces_safe_extensions_and_traversal() {
        assert!(validate_local_texture_path(Path::new("textures/glass.png")).is_ok());
        assert!(validate_local_texture_path(Path::new("C:/themes/tile.BMP")).is_ok());
        assert!(validate_local_texture_path(Path::new("")).is_err());
        assert!(validate_local_texture_path(Path::new("../secret.png")).is_err());
        assert!(validate_local_texture_path(Path::new("a/../b.bmp")).is_err());
        assert!(validate_local_texture_path(Path::new("aero.msstyles")).is_err());
        assert!(validate_local_texture_path(Path::new("shell.exe")).is_err());
        assert!(validate_local_texture_path(Path::new("uxtheme.dll")).is_err());
        assert!(validate_local_texture_path(Path::new("noext")).is_err());

        let tmp = std::env::temp_dir().join(format!("winrust-tex-limit-{}.png", std::process::id()));
        let f = fs::File::create(&tmp).unwrap();
        f.set_len(MAX_LOCAL_TEXTURE_BYTES + 1).unwrap();
        drop(f);
        let res = validate_local_texture_path(&tmp);
        let _ = fs::remove_file(&tmp);
        assert!(res.is_err());
    }
}
