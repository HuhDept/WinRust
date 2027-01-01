//! Strongly-typed colour primitives, pixel formats, and sRGB / linear-light alpha compositing.
//!
//! `ArgbU32` (`0xAARRGGBB`) and `ColorRef` (`0x00BBGGRR`) are distinct newtypes with no implicit
//! coercion so GDI/DWM channel order cannot be silently mixed with DIB/D2D/GDI+.
//! `SrgbPremul8` is strictly an output type: un-premultiplying 8-bit channels loses precision.

/// Straight-alpha 8-bit sRGB colour.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    #[inline]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[inline]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Creates an opaque `Rgba8` from a GDI `COLORREF` (`0x00BBGGRR`, matching `style::rgb`).
    #[inline]
    pub const fn from_rgb_u32(colorref: u32) -> Self {
        ColorRef::from_raw(colorref).to_rgba8()
    }

    /// Parses `#RRGGBB`, `RRGGBB`, `#RRGGBBAA`, or `RRGGBBAA` (ASCII hex, trimmed).
    pub fn from_hex_str(s: &str) -> Option<Self> {
        let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
        match hex.len() {
            6 => {
                let v = u32::from_str_radix(hex, 16).ok()?;
                Some(Self::opaque((v >> 16) as u8, (v >> 8) as u8, v as u8))
            }
            8 => {
                let v = u32::from_str_radix(hex, 16).ok()?;
                Some(Self::new((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8))
            }
            _ => None,
        }
    }

    #[inline]
    pub const fn to_colorref(self) -> ColorRef {
        ColorRef::from_rgba_opaque(self)
    }

    #[inline]
    pub const fn to_argb(self) -> ArgbU32 {
        ArgbU32::from_rgba(self)
    }

    #[inline]
    pub const fn to_srgb_premul(self) -> SrgbPremul8 {
        SrgbPremul8::from_rgba(self)
    }

    #[inline]
    pub fn to_linear_premul(self) -> LinearPremulF32 {
        LinearPremulF32::from_straight(self)
    }
}

/// Packed `0xAARRGGBB` pixel for DIB sections, GDI+, and Direct2D/DWM colourisation values.
///
/// Intentionally distinct from `ColorRef` (`0x00BBGGRR`) with no `From` coercion between them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ArgbU32(pub u32);

impl ArgbU32 {
    #[inline]
    pub const fn from_rgba(c: Rgba8) -> Self {
        Self(((c.a as u32) << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32))
    }

    #[inline]
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self::from_rgba(Rgba8::opaque(r, g, b))
    }

    #[inline]
    pub const fn to_rgba8(self) -> Rgba8 {
        Rgba8::new(
            ((self.0 >> 16) & 0xFF) as u8,
            ((self.0 >> 8) & 0xFF) as u8,
            (self.0 & 0xFF) as u8,
            ((self.0 >> 24) & 0xFF) as u8,
        )
    }

    /// Drops alpha and converts `0xAARRGGBB` into GDI `0x00BBGGRR`.
    #[inline]
    pub const fn to_colorref_opaque(self) -> ColorRef {
        let c = self.to_rgba8();
        ColorRef::from_rgb(c.r, c.g, c.b)
    }

    #[inline]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Packed `0x00BBGGRR` colour for Win32 GDI and DWM (`COLORREF`).
///
/// Intentionally distinct from `ArgbU32` (`0xAARRGGBB`) with no `From` coercion between them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ColorRef(pub u32);

impl ColorRef {
    #[inline]
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
    }

    #[inline]
    pub const fn from_rgba_opaque(c: Rgba8) -> Self {
        Self::from_rgb(c.r, c.g, c.b)
    }

    #[inline]
    pub const fn from_raw(v: u32) -> Self {
        Self(v & 0x00FF_FFFF)
    }

    #[inline]
    pub const fn to_rgba8(self) -> Rgba8 {
        Rgba8::opaque(
            (self.0 & 0xFF) as u8,
            ((self.0 >> 8) & 0xFF) as u8,
            ((self.0 >> 16) & 0xFF) as u8,
        )
    }

    #[inline]
    pub const fn to_argb_opaque(self) -> ArgbU32 {
        ArgbU32::from_rgba(self.to_rgba8())
    }

    #[inline]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Exact integer premultiplication in sRGB-encoded 8-bit space: `((c * a + 127) / 255) as u8`.
