//! DirectWrite text rendering policy (`GdiClassic`, `DirectWriteClearType`, `DirectWriteGrayscale`)
//! and variable-font optical size (`opsz`) support with silent fallback on older Windows 10 builds.

use std::cell::Cell;

use windows::Win32::Graphics::Direct2D::{
    D2D1_TEXT_ANTIALIAS_MODE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_DEFAULT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_AXIS_TAG_ITALIC, DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE, DWRITE_FONT_AXIS_TAG_WEIGHT,
    DWRITE_FONT_AXIS_VALUE, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_PIXEL_GEOMETRY_FLAT,
    DWRITE_RENDERING_MODE_GDI_CLASSIC, IDWriteFactory, IDWriteFactory6, IDWriteRenderingParams,
    IDWriteTextFormat,
};
use windows::core::{Interface, PCWSTR, w};

use crate::style::typography::TextRenderPolicy;

thread_local! {
    static POLICY: Cell<Option<TextRenderPolicy>> = const { Cell::new(None) };
}

/// RAII guard that temporarily overrides the thread-local DirectWrite `TextRenderPolicy`.
pub struct RenderPolicyGuard(Option<TextRenderPolicy>);

impl Drop for RenderPolicyGuard {
    fn drop(&mut self) {
        POLICY.set(self.0);
    }
}

/// Overrides the DirectWrite `TextRenderPolicy` on the current thread until the guard is dropped.
/// Passing `None` restores default behavior (ClearType on opaque, Grayscale on premultiplied alpha).
pub fn render_policy_scope(policy: Option<TextRenderPolicy>) -> RenderPolicyGuard {
    RenderPolicyGuard(POLICY.replace(policy))
}

pub(super) fn active_policy() -> Option<TextRenderPolicy> {
    POLICY.get()
}

/// Returns `true` for any translucent surface (`alpha < 1.0`, e.g. Aero Glass / Acrylic) that
/// must force grayscale text antialiasing instead of ClearType RGB subpixel blending.
#[inline]
pub const fn translucent_surface_has_alpha(surface_alpha: f32) -> bool {
    surface_alpha < 1.0
}

/// Computes the effective `TextRenderPolicy`, guaranteeing ClearType is never used over alpha.
pub fn effective_policy(policy: Option<TextRenderPolicy>, surface_has_alpha: bool) -> TextRenderPolicy {
    let base = policy.unwrap_or(if surface_has_alpha {
        TextRenderPolicy::DirectWriteGrayscale
    } else {
        TextRenderPolicy::DirectWriteClearType
    });
    if surface_has_alpha && base == TextRenderPolicy::DirectWriteClearType {
        TextRenderPolicy::DirectWriteGrayscale
    } else {
        base
    }
}

/// Returns the clamped variable-font `opsz` value in points for `Segoe UI Variable` faces.
pub fn opsz_for_variable_face(face: &str, px: i32) -> Option<f32> {
    if face.eq_ignore_ascii_case("Segoe UI Variable")
        || face.eq_ignore_ascii_case("Segoe UI Variable Text")
        || face.eq_ignore_ascii_case("Segoe UI Variable Display")
        || face.eq_ignore_ascii_case("Segoe UI Variable Small")
    {
        Some(((px.max(1) as f32) * 0.75).clamp(8.0, 36.0))
    } else {
        None
    }
}

/// Creates a custom `IDWriteRenderingParams` configured for `DWRITE_RENDERING_MODE_GDI_CLASSIC`.
pub(super) unsafe fn create_gdi_classic_params(dw: &IDWriteFactory) -> Option<IDWriteRenderingParams> {
    let (gamma, contrast) = match unsafe { dw.CreateRenderingParams() } {
        Ok(base) => (unsafe { base.GetGamma() }, unsafe { base.GetEnhancedContrast() }),
        Err(_) => (1.8, 0.5),
    };
    unsafe {
        dw.CreateCustomRenderingParams(
            gamma,
            contrast,
            0.0,
            DWRITE_PIXEL_GEOMETRY_FLAT,
            DWRITE_RENDERING_MODE_GDI_CLASSIC,
        )
    }
    .ok()
}

/// Selects the Direct2D text antialias mode compatible with `policy`.
///
/// `DWRITE_RENDERING_MODE_GDI_CLASSIC` in `IDWriteRenderingParams` is incompatible with
/// `D2D1_TEXT_ANTIALIAS_MODE_ALIASED` (Direct2D puts the render target into an error state);
/// `D2D1_TEXT_ANTIALIAS_MODE_DEFAULT` delegates cleanly to the custom `GDI_CLASSIC` params.
pub(super) const fn d2d_antialias_mode(
    policy: TextRenderPolicy,
    has_gdi_params: bool,
) -> D2D1_TEXT_ANTIALIAS_MODE {
    match policy {
        TextRenderPolicy::DirectWriteGrayscale => D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
        TextRenderPolicy::DirectWriteClearType => D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
        TextRenderPolicy::GdiClassic if has_gdi_params => D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
        TextRenderPolicy::GdiClassic => D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    }
}

