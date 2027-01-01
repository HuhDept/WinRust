//! Role-based typography scale (`TypeScale`), render policies, and font fallback selection.
//!
//! Pure data and derivation logic with no Win32 dependencies.

use std::borrow::Cow;

use super::spec::{BarSurfaceKind, ChromeKind, FontSpec};

const FREE_FALLBACK: &str = "Selawik";

/// Semantic text role in the UI hierarchy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TypographyRole {
    Caption,
    Body,
    BodyStrong,
    Subtitle,
    Title,
    TitleLarge,
    Display,
    Titlebar,
    PaletteTitle,
    Mono,
    Icon,
}

/// Text rasterization policy for a typography style.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TextRenderPolicy {
    /// Pixel-hinted classic rendering (Tahoma / Windows 98 / XP).
    GdiClassic,
    /// Subpixel ClearType for opaque surfaces.
    DirectWriteClearType,
    /// Grayscale antialiasing for translucent/alpha surfaces (never ClearType over alpha).
    DirectWriteGrayscale,
}

/// Resolved typographic attributes for a single UI role (in DIPs at 96 DPI).
#[derive(Clone, PartialEq, Debug)]
pub struct TypeStyle {
    pub family: Cow<'static, str>,
    pub fallback: &'static str,
    pub free_fallback: &'static str,
    pub size_dip: f32,
    pub weight: u16,
    pub line_height_dip: f32,
    pub opsz_pt: Option<f32>,
    pub render_policy: TextRenderPolicy,
}

impl TypeStyle {
    fn new(
        family: Cow<'static, str>, fallback: &'static str, size_dip: f32, weight: u16,
        line_height_dip: f32, opsz_pt: Option<f32>, render_policy: TextRenderPolicy,
    ) -> Self {
        Self { family, fallback, free_fallback: FREE_FALLBACK, size_dip, weight, line_height_dip, opsz_pt, render_policy }
    }
}

/// Complete role-based typography scale derived from a theme's font and chrome capabilities.
#[derive(Clone, PartialEq, Debug)]
pub struct TypeScale {
    pub(super) caption: TypeStyle,
    pub(super) body: TypeStyle,
    pub(super) body_strong: TypeStyle,
    pub(super) subtitle: TypeStyle,
    pub(super) title: TypeStyle,
    pub(super) title_large: TypeStyle,
    pub(super) display: TypeStyle,
    pub(super) titlebar: TypeStyle,
    pub(super) palette_title: TypeStyle,
    pub(super) mono: TypeStyle,
    pub(super) icon: TypeStyle,
}

fn fluent_opsz(size_dip: f32) -> Option<f32> {
    Some((size_dip * 0.75).clamp(8.0, 36.0))
}

fn build_fluent_scale(family: Cow<'static, str>, fallback: &'static str, use_opsz: bool) -> TypeScale {
    let mk = |size: f32, weight: u16, lh: f32| {
        let opsz = if use_opsz { fluent_opsz(size) } else { None };
        TypeStyle::new(family.clone(), fallback, size, weight, lh, opsz, TextRenderPolicy::DirectWriteClearType)
    };
    TypeScale {
        caption: mk(12.0, 400, 16.0),
        body: mk(14.0, 400, 20.0),
        body_strong: mk(14.0, 600, 20.0),
        subtitle: mk(20.0, 600, 28.0),
        title: mk(28.0, 600, 36.0),
        title_large: mk(40.0, 600, 52.0),
        display: mk(68.0, 600, 92.0),
        titlebar: mk(12.0, 400, 16.0),
        palette_title: mk(12.0, 600, 16.0),
        mono: TypeStyle::new(Cow::Borrowed("Consolas"), "Cascadia Mono", 13.0, 400, 18.0, None, TextRenderPolicy::DirectWriteClearType),
        icon: TypeStyle::new(Cow::Borrowed("Segoe Fluent Icons"), "Segoe MDL2 Assets", 16.0, 400, 16.0, None, TextRenderPolicy::DirectWriteClearType),
    }
}

fn build_tahoma_scale() -> TypeScale {
    let mk = |fam: &'static str, fb: &'static str, size: f32, weight: u16, lh: f32| {
        TypeStyle::new(Cow::Borrowed(fam), fb, size, weight, lh, None, TextRenderPolicy::GdiClassic)
    };
    TypeScale {
        caption: mk("Tahoma", "Microsoft Sans Serif", 10.67, 400, 14.0),
        body: mk("Tahoma", "Microsoft Sans Serif", 10.67, 400, 14.0),
        body_strong: mk("Tahoma", "Microsoft Sans Serif", 10.67, 700, 14.0),
        subtitle: mk("Tahoma", "Microsoft Sans Serif", 13.33, 700, 18.0),
        title: mk("Trebuchet MS", "Tahoma", 16.0, 700, 22.0),
        title_large: mk("Trebuchet MS", "Tahoma", 21.33, 700, 28.0),
        display: mk("Trebuchet MS", "Tahoma", 29.33, 700, 36.0),
        titlebar: mk("Trebuchet MS", "Tahoma", 13.33, 700, 18.0),
        palette_title: mk("Verdana", "Tahoma", 10.67, 700, 14.0),
        mono: mk("Consolas", "Courier New", 12.0, 400, 16.0),
        icon: mk("Segoe MDL2 Assets", "Segoe UI Symbol", 12.0, 400, 12.0),
    }
}

