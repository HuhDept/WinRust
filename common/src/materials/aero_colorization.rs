//! Windows 7 Aero Glass colorization parameters via `dwmapi.dll` ordinal `#127`
//! (`DwmGetColorizationParameters`), with silent fallback to `DwmGetColorizationColor`.

use super::render_passes::{AERO_STATIC_REFLECTION_ANGLE_DEG, AERO_TEXT_GLOW_RADIUS_DIP, AeroPassParams};
use crate::style::color::{AeroBalances, ArgbU32, InterpolationSpace, Rgba8, mix_rgba};
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::{
    Graphics::Dwm::DwmGetColorizationColor,
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};

/// Default Windows 7 Aero sky-blue tint (`#4580C4`) used if DWM queries fail.
const DEFAULT_AERO_COLOR: Rgba8 = Rgba8::opaque(0x45, 0x80, 0xC4);
const DEFAULT_AERO_AFTERGLOW: Rgba8 = Rgba8::opaque(0x64, 0xA4, 0xE6);

/// Undocumented `DWM_COLORIZATION_PARAMS` layout for `dwmapi.dll` ordinal `#127`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RawDwmColorizationParams {
    pub color: u32,
    pub afterglow: u32,
    pub color_balance: u32,
    pub afterglow_balance: u32,
    pub blur_balance: u32,
    pub glass_reflection_intensity: u32,
    pub opaque_blend: i32,
}

type FnDwmGetColorizationParameters =
    unsafe extern "system" fn(*mut RawDwmColorizationParams) -> i32;

fn load_dwm_colorization_params_fn() -> Option<FnDwmGetColorizationParameters> {
    static FN: OnceLock<Option<FnDwmGetColorizationParameters>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let wide: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
        let hmod = LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if hmod.is_null() {
            return None;
        }
        let proc = GetProcAddress(hmod, 127usize as *const u8)?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, FnDwmGetColorizationParameters>(proc))
    })
}

/// Normalized Aero Glass colorization parameters driving active/inactive window tinting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AeroColorizationParams {
    pub color: Rgba8,
    pub afterglow: Rgba8,
    pub color_balance: f32,
    pub afterglow_balance: f32,
    pub blur_balance: f32,
    pub reflection_intensity: f32,
    pub opaque_blend: bool,
}

impl Default for AeroColorizationParams {
    fn default() -> Self {
        Self {
            color: DEFAULT_AERO_COLOR,
            afterglow: DEFAULT_AERO_AFTERGLOW,
            color_balance: 0.45,
            afterglow_balance: 0.15,
            blur_balance: 0.40,
            reflection_intensity: 0.50,
            opaque_blend: false,
        }
    }
}

impl AeroColorizationParams {
    /// Converts raw Windows `DWM_COLORIZATION_PARAMS` (0..=100 integer percentages) into clamped floats.
    pub fn from_raw(raw: &RawDwmColorizationParams) -> Self {
        let pct = |v: u32| (v.min(100) as f32) / 100.0;
        let color = ArgbU32(raw.color).to_rgba8();
        let afterglow = ArgbU32(raw.afterglow).to_rgba8();
        Self {
            color: if color.r == 0 && color.g == 0 && color.b == 0 { DEFAULT_AERO_COLOR } else { color.with_alpha(255) },
            afterglow: if afterglow.r == 0 && afterglow.g == 0 && afterglow.b == 0 { DEFAULT_AERO_AFTERGLOW } else { afterglow.with_alpha(255) },
            color_balance: pct(raw.color_balance),
            afterglow_balance: pct(raw.afterglow_balance),
            blur_balance: pct(raw.blur_balance),
            reflection_intensity: pct(raw.glass_reflection_intensity),
            opaque_blend: raw.opaque_blend != 0,
        }
    }

    /// Builds normalized Aero parameters from the public `DwmGetColorizationColor` fallback.
    pub fn from_argb_fallback(argb: u32, opaque_blend: bool) -> Self {
        let base = ArgbU32(argb).to_rgba8();
        let color = if base.r == 0 && base.g == 0 && base.b == 0 { DEFAULT_AERO_COLOR } else { base.with_alpha(255) };
        let afterglow = mix_rgba(color, Rgba8::opaque(255, 255, 255), 0.25, InterpolationSpace::Srgb);
        Self {
            color,
            afterglow,
            color_balance: if opaque_blend { 0.65 } else { 0.45 },
            afterglow_balance: 0.15,
            blur_balance: if opaque_blend { 0.20 } else { 0.40 },
            reflection_intensity: 0.50,
            opaque_blend,
        }
    }

