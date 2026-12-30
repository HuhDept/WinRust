//! Persistence (`overrides.txt`), lazy legacy migration, and cached theme resolution.
use super::{
    CornerMode, FontSpec, PaletteSource, ResolveContext, ResolvedTheme, Style, UserOverrides,
    bar_style,
    cache::{now_ms, stale},
    data_dir,
    fonts::parse_font_substitute,
    mac_light,
    overrides_codec::parse_side_strict,
    own,
    palette::cached_file_colors,
    preset_for, project_bar_palette, resolve_with_ctx, scheme,
    storage::{read_file_in, write_file_in},
    style, style_generation, switch_preset_overrides,
    sys_ctx::{system_theme_context, system_theme_generation},
    windows_looks,
};
pub use super::overrides_codec::{parse_overrides, serialize_overrides};
use std::{
    io,
    path::Path,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering::{Acquire, Relaxed, Release}},
    },
};

const FILE: &str = "overrides.txt";

/// Snapshot of legacy `.txt` files read once when `overrides.txt` does not exist yet.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct LegacySnapshot {
    pub corners: Option<String>,
    pub side: Option<String>,
    pub align_left: Option<String>,
    pub start_left: Option<String>,
    pub floating: Option<String>,
    pub bar_opacity: Option<String>,
    pub ui_font: Option<String>,
}

/// Pure non-destructive migration from legacy `.txt` files into `UserOverrides`.
pub fn migrate_from_legacy(snap: &LegacySnapshot) -> UserOverrides {
    let flag = |s: &Option<String>| s.as_deref().map(|t| t.trim() == "1");
    UserOverrides {
        corners: snap.corners.as_deref().and_then(|s| match s.trim() {
            "round" => Some(CornerMode::Round),
            "square" => Some(CornerMode::Square),
            _ => None,
        }),
        side: snap.side.as_deref().and_then(parse_side_strict),
        align_left: flag(&snap.align_left),
        start_left: flag(&snap.start_left),
        floating: flag(&snap.floating),
        bar_opacity: snap.bar_opacity.as_deref().and_then(|s| s.trim().parse::<u8>().ok()).map(|v| v.min(100)),
        font: snap.ui_font.as_deref().and_then(parse_font_substitute).map(|s| FontSpec::Custom(s.to_string())),
        ..Default::default()
    }
}

fn load_in(dir: Option<&Path>) -> UserOverrides {
    if let Some(text) = read_file_in(dir, FILE) {
        return parse_overrides(&text);
    }
    let snap = LegacySnapshot {
        corners: read_file_in(dir, "corners.txt"),
        side: read_file_in(dir, "side.txt"),
        align_left: read_file_in(dir, "align-left.txt"),
        start_left: read_file_in(dir, "start-left.txt"),
        floating: read_file_in(dir, "floating.txt"),
        bar_opacity: read_file_in(dir, "bar-opacity.txt"),
        ui_font: read_file_in(dir, "ui-font.txt"),
    };
    migrate_from_legacy(&snap)
}

static CACHE: LazyLock<Mutex<UserOverrides>> = LazyLock::new(|| Mutex::new(UserOverrides::default()));
static AT: AtomicU64 = AtomicU64::new(0);
static OVERRIDES_GEN: AtomicU64 = AtomicU64::new(1);

pub(super) fn bump_overrides_gen() {
    OVERRIDES_GEN.fetch_add(1, Release);
}