fn build_win7_scale() -> TypeScale {
    let mk = |size: f32, weight: u16, lh: f32| {
        TypeStyle::new(Cow::Borrowed("Segoe UI"), "Tahoma", size, weight, lh, None, TextRenderPolicy::DirectWriteClearType)
    };
    TypeScale {
        caption: mk(11.0, 400, 15.0),
        body: mk(12.0, 400, 16.0),
        body_strong: mk(12.0, 600, 16.0),
        subtitle: mk(16.0, 400, 22.0),
        title: mk(20.0, 400, 28.0),
        title_large: mk(28.0, 400, 36.0),
        display: mk(40.0, 300, 52.0),
        titlebar: mk(12.0, 400, 16.0),
        palette_title: mk(11.0, 600, 15.0),
        mono: TypeStyle::new(Cow::Borrowed("Consolas"), "Courier New", 12.0, 400, 16.0, None, TextRenderPolicy::DirectWriteClearType),
        icon: TypeStyle::new(Cow::Borrowed("Segoe MDL2 Assets"), "Segoe UI Symbol", 14.0, 400, 14.0, None, TextRenderPolicy::DirectWriteClearType),
    }
}

fn build_mono_scale() -> TypeScale {
    let mk = |size: f32, weight: u16, lh: f32| {
        TypeStyle::new(Cow::Borrowed("Cascadia Mono"), "Consolas", size, weight, lh, None, TextRenderPolicy::DirectWriteClearType)
    };
    TypeScale {
        caption: mk(11.0, 400, 15.0),
        body: mk(13.0, 400, 18.0),
        body_strong: mk(13.0, 600, 18.0),
        subtitle: mk(16.0, 600, 22.0),
        title: mk(20.0, 600, 28.0),
        title_large: mk(28.0, 600, 36.0),
        display: mk(40.0, 600, 52.0),
        titlebar: mk(12.0, 600, 16.0),
        palette_title: mk(11.0, 600, 15.0),
        mono: mk(13.0, 400, 18.0),
        icon: TypeStyle::new(Cow::Borrowed("Segoe Fluent Icons"), "Segoe MDL2 Assets", 14.0, 400, 14.0, None, TextRenderPolicy::DirectWriteClearType),
    }
}

impl TypeScale {
    /// Derives a complete role-based `TypeScale` from declarative font and surface capabilities.
    pub fn derive_from(font: &FontSpec, window_chrome: ChromeKind, bar_surface: BarSurfaceKind) -> Self {
        match font {
            FontSpec::Tahoma => build_tahoma_scale(),
            FontSpec::Monospace => build_mono_scale(),
            FontSpec::Inter => build_fluent_scale(Cow::Borrowed("Inter"), "Segoe UI", false),
            FontSpec::Custom(name) => {
                let trimmed = name.trim();
                let fam = if trimmed.is_empty() {
                    Cow::Borrowed("Segoe UI")
                } else {
                    Cow::Owned(trimmed.to_string())
                };
                build_fluent_scale(fam, "Segoe UI", false)
            }
            FontSpec::SystemSans => {
                let win7 = window_chrome == ChromeKind::Win7Gloss
                    || matches!(bar_surface, BarSurfaceKind::Win7Aero | BarSurfaceKind::Win7Dark);
                if win7 {
                    build_win7_scale()
                } else {
                    build_fluent_scale(Cow::Borrowed("Segoe UI Variable"), "Segoe UI", true)
                }
            }
        }
    }

    /// Returns the `TypeStyle` for `role`, forcing `DirectWriteGrayscale` over translucent surfaces.
    pub fn style_for(&self, role: TypographyRole, surface_has_alpha: bool) -> TypeStyle {
        let mut style = match role {
            TypographyRole::Caption => self.caption.clone(),
            TypographyRole::Body => self.body.clone(),
            TypographyRole::BodyStrong => self.body_strong.clone(),
            TypographyRole::Subtitle => self.subtitle.clone(),
            TypographyRole::Title => self.title.clone(),
            TypographyRole::TitleLarge => self.title_large.clone(),
            TypographyRole::Display => self.display.clone(),
            TypographyRole::Titlebar => self.titlebar.clone(),
            TypographyRole::PaletteTitle => self.palette_title.clone(),
            TypographyRole::Mono => self.mono.clone(),
            TypographyRole::Icon => self.icon.clone(),
        };
        if surface_has_alpha && style.render_policy == TextRenderPolicy::DirectWriteClearType {
            style.render_policy = TextRenderPolicy::DirectWriteGrayscale;
        }
        style
    }
}