    /// Reads live colorization via ordinal `#127`, falling back silently to `DwmGetColorizationColor`.
    pub fn read_live() -> Self {
        if let Some(f) = load_dwm_colorization_params_fn() {
            let mut raw = RawDwmColorizationParams {
                color: 0, afterglow: 0, color_balance: 0, afterglow_balance: 0,
                blur_balance: 0, glass_reflection_intensity: 0, opaque_blend: 0,
            };
            if unsafe { f(&mut raw) } == 0 {
                return Self::from_raw(&raw);
            }
        }
        let mut argb: u32 = 0;
        let mut opaque: i32 = 0;
        if unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) } == 0 {
            return Self::from_argb_fallback(argb, opaque != 0);
        }
        Self::default()
    }

    /// Converts into `AeroBalances` for the colour engine (40% inactive color, 60% afterglow, 65% blur cap).
    pub fn to_aero_balances(self) -> AeroBalances {
        AeroBalances {
            color: self.color_balance,
            afterglow: self.afterglow_balance,
            blur: self.blur_balance,
            inactive_color_factor: 0.40,
            inactive_afterglow: (self.afterglow_balance * 0.60).clamp(0.0, 1.0),
            inactive_blur: self.blur_balance.max(0.55).clamp(0.40, 0.65),
        }
    }

    /// Active Aero frame tint: mixes primary color with afterglow and applies a 40%..=65% balance.
    pub fn active_tint(self) -> Rgba8 {
        let strength = self.color_balance.clamp(0.40, 0.65);
        let blended = mix_rgba(self.color, self.afterglow, (self.afterglow_balance * 0.5).clamp(0.0, 0.35), InterpolationSpace::Srgb);
        let alpha = if self.opaque_blend { 255 } else { (strength * 255.0).round() as u8 };
        blended.with_alpha(alpha)
    }

    /// Inactive Aero frame tint: attenuated glass wash (40% of active balance) mixed toward light neutral.
    pub fn inactive_tint(self) -> Rgba8 {
        let washed = mix_rgba(self.color, Rgba8::opaque(220, 228, 238), 0.60, InterpolationSpace::Srgb);
        let alpha = if self.opaque_blend { 255 } else { ((self.color_balance * 0.40).clamp(0.20, 0.45) * 255.0).round() as u8 };
        washed.with_alpha(alpha)
    }

    /// Produces `AeroPassParams` preserving the 54° static diagonal reflection, double 1 px bevel, and 15 DIP glow.
    pub fn to_pass_params(self) -> AeroPassParams {
        let inner_a = (140.0 + self.reflection_intensity.clamp(0.0, 1.0) * 80.0).round().clamp(140.0, 220.0) as u8;
        AeroPassParams {
            static_reflection_angle_deg: AERO_STATIC_REFLECTION_ANGLE_DEG,
            bevel_outer: Rgba8::new(0, 0, 0, 179),
            bevel_inner: Rgba8::new(255, 255, 255, inner_a),
            text_glow_radius_dip: AERO_TEXT_GLOW_RADIUS_DIP,
            ..AeroPassParams::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_dwm_params_parse_and_clamp_balances() {
        let raw = RawDwmColorizationParams {
            color: 0xC4_45_80_C4,
            afterglow: 0xC4_64_A4_E6,
            color_balance: 180,
            afterglow_balance: 40,
            blur_balance: 60,
            glass_reflection_intensity: 250,
            opaque_blend: 0,
        };
        let p = AeroColorizationParams::from_raw(&raw);
        assert_eq!(p.color, Rgba8::opaque(0x45, 0x80, 0xC4));
        assert_eq!(p.afterglow, Rgba8::opaque(0x64, 0xA4, 0xE6));
        assert!((p.color_balance - 1.0).abs() < 1e-6);
        assert!((p.afterglow_balance - 0.40).abs() < 1e-6);
        assert!((p.blur_balance - 0.60).abs() < 1e-6);
        assert!((p.reflection_intensity - 1.0).abs() < 1e-6);
        assert!(!p.opaque_blend);
        assert_eq!(p.to_aero_balances().color, p.color_balance);

        let pass = p.to_pass_params();
        assert!((pass.static_reflection_angle_deg - 54.0).abs() < 1e-5);
        assert!((pass.text_glow_radius_dip - 15.0).abs() < 1e-5);
        assert!(pass.bevel_inner.a >= 140);
    }

    #[test]
    fn fallback_and_inactive_tint_attenuate_cleanly() {
        let p = AeroColorizationParams::from_argb_fallback(0xFF_20_60_A0, false);
        assert_eq!(p.color, Rgba8::opaque(0x20, 0x60, 0xA0));
        assert!(p.active_tint().a > p.inactive_tint().a);

        let opaque = AeroColorizationParams::from_argb_fallback(0x00_00_00_00, true);
        assert_eq!(opaque.color, DEFAULT_AERO_COLOR);
        assert_eq!(opaque.active_tint().a, 255);
        assert_eq!(opaque.inactive_tint().a, 255);
    }
}
