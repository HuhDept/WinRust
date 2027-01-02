//! Combinatorial theme engine verification matrix (D6):
//! 21 built-in `Style` presets × Light/Dark × HighContrast × EnergySaver × RDP × OS builds
//! `[17763, 18362, 19045, 22000, 22621, 26100, 28000]`.
//!
//! Pure host-testable invariants (no Win32 window creation, no live registry writes,
//! and no English UI string assertions).

use winrust_common::{
    materials::{
        BackdropRequest, OsBackdropAction,
        backdrop_os::{DWMSBT_MAINWINDOW, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW},
        select_os_backdrop,
    },
    style::{
        ALL, ColorRef, ContrastClass, MaterialTier, ResolveContext, SystemThemeContext,
        UserOverrides, check_pair, contrast_ratio, dark_title_bar_attr, effective_tier,
        fallback_accent_palette, remap_accent_for_contrast, resolve_with_ctx, uxtheme_mode,
    },
};

const OS_BUILDS: [u32; 7] = [17763, 18362, 19045, 22000, 22621, 26100, 28000];
const DWMWA_UNDOCUMENTED_1029: u32 = 1029;

fn base_sys_ctx() -> SystemThemeContext {
    SystemThemeContext {
        high_contrast: false,
        sys_hc_colors: None,
        enable_transparency: true,
        battery_saver: false,
        remote_session: false,
        reduced_motion: false,
        dwm_colorization: Some(ColorRef::from_rgb(0, 120, 212)),
        apps_use_light_theme: false,
    }
}

#[test]
fn degradation_precedence_matrix_strictly_orders_hc_battery_rdp_transparency() {
    let base = base_sys_ctx();

    // Level 1: High Contrast overrides everything (unless allow_hc_override = true).
    for battery_saver in [false, true] {
        for remote_session in [false, true] {
            for enable_transparency in [false, true] {
                let hc = SystemThemeContext {
                    high_contrast: true,
                    battery_saver,
                    remote_session,
                    enable_transparency,
                    ..base
                };
                assert_eq!(
                    effective_tier(&hc, Some(MaterialTier::Tier2GpuHw), false, false),
                    MaterialTier::Tier0HighContrast
                );
            }
        }
    }

    // Level 2 & 3: Energy Saver, RDP, or Transparency Off degrade default Tier 2 -> Tier 1.
    for degraded in [
        SystemThemeContext { battery_saver: true, ..base },
        SystemThemeContext { remote_session: true, ..base },
        SystemThemeContext { enable_transparency: false, ..base },
    ] {
        assert_eq!(effective_tier(&degraded, None, false, false), MaterialTier::Tier1OpaqueGdi);
    }

    // Level 4: Normal environment without GPU fault resolves to Tier 2.
    assert_eq!(effective_tier(&base, None, false, false), MaterialTier::Tier2GpuHw);
    // GPU fault forces Tier 1 regardless of requested Tier 2.
    assert_eq!(effective_tier(&base, Some(MaterialTier::Tier2GpuHw), true, false), MaterialTier::Tier1OpaqueGdi);
}

#[test]
fn all_21_presets_across_light_dark_and_builds_meet_wcag_and_remap_invariants() {
    assert_eq!(ALL.len(), 21, "matrix must cover all 21 built-in Style presets");
    let empty = UserOverrides::default();
    let black = ColorRef::from_rgb(0, 0, 0);
    let white = ColorRef::from_rgb(255, 255, 255);

    for style in ALL {
        for light_override in [None, Some(false), Some(true)] {
            let user = UserOverrides { light: light_override, ..Default::default() };
            let r = resolve_with_ctx(style, &empty, &user, ResolveContext::default());
            let ext = &r.extended_palette;

            // WCAG 1.4.3 normal text contrast (>= 4.5:1) on primary client surface.
            assert!(
                check_pair(ext.text_primary, ext.window_client, ContrastClass::TextNormal).is_ok(),
                "{style:?} light={light_override:?} failed WCAG 1.4.3 TextNormal"
            );

            // WCAG 1.4.11 NonTextUi (>= 3.0) and 2.4.13 FocusAppearance (>= 3.0 + 2 DIP perimeter).
            assert_eq!(ContrastClass::FocusAppearance.min_perimeter_dip(), Some(2));
            let pal8 = fallback_accent_palette(ext.accent_ramp.base.to_colorref()).tones;
            for class in [
                ContrastClass::TextNormal,
                ContrastClass::NonTextUi,
                ContrastClass::FocusAppearance,
            ] {
                for bg in [ext.window_client.to_colorref(), black, white] {
                    let (chosen, _) = remap_accent_for_contrast(bg, pal8, class);
                    let ratio = contrast_ratio(chosen.to_rgba8(), bg.to_rgba8());
                    assert!(
                        ratio >= class.min_ratio(),
                        "{style:?} class={class:?} bg={bg:?} ratio={ratio}"
                    );
                }
            }
        }
    }
}

#[test]
fn os_build_matrix_checks_dark_titlebar_uxtheme_and_backdrop_contracts() {
    let fallback = ColorRef::from_rgb(0x20, 0x20, 0x20);
    let requests = [
        BackdropRequest::None,
        BackdropRequest::AeroGlass,
        BackdropRequest::Acrylic,
        BackdropRequest::Mica,
        BackdropRequest::MicaAlt,
    ];

    for build in OS_BUILDS {
        // dark_title_bar_attr: 19 for 17763..19041, 20 for >= 19041.
        let expected_attr = if build < 19041 { Some(19) } else { Some(20) };
        assert_eq!(dark_title_bar_attr(build), expected_attr, "dark_title_bar_attr({build})");

        // uxtheme_mode: 1809 uses 0/1 (AllowDarkModeForApp), 1903+ uses 0/2/3 (SetPreferredAppMode).
        if build < 18362 {
            assert_eq!(uxtheme_mode(build, false, false, false), Some(1));
            assert_eq!(uxtheme_mode(build, false, true, false), Some(0));
            assert_eq!(uxtheme_mode(build, true, false, false), Some(0));
        } else {
            assert_eq!(uxtheme_mode(build, false, true, false), Some(2));
            assert_eq!(uxtheme_mode(build, true, false, false), Some(3));
            assert_eq!(uxtheme_mode(build, false, false, true), Some(0));
        }

        // select_os_backdrop across tiers and requests: never emits undocumented DWMWA_1029.
        for req in requests {
            for tier in [
                MaterialTier::Tier0HighContrast,
                MaterialTier::Tier1OpaqueGdi,
                MaterialTier::Tier2GpuHw,
            ] {
                let act = select_os_backdrop(build, req, tier, false, false, fallback);
                if let OsBackdropAction::DwmSystemBackdrop(v) = act {
                    assert_ne!(v, DWMWA_UNDOCUMENTED_1029, "build={build} must never emit DWMWA_1029");
                    assert!(build >= 22621, "DWMWA_SYSTEMBACKDROP_TYPE requires >= 22621 (got {build})");
                    assert!(
                        matches!(v, DWMSBT_MAINWINDOW | DWMSBT_TRANSIENTWINDOW | DWMSBT_TABBEDWINDOW),
                        "unexpected DWMSBT value {v} on build {build}"
                    );
                }
                if req != BackdropRequest::None && tier != MaterialTier::Tier2GpuHw {
                    assert_eq!(act, OsBackdropAction::OpaqueFallback(fallback));
                }
            }
        }
    }
}
