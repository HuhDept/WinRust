//! Pure mapping helpers from validated `serde_json::Value` design tokens to WinRust style types.
//!
//! No I/O, no `Style::*` coupling, and no `serde` derive dependencies.

use std::borrow::Cow;

use serde_json::{Map, Value};

use super::{
    BarSurfaceKind, ChromeKind, FontSpec,
    color::InterpolationSpace,
    typography::{TextRenderPolicy, TypeScale},
};
use crate::{
    motion::{Easing, MotionPolicy, MotionSpec},
    ui_metrics::{GeometrySpec, TitleAlignment},
};

/// Deep-merges `overlay` onto `base` JSON objects recursively (non-object values replace `base`).
pub(super) fn merge_json_value(base: &Value, overlay: &Value) -> Value {
    match (base, overlay) {
        (Value::Object(b), Value::Object(o)) => {
            let mut merged = b.clone();
            for (k, v) in o {
                let next = match merged.get(k) {
                    Some(prev) => merge_json_value(prev, v),
                    None => v.clone(),
                };
                merged.insert(k.clone(), next);
            }
            Value::Object(merged)
        }
        (_, other) => other.clone(),
    }
}

/// Parses a blend color-space string (`"linear"` or `"srgb"`).
pub(super) fn parse_blend_space(meta: Option<&Map<String, Value>>) -> InterpolationSpace {
    match meta.and_then(|m| m.get("blend_color_space")).and_then(Value::as_str) {
        Some(s) if s.eq_ignore_ascii_case("linear") => InterpolationSpace::Linear,
        _ => InterpolationSpace::Srgb,
    }
}

fn get_u16(obj: &Map<String, Value>, key: &str) -> Option<u16> {
    obj.get(key).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0).map(|v| v.round() as u16)
}

fn get_pair_u16(obj: &Map<String, Value>, key: &str) -> Option<(u16, u16)> {
    let arr = obj.get(key)?.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    let w = arr[0].as_f64().filter(|v| v.is_finite() && *v >= 0.0)?.round() as u16;
    let h = arr[1].as_f64().filter(|v| v.is_finite() && *v >= 0.0)?.round() as u16;
    Some((w, h))
}

/// Maps a JSON `geometry` object onto `GeometrySpec`.
pub(super) fn map_geometry(obj: Option<&Map<String, Value>>) -> GeometrySpec {
    let mut g = GeometrySpec::derive_from(
        super::CornerMode::Round,
        ChromeKind::Modern,
        BarSurfaceKind::Frosted,
    );
    let Some(geo) = obj else {
        return g;
    };
    if let Some(v) = get_u16(geo, "base_grid_px") { g.base_grid_dip = v; }

    if let Some(tb) = geo.get("taskbar").and_then(Value::as_object) {
        if let Some(v) = get_u16(tb, "height_normal_px") { g.taskbar_normal_dip = v; }
        if let Some(v) = get_u16(tb, "height_compact_px").or_else(|| get_u16(tb, "height_compact_reg_px")) {
            g.taskbar_compact_dip = v;
        }
        if let Some(v) = get_pair_u16(tb, "start_orb_frame_px") { g.start_orb_dip = v; }
        if let Some(v) = get_u16(tb, "app_icon_px") { g.app_icon_dip = v; }
        if let Some(v) = get_u16(tb, "indicator_height_px") { g.indicator_height_dip = v; }
        if let Some(v) = get_u16(tb, "show_desktop_width_px") { g.show_desktop_width_dip = v; }
    }

    if let Some(w) = geo.get("window").and_then(Value::as_object) {
        if let Some(v) = get_u16(w, "titlebar_height_px") {
            g.titlebar_compact_dip = v;
            g.titlebar_expanded_dip = v;
        }
        if let Some(v) = get_u16(w, "titlebar_compact_px") { g.titlebar_compact_dip = v; }
        if let Some(v) = get_u16(w, "titlebar_expanded_px") { g.titlebar_expanded_dip = v; }
        if let Some(a) = w.get("title_alignment").and_then(Value::as_str) {
            g.title_alignment = if a.eq_ignore_ascii_case("center") {
                TitleAlignment::Center
            } else {
                TitleAlignment::Left
            };
        }
        if let Some(v) = get_u16(w, "border_visible_px").or_else(|| get_u16(w, "border_width_px")) {
            g.border_visible_dip = v;
        }
        if let Some(v) = get_u16(w, "corner_radius_top_px") { g.window_radius_top_dip = v; }
        if let Some(v) = get_u16(w, "corner_radius_bottom_px") { g.window_radius_bottom_dip = v; }
    }

    if let Some(c) = geo.get("controls").and_then(Value::as_object) {
        if let Some(v) = get_pair_u16(c, "caption_btn_std_px") { g.caption_btn_std_dip = v; }
        if let Some(v) = get_pair_u16(c, "caption_btn_close_px") { g.caption_btn_close_dip = v; }
        if let Some(v) = get_u16(c, "caption_cluster_bottom_radius_px") { g.caption_cluster_radius_dip = v; }
        if let Some(v) = get_pair_u16(c, "push_btn_min_px") { g.push_btn_min_dip = v; }
        if let Some(v) = get_u16(c, "checkbox_px") { g.checkbox_dip = v; }
        if let Some(v) = get_u16(c, "control_radius_px") { g.control_radius_dip = v; }
        if let Some(v) = get_u16(c, "flyout_radius_px").or_else(|| get_u16(c, "overlay_radius_px")) {
            g.flyout_radius_dip = v;
        }
        if let Some(v) = get_u16(c, "tooltip_radius_px") { g.tooltip_radius_dip = v; }
        if let Some(v) = get_u16(c, "slider_track_px") { g.slider_track_dip = v; }
        if let Some(v) = get_u16(c, "elevation_border_gradient_px") { g.elevation_border_dip = v; }
    }
    g
}