#[inline]
pub const fn premul_channel(c: u8, a: u8) -> u8 {
    ((c as u16 * a as u16 + 127) / 255) as u8
}

/// Output-only premultiplied 8-bit sRGB colour (`B8G8R8A8_UNORM` / Win11 XAML token blending).
///
/// Un-premultiplying back to `Rgba8` is intentionally prohibited (`From<SrgbPremul8> for Rgba8`
/// must never be implemented) because 8-bit quantization destroys low-alpha colour information.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SrgbPremul8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl SrgbPremul8 {
    #[inline]
    pub const fn from_rgba(c: Rgba8) -> Self {
        Self {
            r: premul_channel(c.r, c.a),
            g: premul_channel(c.g, c.a),
            b: premul_channel(c.b, c.a),
            a: c.a,
        }
    }

    /// Packed premultiplied `0xAARRGGBB` for `UpdateLayeredWindow` / premultiplied DIBs.
    #[inline]
    pub const fn to_argb_premul(self) -> ArgbU32 {
        ArgbU32(((self.a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32))
    }

    /// `SrcOver` compositing in encoded sRGB space over an opaque destination:
    /// `out = self.c + ((dst.c * (255 - self.a) + 127) / 255)`.
    #[inline]
    pub const fn over_opaque(self, dst: Rgba8) -> Rgba8 {
        let inv = 255 - self.a;
        Rgba8::opaque(
            self.r.saturating_add(premul_channel(dst.r, inv)),
            self.g.saturating_add(premul_channel(dst.g, inv)),
            self.b.saturating_add(premul_channel(dst.b, inv)),
        )
    }

    /// Flattens this translucent premultiplied token over an opaque GDI background `ColorRef`.
    #[inline]
    pub const fn flatten_on(self, bg: ColorRef) -> ColorRef {
        self.over_opaque(bg.to_rgba8()).to_colorref()
    }
}

/// Exact IEC 61966-2-1 sRGB 8-bit to linear-light `[0.0, 1.0]` transfer function.
#[inline]
pub fn srgb_u8_to_linear(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Exact IEC 61966-2-1 linear-light `[0.0, 1.0]` to sRGB 8-bit transfer function.
#[inline]
pub fn linear_to_srgb_u8(l: f32) -> u8 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// CPU linear-light premultiplied colour (`f32`) for physically linear gradients, glows, and ramps.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct LinearPremulF32 {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl LinearPremulF32 {
    #[inline]
    pub fn from_straight(c: Rgba8) -> Self {
        let a = c.a as f32 / 255.0;
        Self {
            r: srgb_u8_to_linear(c.r) * a,
            g: srgb_u8_to_linear(c.g) * a,
            b: srgb_u8_to_linear(c.b) * a,
            a,
        }
    }

    /// Porter-Duff `SrcOver` in linear-light premultiplied space.
    #[inline]
    pub fn over(self, dst: Self) -> Self {
        let inv = 1.0 - self.a;
        Self {
            r: self.r + dst.r * inv,
            g: self.g + dst.g * inv,
            b: self.b + dst.b * inv,
            a: self.a + dst.a * inv,
        }
    }

    /// Un-premultiplies in linear `f32` and encodes back to straight sRGB `Rgba8`.
    #[inline]
    pub fn to_rgba8_srgb(self) -> Rgba8 {
        if self.a <= 1e-6 {
            return Rgba8::new(0, 0, 0, 0);
        }
        Rgba8::new(
            linear_to_srgb_u8(self.r / self.a),
            linear_to_srgb_u8(self.g / self.a),
            linear_to_srgb_u8(self.b / self.a),
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }
}

/// Colour space used when interpolating ramps and gradients.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum InterpolationSpace {
    #[default]
    Srgb,
    Linear,
}

/// Colour space used for translucent alpha compositing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CompositeAlphaSpace {
    #[default]
    SrgbPremul,
    LinearPremul,
}