/// Returns the cached `UserOverrides`, lazily migrating from legacy `.txt` files when `overrides.txt` is absent.
pub fn user_overrides() -> UserOverrides {
    if stale(AT.load(Relaxed)) {
        let fresh = load_in(data_dir().as_deref());
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *slot != fresh;
        *slot = fresh;
        AT.store(now_ms().max(1), Relaxed);
        if changed {
            bump_overrides_gen();
        }
        return slot.clone();
    }
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(super) fn invalidate_overrides() {
    AT.store(0, Relaxed);
    bump_overrides_gen();
}

fn save_in(dir: Option<&Path>, next: &UserOverrides) -> io::Result<()> {
    write_file_in(dir, FILE, &serialize_overrides(next))
}

/// Atomically updates `overrides.txt` in-place via `f` and refreshes the in-process cache.
pub fn try_update_overrides<F: FnOnce(&mut UserOverrides)>(f: F) -> io::Result<()> {
    let dir = data_dir();
    let mut next = load_in(dir.as_deref());
    f(&mut next);
    save_in(dir.as_deref(), &next)?;
    {
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *slot = next;
    }
    AT.store(now_ms().max(1), Relaxed);
    bump_overrides_gen();
    Ok(())
}

fn clear_legacy_mirrors(dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    for name in ["colors.txt", "corners.txt", "side.txt", "bar-opacity.txt"] {
        if dir.join(name).exists() { let _ = write_file_in(Some(dir), name, ""); }
    }
    for name in ["align-left.txt", "start-left.txt", "floating.txt", "ui-font.txt"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    super::invalidate_colors();
    super::invalidate_corners();
    super::invalidate_bar();
    super::invalidate_fonts();
}

/// Resets all property overrides back to the active preset while preserving `keep_overrides_on_preset_switch`.
pub fn try_reset_overrides_to_preset() -> io::Result<()> {
    let dir = data_dir();
    let cur = load_in(dir.as_deref());
    let next = UserOverrides { keep_overrides_on_preset_switch: cur.keep_overrides_on_preset_switch, ..Default::default() };
    save_in(dir.as_deref(), &next)?;
    clear_legacy_mirrors(dir.as_deref());
    {
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *slot = next;
    }
    AT.store(now_ms().max(1), Relaxed);
    bump_overrides_gen();
    Ok(())
}

pub(super) fn on_preset_switch() -> io::Result<()> {
    let dir = data_dir();
    let cur = load_in(dir.as_deref());
    let next = switch_preset_overrides(&cur);
    if !cur.keep_overrides_on_preset_switch {
        save_in(dir.as_deref(), &next)?;
        clear_legacy_mirrors(dir.as_deref());
    }
    {
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *slot = next;
    }
    AT.store(now_ms().max(1), Relaxed);
    bump_overrides_gen();
    Ok(())
}

pub fn keep_overrides_on_preset_switch() -> bool {
    user_overrides().keep_overrides_on_preset_switch
}

pub fn try_set_keep_overrides_on_preset_switch(keep: bool) -> io::Result<()> {
    try_update_overrides(|o| o.keep_overrides_on_preset_switch = keep)
}

pub(super) fn effective_palette_source(s: Style, _is_own: bool) -> PaletteSource {
    user_overrides().palette_source.unwrap_or_else(|| preset_for(s).palette.source)
}

fn resolved_for(s: Style, is_own: bool, is_bar: bool) -> ResolvedTheme {
    let mut saved = UserOverrides::default();
    let mut user = user_overrides();
    let has_wl = !is_own && windows_looks::active().is_some();
    if let Some(look) = (!is_own).then(windows_looks::active).flatten() {
        saved.bar_opacity = Some(look.opacity);
        if look.colors.iter().any(|&v| v != u32::MAX) { saved.custom_colors = Some(look.colors); }
        user.bar_opacity = None;
        user.custom_colors = None;
    } else if !is_own && user.custom_colors.is_none() {
        let c = cached_file_colors();
        if c.iter().any(|&v| v != u32::MAX) { user.custom_colors = Some(c); }
    }
    let src = user.palette_source.or(saved.palette_source).unwrap_or_else(|| preset_for(s).palette.source);
    let adaptive_light = if src == PaletteSource::Adaptive { mac_light() } else { false };
    let wallpaper_light = if src == PaletteSource::WallpaperDynamic { scheme::light() } else { false };
    if src == PaletteSource::WallpaperDynamic && !has_wl {
        let mut merged = user.custom_colors.unwrap_or([u32::MAX; 8]);
        for (mine, wall) in merged.iter_mut().zip(scheme::colors()) {
            if *mine == u32::MAX { *mine = wall; }
        }
        if merged.iter().any(|&v| v != u32::MAX) { user.custom_colors = Some(merged); }
    }
    let sys_ctx = system_theme_context();
    let resolved = resolve_with_ctx(
        s,
        &saved,
        &user,
        ResolveContext {
            win11_default_center: crate::win11(),
            adaptive_light,
            wallpaper_light,
            sys_hc_colors: sys_ctx.sys_hc_colors,
            allow_hc_override: false,
        },
    );
    if is_bar { project_bar_palette(resolved) } else { resolved }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    style_gen: u64,
    overrides_gen: u64,
    sys_ctx_gen: u64,
    own_key: u8,
    style: Style,
}

static APP_RESOLVED: LazyLock<Mutex<Option<(CacheKey, Arc<ResolvedTheme>)>>> = LazyLock::new(|| Mutex::new(None));
static BAR_RESOLVED: LazyLock<Mutex<Option<(CacheKey, Arc<ResolvedTheme>)>>> = LazyLock::new(|| Mutex::new(None));

fn cached_resolved(
    slot: &Mutex<Option<(CacheKey, Arc<ResolvedTheme>)>>,
    s: Style,
    is_own: bool,
    is_bar: bool,
    own_key: u8,
) -> Arc<ResolvedTheme> {
    let key = CacheKey {
        style_gen: style_generation(),
        overrides_gen: OVERRIDES_GEN.load(Acquire),
        sys_ctx_gen: system_theme_generation(),
        own_key,
        style: s,
    };
    {
        let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, arc)) = guard.as_ref() {
            if *k == key {
                return Arc::clone(arc);
            }
        }
    }
    let fresh = Arc::new(resolved_for(s, is_own, is_bar));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some((key, Arc::clone(&fresh)));
    fresh
}