/// Picks the first installed font family in priority order:
/// `style.family -> style.fallback -> style.free_fallback -> "Segoe UI"`.
pub fn pick_installed_family(style: &TypeStyle, is_installed: impl Fn(&str) -> bool) -> &str {
    if !style.family.is_empty() && is_installed(style.family.as_ref()) {
        return style.family.as_ref();
    }
    if !style.fallback.is_empty() && is_installed(style.fallback) {
        return style.fallback;
    }
    if !style.free_fallback.is_empty() && is_installed(style.free_fallback) {
        return style.free_fallback;
    }
    "Segoe UI"
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ROLES: [TypographyRole; 11] = [
        TypographyRole::Caption,
        TypographyRole::Body,
        TypographyRole::BodyStrong,
        TypographyRole::Subtitle,
        TypographyRole::Title,
        TypographyRole::TitleLarge,
        TypographyRole::Display,
        TypographyRole::Titlebar,
        TypographyRole::PaletteTitle,
        TypographyRole::Mono,
        TypographyRole::Icon,
    ];

    #[test]
    fn alpha_surface_always_downgrades_cleartype_to_grayscale() {
        let scales = [
            TypeScale::derive_from(&FontSpec::SystemSans, ChromeKind::Modern, BarSurfaceKind::Frosted),
            TypeScale::derive_from(&FontSpec::SystemSans, ChromeKind::Win7Gloss, BarSurfaceKind::Win7Aero),
            TypeScale::derive_from(&FontSpec::Inter, ChromeKind::Glass, BarSurfaceKind::LiquidGlass),
            TypeScale::derive_from(&FontSpec::Monospace, ChromeKind::Modern, BarSurfaceKind::Solid),
            TypeScale::derive_from(&FontSpec::Custom("Fira Sans".into()), ChromeKind::Modern, BarSurfaceKind::Frosted),
        ];
        for scale in scales {
            for role in ALL_ROLES {
                let opaque = scale.style_for(role, false);
                assert_eq!(opaque.render_policy, TextRenderPolicy::DirectWriteClearType);
                let alpha = scale.style_for(role, true);
                assert_eq!(alpha.render_policy, TextRenderPolicy::DirectWriteGrayscale);
            }
        }
    }

    #[test]
    fn tahoma_scale_matches_classic_xp_metrics_and_gdi_classic() {
        let scale = TypeScale::derive_from(&FontSpec::Tahoma, ChromeKind::Win98Bevel, BarSurfaceKind::Win98Bevel);
        let body = scale.style_for(TypographyRole::Body, false);
        assert_eq!(body.family, "Tahoma");
        assert!((body.size_dip - 10.67).abs() < 1e-3);
        assert_eq!(body.render_policy, TextRenderPolicy::GdiClassic);

        let tb = scale.style_for(TypographyRole::Titlebar, false);
        assert_eq!(tb.family, "Trebuchet MS");
        assert_eq!(tb.weight, 700);
        assert!((tb.size_dip - 13.33).abs() < 1e-3);
        assert_eq!(tb.render_policy, TextRenderPolicy::GdiClassic);

        let pal = scale.style_for(TypographyRole::PaletteTitle, false);
        assert_eq!(pal.family, "Verdana");
        assert_eq!(pal.weight, 700);
        assert!((pal.size_dip - 10.67).abs() < 1e-3);
    }

    #[test]
    fn fluent_scale_has_clamped_opsz_and_graceful_family_fallback() {
        let scale = TypeScale::derive_from(&FontSpec::SystemSans, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let body = scale.style_for(TypographyRole::Body, false);
        assert_eq!(body.family, "Segoe UI Variable");
        assert_eq!(body.size_dip, 14.0);
        assert_eq!(body.line_height_dip, 20.0);
        assert_eq!(body.opsz_pt, Some(10.5));

        let disp = scale.style_for(TypographyRole::Display, false);
        assert_eq!(disp.size_dip, 68.0);
        assert_eq!(disp.line_height_dip, 92.0);
        assert_eq!(disp.opsz_pt, Some(36.0)); // clamped at 36pt

        for role in ALL_ROLES {
            let st = scale.style_for(role, false);
            if let Some(opsz) = st.opsz_pt {
                assert!((8.0..=36.0).contains(&opsz), "role={role:?} opsz={opsz}");
            }
        }

        assert_eq!(pick_installed_family(&body, |f| f == "Segoe UI Variable"), "Segoe UI Variable");
        assert_eq!(pick_installed_family(&body, |f| f == "Segoe UI"), "Segoe UI");
        assert_eq!(pick_installed_family(&body, |f| f == "Selawik"), "Selawik");
        assert_eq!(pick_installed_family(&body, |_| false), "Segoe UI");
    }

    #[test]
    fn win7_scale_uses_segoe_ui_9pt() {
        let scale = TypeScale::derive_from(&FontSpec::SystemSans, ChromeKind::Win7Gloss, BarSurfaceKind::Win7Aero);
        let body = scale.style_for(TypographyRole::Body, false);
        assert_eq!(body.family, "Segoe UI");
        assert_eq!(body.size_dip, 12.0);
        assert_eq!(body.opsz_pt, None);
    }
}
