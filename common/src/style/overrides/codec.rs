//! Parse/serialize helpers for Post-E7 domain override sub-structs (`shell.*`, `materials.*`, `explorer.*`, `a11y.*`).

use super::{
    A11yMediaOverrides, ExplorerOverrides, MaterialsOverrides, ShellOverrides,
    explorer::{ExplorerNavKind, ExplorerStatusKind, ExplorerToolbarKind},
    shell::{Flip3dBackend, QuickPanelKind},
};
use crate::style::UserOverrides;
use std::fmt::Write as _;

fn parse_bool(v: &str) -> Option<bool> {
    match v { "1" | "true" => Some(true), "0" | "false" => Some(false), _ => None }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn pct_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn parse_non_empty_str(v: &str) -> Option<String> {
    pct_decode(v).filter(|s| !s.trim().is_empty())
}

/// Parses one `shell.*`, `materials.*`, `explorer.*`, or `a11y.*` key into `o`.
pub(crate) fn parse_domain_key(o: &mut UserOverrides, k: &str, v: &str) {
    if let Some(sub) = k.strip_prefix("shell.") {
        let s = o.shell.get_or_insert_with(ShellOverrides::default);
        match sub {
            "live_tiles_anim" => s.live_tiles_anim = parse_bool(v).or(s.live_tiles_anim),
            "charms_bar_enabled" => s.charms_bar_enabled = parse_bool(v).or(s.charms_bar_enabled),
            "hot_corners_enabled" => s.hot_corners_enabled = parse_bool(v).or(s.hot_corners_enabled),
            "quick_panel_kind" => s.quick_panel_kind = match v {
                "compact" => Some(QuickPanelKind::Compact),
                "expanded" => Some(QuickPanelKind::Expanded),
                "glass" => Some(QuickPanelKind::Glass),
                _ => s.quick_panel_kind,
            },
            "aero_peek_enabled" => s.aero_peek_enabled = parse_bool(v).or(s.aero_peek_enabled),
            "flip3d_enabled" => s.flip3d_enabled = parse_bool(v).or(s.flip3d_enabled),
            "flip3d_backend" => s.flip3d_backend = match v {
                "auto" => Some(Flip3dBackend::Auto),
                "dwm" => Some(Flip3dBackend::DwmCascade25D),
                "wgc" => Some(Flip3dBackend::WgcPerspective3D),
                _ => s.flip3d_backend,
            },
            _ => {}
        }
    } else if let Some(sub) = k.strip_prefix("materials.") {
        let m = o.materials.get_or_insert_with(MaterialsOverrides::default);
        match sub {
            "aero_reflection_parallax" => m.aero_reflection_parallax = parse_bool(v).or(m.aero_reflection_parallax),
            "texture_pack_id" => m.texture_pack_id = parse_non_empty_str(v).or_else(|| m.texture_pack_id.take()),
            "reveal_highlight" => m.reveal_highlight = parse_bool(v).or(m.reveal_highlight),
            "internal_shadows" => m.internal_shadows = parse_bool(v).or(m.internal_shadows),
            _ => {}
        }
    } else if let Some(sub) = k.strip_prefix("explorer.") {
        let e = o.explorer.get_or_insert_with(ExplorerOverrides::default);
        match sub {
            "nav_kind" => e.nav_kind = match v {
                "pane" => Some(ExplorerNavKind::Pane),
                "tabs" => Some(ExplorerNavKind::Tabs),
                "bands" => Some(ExplorerNavKind::Bands),
                _ => e.nav_kind,
            },
            "toolbar_kind" => e.toolbar_kind = match v {
                "classic" => Some(ExplorerToolbarKind::Classic),
                "ribbon" => Some(ExplorerToolbarKind::Ribbon),
                "minimal" => Some(ExplorerToolbarKind::Minimal),
                _ => e.toolbar_kind,
            },
            "status_kind" => e.status_kind = match v {
                "none" => Some(ExplorerStatusKind::None),
                "simple" => Some(ExplorerStatusKind::Simple),
                "detailed" => Some(ExplorerStatusKind::Detailed),
                _ => e.status_kind,
            },
            "taskmgr_classic_graph" => e.taskmgr_classic_graph = parse_bool(v).or(e.taskmgr_classic_graph),
            _ => {}
        }
    } else if let Some(sub) = k.strip_prefix("a11y.") {
        let a = o.a11y_media.get_or_insert_with(A11yMediaOverrides::default);
        match sub {
            "hc_override_system" => a.hc_override_system = parse_bool(v).or(a.hc_override_system),
            "era_sounds_enabled" => a.era_sounds_enabled = parse_bool(v).or(a.era_sounds_enabled),
            "era_sound_pack" => a.era_sound_pack = parse_non_empty_str(v).or_else(|| a.era_sound_pack.take()),
            "era_cursors_enabled" => a.era_cursors_enabled = parse_bool(v).or(a.era_cursors_enabled),
            "era_cursor_pack" => a.era_cursor_pack = parse_non_empty_str(v).or_else(|| a.era_cursor_pack.take()),
            "era_cursors_apply_system" => a.era_cursors_apply_system = parse_bool(v).or(a.era_cursors_apply_system),
            "motion_instant" => a.motion_instant = parse_bool(v).or(a.motion_instant),
            "conscious_scrollbars" => a.conscious_scrollbars = parse_bool(v).or(a.conscious_scrollbars),
            _ => {}
        }
    }
}

/// Drops empty `Some(Default)` domain sub-structs back to `None`.
pub(crate) fn normalize_domains(o: &mut UserOverrides) {
    if o.shell.as_ref().is_some_and(ShellOverrides::is_empty) { o.shell = None; }
    if o.materials.as_ref().is_some_and(MaterialsOverrides::is_empty) { o.materials = None; }
    if o.explorer.as_ref().is_some_and(ExplorerOverrides::is_empty) { o.explorer = None; }
    if o.a11y_media.as_ref().is_some_and(A11yMediaOverrides::is_empty) { o.a11y_media = None; }
}

/// Appends canonical `shell.*`, `materials.*`, `explorer.*`, and `a11y.*` lines to `out`.
pub(crate) fn serialize_domains(o: &UserOverrides, out: &mut String) {
    let kv = |s: &mut String, k: &str, v: &str| { let _ = writeln!(s, "{k}={v}"); };
    let kb = |s: &mut String, k: &str, v: Option<bool>| if let Some(b) = v { kv(s, k, if b { "1" } else { "0" }); };
    if let Some(sh) = &o.shell {
        kb(out, "shell.live_tiles_anim", sh.live_tiles_anim);
        kb(out, "shell.charms_bar_enabled", sh.charms_bar_enabled);
        kb(out, "shell.hot_corners_enabled", sh.hot_corners_enabled);
        if let Some(v) = sh.quick_panel_kind {
            kv(out, "shell.quick_panel_kind", match v {
                QuickPanelKind::Compact => "compact",
                QuickPanelKind::Expanded => "expanded",
                QuickPanelKind::Glass => "glass",
            });
        }
        kb(out, "shell.aero_peek_enabled", sh.aero_peek_enabled);
        kb(out, "shell.flip3d_enabled", sh.flip3d_enabled);
        if let Some(v) = sh.flip3d_backend {
            kv(out, "shell.flip3d_backend", match v {
                Flip3dBackend::Auto => "auto",
                Flip3dBackend::DwmCascade25D => "dwm",
                Flip3dBackend::WgcPerspective3D => "wgc",
            });
        }
    }
    if let Some(m) = &o.materials {
        kb(out, "materials.aero_reflection_parallax", m.aero_reflection_parallax);
        if let Some(id) = m.texture_pack_id.as_deref().filter(|s| !s.trim().is_empty()) {
            kv(out, "materials.texture_pack_id", &pct_encode(id));
        }
        kb(out, "materials.reveal_highlight", m.reveal_highlight);
        kb(out, "materials.internal_shadows", m.internal_shadows);
    }
    if let Some(e) = &o.explorer {
        if let Some(v) = e.nav_kind {
            kv(out, "explorer.nav_kind", match v {
                ExplorerNavKind::Pane => "pane",
                ExplorerNavKind::Tabs => "tabs",
                ExplorerNavKind::Bands => "bands",
            });
        }
        if let Some(v) = e.toolbar_kind {
            kv(out, "explorer.toolbar_kind", match v {
                ExplorerToolbarKind::Classic => "classic",
                ExplorerToolbarKind::Ribbon => "ribbon",
                ExplorerToolbarKind::Minimal => "minimal",
            });
        }
        if let Some(v) = e.status_kind {
            kv(out, "explorer.status_kind", match v {
                ExplorerStatusKind::None => "none",
                ExplorerStatusKind::Simple => "simple",
                ExplorerStatusKind::Detailed => "detailed",
            });
        }
        kb(out, "explorer.taskmgr_classic_graph", e.taskmgr_classic_graph);
    }
    if let Some(a) = &o.a11y_media {
        kb(out, "a11y.hc_override_system", a.hc_override_system);
        kb(out, "a11y.era_sounds_enabled", a.era_sounds_enabled);
        if let Some(id) = a.era_sound_pack.as_deref().filter(|s| !s.trim().is_empty()) {
            kv(out, "a11y.era_sound_pack", &pct_encode(id));
        }
        kb(out, "a11y.era_cursors_enabled", a.era_cursors_enabled);
        if let Some(id) = a.era_cursor_pack.as_deref().filter(|s| !s.trim().is_empty()) {
            kv(out, "a11y.era_cursor_pack", &pct_encode(id));
        }
        kb(out, "a11y.era_cursors_apply_system", a.era_cursors_apply_system);
        kb(out, "a11y.motion_instant", a.motion_instant);
        kb(out, "a11y.conscious_scrollbars", a.conscious_scrollbars);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::overrides_codec::{parse_overrides, serialize_overrides};

    #[test]
    fn domain_overrides_round_trip_every_field_and_ignore_invalid_values() {
        let full = UserOverrides {
            shell: Some(ShellOverrides {
                live_tiles_anim: Some(true),
                charms_bar_enabled: Some(true),
                hot_corners_enabled: Some(false),
                quick_panel_kind: Some(QuickPanelKind::Glass),
                aero_peek_enabled: Some(true),
                flip3d_enabled: Some(true),
                flip3d_backend: Some(Flip3dBackend::WgcPerspective3D),
            }),
            materials: Some(MaterialsOverrides {
                aero_reflection_parallax: Some(true),
                texture_pack_id: Some("luna-blue v1=ok".into()),
                reveal_highlight: Some(false),
                internal_shadows: Some(true),
            }),
            explorer: Some(ExplorerOverrides {
                nav_kind: Some(ExplorerNavKind::Bands),
                toolbar_kind: Some(ExplorerToolbarKind::Ribbon),
                status_kind: Some(ExplorerStatusKind::Detailed),
                taskmgr_classic_graph: Some(true),
            }),
            a11y_media: Some(A11yMediaOverrides {
                hc_override_system: Some(true),
                era_sounds_enabled: Some(true),
                era_sound_pack: Some("win7 classic".into()),
                era_cursors_enabled: Some(true),
                era_cursor_pack: Some("aero_glass".into()),
                era_cursors_apply_system: Some(false),
                motion_instant: Some(true),
                conscious_scrollbars: Some(true),
            }),
            ..UserOverrides::default()
        };
        let text = serialize_overrides(&full);
        assert_eq!(parse_overrides(&text), full);

        let bad = "shell.unknown=1\nshell.quick_panel_kind=invalid\nmaterials.texture_pack_id=   \na11y.motion_instant=maybe\n";
        let parsed = parse_overrides(bad);
        assert_eq!(parsed, UserOverrides::default());
        assert!(parsed.is_empty());
    }
}