/// Cached `Arc<ResolvedTheme>` for the current program (`style()`, respecting `own::active()`).
pub fn resolved_arc() -> Arc<ResolvedTheme> {
    let own_key = own::own_key();
    cached_resolved(&APP_RESOLVED, style(), own_key != u8::MAX, false, own_key)
}

/// Cached `Arc<ResolvedTheme>` for the shared taskbar (`bar_style()`).
pub fn resolved_bar_arc() -> Arc<ResolvedTheme> {
    cached_resolved(&BAR_RESOLVED, bar_style(), false, true, u8::MAX)
}

/// Fully resolved theme for the current program (`style()`, respecting `own::active()`).
pub fn resolved() -> ResolvedTheme {
    (*resolved_arc()).clone()
}

/// Fully resolved theme for the shared taskbar (`bar_style()`).
pub fn resolved_bar() -> ResolvedTheme {
    (*resolved_bar_arc()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Side;

    #[test]
    fn lazy_migration_reads_legacy_files_without_mutating_disk() {
        let empty = migrate_from_legacy(&LegacySnapshot::default());
        assert_eq!(empty, UserOverrides::default());

        let snap = LegacySnapshot {
            corners: Some(" round \r\n".into()),
            side: Some("Top".into()),
            align_left: Some("0".into()),
            start_left: Some("1".into()),
            floating: Some("1".into()),
            bar_opacity: Some("85".into()),
            ui_font: Some("Fira Code".into()),
        };
        let m = migrate_from_legacy(&snap);
        assert_eq!(m.corners, Some(CornerMode::Round));
        assert_eq!(m.side, Some(Side::Top));
        assert_eq!(m.align_left, Some(false));
        assert_eq!(m.start_left, Some(true));
        assert_eq!(m.floating, Some(true));
        assert_eq!(m.bar_opacity, Some(85));
        assert_eq!(m.font, Some(FontSpec::Custom("Fira Code".into())));

        let dir = std::env::temp_dir().join(format!("winrust-overrides-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("corners.txt"), "round").unwrap();
        std::fs::write(dir.join("side.txt"), "bottom").unwrap();
        std::fs::write(dir.join("align-left.txt"), "0").unwrap();
        let loaded = load_in(Some(&dir));
        assert_eq!(loaded.corners, Some(CornerMode::Round));
        assert_eq!(loaded.side, Some(Side::Bottom));
        assert_eq!(loaded.align_left, Some(false));
        assert!(!dir.join("overrides.txt").exists(), "read must not write overrides.txt");
        assert!(dir.join("corners.txt").exists(), "legacy files must remain untouched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolved_arc_reuses_pointer_and_invalidates_on_generation_bump() {
        let a1 = resolved_arc();
        let a2 = resolved_arc();
        assert!(Arc::ptr_eq(&a1, &a2), "consecutive calls without changes must reuse Arc");

        let b1 = resolved_bar_arc();
        let b2 = resolved_bar_arc();
        assert!(Arc::ptr_eq(&b1, &b2), "consecutive bar calls without changes must reuse Arc");

        invalidate_overrides();
        let a3 = resolved_arc();
        assert!(!Arc::ptr_eq(&a1, &a3), "override invalidation must rebuild Arc");

        super::super::sys_ctx::refresh_system_theme_context();
        let b3 = resolved_bar_arc();
        assert!(!Arc::ptr_eq(&b1, &b3), "system context refresh must rebuild Arc");
    }
}