fn get_f32(obj: &Map<String, Value>, key: &str) -> Option<f32> {
    obj.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).map(|v| v as f32)
}

/// Maps a JSON `typography` object onto `TypeScale`.
pub(super) fn map_typography(obj: Option<&Map<String, Value>>) -> TypeScale {
    let ui_fam = obj.and_then(|o| o.get("ui_family")).and_then(Value::as_str).unwrap_or("Segoe UI");
    let rendering = obj.and_then(|o| o.get("rendering")).and_then(Value::as_str).unwrap_or("");
    let font_spec = if ui_fam.eq_ignore_ascii_case("Tahoma") {
        FontSpec::Tahoma
    } else {
        FontSpec::Custom(ui_fam.to_string())
    };
    let mut scale = TypeScale::derive_from(&font_spec, ChromeKind::Modern, BarSurfaceKind::Frosted);
    let Some(t) = obj else {
        return scale;
    };

    let policy = if rendering.contains("gdi") {
        TextRenderPolicy::GdiClassic
    } else if rendering.contains("grayscale") {
        TextRenderPolicy::DirectWriteGrayscale
    } else {
        TextRenderPolicy::DirectWriteClearType
    };
    let body_size = get_f32(t, "body_size_px").or_else(|| get_f32(t, "desktop_body_size_px"));
    let lh_ratio = get_f32(t, "line_height_ratio");

    if let Some(sz) = body_size {
        scale.body.size_dip = sz;
        scale.body_strong.size_dip = sz;
        if let Some(r) = lh_ratio {
            scale.body.line_height_dip = (sz * r).round();
            scale.body_strong.line_height_dip = (sz * r).round();
        }
    }
    if let Some(sz) = get_f32(t, "tooltip_size_px") {
        scale.caption.size_dip = sz;
    }
    if let Some(fam) = t.get("titlebar_family").and_then(Value::as_str) {
        scale.titlebar.family = Cow::Owned(fam.to_string());
    }
    if let Some(sz) = get_f32(t, "title_size_px") {
        scale.titlebar.size_dip = sz;
    }
    if let Some(w) = t.get("title_weight").and_then(Value::as_u64) {
        scale.titlebar.weight = w.min(900) as u16;
    }
    if let Some(fam) = t.get("palette_title_family").and_then(Value::as_str) {
        scale.palette_title.family = Cow::Owned(fam.to_string());
    }
    if let Some(fam) = t.get("mono_family").and_then(Value::as_str) {
        scale.mono.family = Cow::Owned(fam.to_string());
    }
    if let Some(fam) = t.get("icon_font").and_then(Value::as_str) {
        scale.icon.family = Cow::Owned(fam.to_string());
    }
    if let Some(sz) = get_f32(t, "metro_header_px") {
        scale.display.size_dip = sz;
    }
    if let Some(sz) = get_f32(t, "metro_subheader_px") {
        scale.subtitle.size_dip = sz;
    }
    let roles = [
        &mut scale.caption, &mut scale.body, &mut scale.body_strong, &mut scale.subtitle,
        &mut scale.title, &mut scale.title_large, &mut scale.display,
        &mut scale.titlebar, &mut scale.palette_title, &mut scale.mono, &mut scale.icon,
    ];
    for r in roles {
        r.render_policy = policy;
    }
    scale
}