/// Applies `policy` to a Direct2D DC render target before drawing text.
pub(super) unsafe fn apply_render_policy(
    rt: &ID2D1DCRenderTarget,
    policy: TextRenderPolicy,
    gdi_params: Option<&IDWriteRenderingParams>,
) {
    let mode = d2d_antialias_mode(policy, gdi_params.is_some());
    unsafe {
        rt.SetTextAntialiasMode(mode);
        match policy {
            TextRenderPolicy::GdiClassic => rt.SetTextRenderingParams(gdi_params),
            TextRenderPolicy::DirectWriteGrayscale | TextRenderPolicy::DirectWriteClearType => {
                rt.SetTextRenderingParams(None);
            }
        }
    }
}

/// Creates an `IDWriteTextFormat`, attempting `IDWriteFactory6` with an `opsz` axis value when
/// `opsz_pt` is `Some`, and silently falling back to standard `IDWriteFactory::CreateTextFormat`
/// on Windows 10 builds where `IDWriteFactory6` is unavailable.
pub(super) unsafe fn create_text_format_with_opsz(
    dw: &IDWriteFactory,
    face_w: &[u16],
    weight: i32,
    italic: bool,
    px: f32,
    opsz_pt: Option<f32>,
) -> Option<IDWriteTextFormat> {
    if let Some(opsz) = opsz_pt
        && let Ok(dw6) = dw.cast::<IDWriteFactory6>() {
            let axes = [
                DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                    value: weight.clamp(1, 999) as f32,
                },
                DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG_ITALIC,
                    value: if italic { 1.0 } else { 0.0 },
                },
                DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
                    value: opsz.clamp(8.0, 36.0),
                },
            ];
            if let Ok(fmt3) = unsafe {
                dw6.CreateTextFormat(PCWSTR(face_w.as_ptr()), None, &axes, px, w!(""))
            }
                && let Ok(fmt) = fmt3.cast::<IDWriteTextFormat>() {
                    return Some(fmt);
                }
        }
    let style = if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
    unsafe {
        dw.CreateTextFormat(
            PCWSTR(face_w.as_ptr()),
            None,
            DWRITE_FONT_WEIGHT(weight),
            style,
            DWRITE_FONT_STRETCH_NORMAL,
            px,
            w!(""),
        )
    }
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_policy_never_allows_cleartype_over_alpha() {
        assert_eq!(effective_policy(None, false), TextRenderPolicy::DirectWriteClearType);
        assert_eq!(effective_policy(None, true), TextRenderPolicy::DirectWriteGrayscale);
        assert_eq!(
            effective_policy(Some(TextRenderPolicy::DirectWriteClearType), true),
            TextRenderPolicy::DirectWriteGrayscale
        );
        assert_eq!(
            effective_policy(Some(TextRenderPolicy::DirectWriteGrayscale), false),
            TextRenderPolicy::DirectWriteGrayscale
        );
        assert_eq!(
            effective_policy(Some(TextRenderPolicy::GdiClassic), false),
            TextRenderPolicy::GdiClassic
        );
        // Any translucent Aero Glass / Acrylic surface (alpha < 1.0) forces D2D grayscale AA.
        assert!(translucent_surface_has_alpha(0.65));
        assert!(!translucent_surface_has_alpha(1.0));
        let eff = effective_policy(
            Some(TextRenderPolicy::DirectWriteClearType),
            translucent_surface_has_alpha(0.65),
        );
        assert_eq!(d2d_antialias_mode(eff, false), D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    }

    #[test]
    fn opsz_for_variable_face_clamps_and_ignores_static_fonts() {
        assert_eq!(opsz_for_variable_face("Segoe UI Variable", 14), Some(10.5));
        assert_eq!(opsz_for_variable_face("Segoe UI Variable Display", 68), Some(36.0));
        assert_eq!(opsz_for_variable_face("Segoe UI Variable Text", 8), Some(8.0));
        assert_eq!(opsz_for_variable_face("Segoe UI", 14), None);
        assert_eq!(opsz_for_variable_face("Tahoma", 11), None);
    }

    #[test]
    fn gdi_classic_uses_default_aa_mode_compatible_with_custom_rendering_params() {
        assert_eq!(
            d2d_antialias_mode(TextRenderPolicy::GdiClassic, true),
            D2D1_TEXT_ANTIALIAS_MODE_DEFAULT
        );
        assert_eq!(
            d2d_antialias_mode(TextRenderPolicy::GdiClassic, false),
            D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
        );
        assert_eq!(
            d2d_antialias_mode(TextRenderPolicy::DirectWriteClearType, true),
            D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
        );
        assert_eq!(
            d2d_antialias_mode(TextRenderPolicy::DirectWriteGrayscale, true),
            D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
        );
    }

    #[test]
    fn render_policy_scope_restores_previous_value() {
        assert_eq!(active_policy(), None);
        {
            let _g1 = render_policy_scope(Some(TextRenderPolicy::GdiClassic));
            assert_eq!(active_policy(), Some(TextRenderPolicy::GdiClassic));
            {
                let _g2 = render_policy_scope(Some(TextRenderPolicy::DirectWriteGrayscale));
                assert_eq!(active_policy(), Some(TextRenderPolicy::DirectWriteGrayscale));
            }
            assert_eq!(active_policy(), Some(TextRenderPolicy::GdiClassic));
        }
        assert_eq!(active_policy(), None);
    }
}