fn parse_easing(val: Option<&Value>, fallback: Easing) -> Easing {
    let Some(v) = val else {
        return fallback;
    };
    if let Some(s) = v.as_str() {
        return match s {
            "step_end" => Easing::StepEnd,
            "linear" => Easing::Linear,
            _ => fallback,
        };
    }
    if let Some(arr) = v.as_array() && arr.len() == 4 {
        let f = |i: usize| arr[i].as_f64().filter(|n| n.is_finite()).map(|n| n as f32);
        if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (f(0), f(1), f(2), f(3)) {
            return Easing::CubicBezier { x1, y1, x2, y2 };
        }
    }
    fallback
}

fn get_u32(obj: &Map<String, Value>, key: &str) -> Option<u32> {
    obj.get(key).and_then(Value::as_u64).map(|v| v.min(u32::MAX as u64) as u32)
}

fn first_duration(obj: &Map<String, Value>) -> Option<u32> {
    if let Some(d) = get_u32(obj, "duration_ms") {
        return Some(d);
    }
    obj.get("durations_ms")?.as_array()?.first()?.as_u64().map(|v| v.min(u32::MAX as u64) as u32)
}

/// Maps a JSON `motion` object onto `MotionPolicy`.
pub(super) fn map_motion(obj: Option<&Map<String, Value>>) -> MotionPolicy {
    let mut m = MotionPolicy::derive_from(ChromeKind::Modern, BarSurfaceKind::Frosted);
    let Some(mo) = obj else {
        return m;
    };
    if let Some(d) = get_u32(mo, "control_state_transition_ms") {
        m.control_state = MotionSpec { duration_ms: d, easing: if d == 0 { Easing::StepEnd } else { Easing::Linear } };
    }
    if let Some(d) = get_u32(mo, "hover_delay_ms") {
        m.hover_delay_ms = d;
    }
    if let Some(d) = get_u32(mo, "enter_duration_ms") {
        m.enter = MotionSpec { duration_ms: d, easing: parse_easing(mo.get("enter_curve"), m.enter.easing) };
    }
    if let Some(d) = get_u32(mo, "exit_duration_ms") {
        m.exit = MotionSpec { duration_ms: d, easing: parse_easing(mo.get("exit_curve"), m.exit.easing) };
    }
    if let Some(d) = get_u32(mo, "fade_duration_ms") {
        m.fade = MotionSpec { duration_ms: d, easing: parse_easing(mo.get("fade_curve"), Easing::Linear) };
    }
    if let Some(sub) = mo.get("direct_in").and_then(Value::as_object) {
        let d = first_duration(sub).unwrap_or(m.enter.duration_ms);
        m.enter = MotionSpec { duration_ms: d, easing: parse_easing(sub.get("bezier"), m.enter.easing) };
    }
    if let Some(sub) = mo.get("point_to_point").and_then(Value::as_object) {
        let d = first_duration(sub).unwrap_or(m.point_to_point.duration_ms);
        m.point_to_point = MotionSpec { duration_ms: d, easing: parse_easing(sub.get("bezier"), m.point_to_point.easing) };
    }
    if let Some(sub) = mo.get("smooth_out").or_else(|| mo.get("direct_out")).and_then(Value::as_object) {
        let d = first_duration(sub).unwrap_or(m.exit.duration_ms);
        m.exit = MotionSpec { duration_ms: d, easing: parse_easing(sub.get("bezier"), m.exit.easing) };
    }
    if let Some(sub) = mo.get("fade_min").and_then(Value::as_object) {
        let d = first_duration(sub).unwrap_or(m.fade.duration_ms);
        m.fade = MotionSpec { duration_ms: d, easing: parse_easing(sub.get("bezier"), Easing::Linear) };
    }
    m
}
