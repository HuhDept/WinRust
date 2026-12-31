use super::*;

// ---------- background opacity ----------

/// The fence background's own opacity file, next to fences.txt but separate from it: an older build opening
/// fences.txt never sees it, and changing the background never rewrites the fences themselves.
pub(crate) const FENCE_OPACITY_FILE: &str = "fence-opacity.txt";
/// The offered percentages, in menu order (the last one is the solid body).
pub(crate) const FENCE_OPACITY_STEPS: [u8; 5] = [0, 25, 50, 75, 100];
/// The background-opacity submenu: follow the bar (None), then each step. Ids 40..=45 sit clear of the
/// sheet menu's 1..=32.
pub(crate) const FENCE_OPACITY_MENU: [(usize, Option<u8>); 6] = [(40, None), (41, Some(FENCE_OPACITY_STEPS[0])), (42, Some(FENCE_OPACITY_STEPS[1])), (43, Some(FENCE_OPACITY_STEPS[2])), (44, Some(FENCE_OPACITY_STEPS[3])), (45, Some(FENCE_OPACITY_STEPS[4]))];
/// The saved choice, read once and then kept in memory so painting never touches the file: the outer None is
/// "not loaded yet", the inner None is "follow the bar".
static FENCE_OPACITY: Mutex<Option<Option<u8>>> = Mutex::new(None);

pub(crate) fn fence_opacity_file() -> PathBuf { PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("WinRust").join(FENCE_OPACITY_FILE) }

/// Pure: the saved text to a choice. Anything unreadable (a missing, empty or foreign file) is the follow
/// default an install without the setting has always had; a number is clamped into 0..=100.
pub(crate) fn parse_fence_opacity(text: &str) -> Option<u8> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("follow") { return None; }
    text.parse::<i32>().ok().map(|v| v.clamp(0, 100) as u8)
}

/// Pure: a choice to its saved text ("follow" for the bar's own value).
pub(crate) fn format_fence_opacity(v: Option<u8>) -> String { match v { Some(p) => format!("{}\n", p.min(100)), None => "follow\n".into() } }

/// The saved choice in `path`; a file that cannot be read is the follow default.
pub(crate) fn load_fence_opacity_in(path: &Path) -> Option<u8> { fs::read_to_string(path).map(|s| parse_fence_opacity(&s)).unwrap_or(None) }

/// Writes the choice to `path` (its folder is created as needed), atomically like the fences file itself: a
/// sibling temp file renamed over the target, so a crash mid-write cannot leave a truncated choice behind.
/// The error reaches the caller: a choice that could not be saved must not pretend to be in force.
pub(crate) fn save_fence_opacity_in(path: &Path, v: Option<u8>) -> std::io::Result<()> {
    winrust_common::style::write_atomic_bytes(path, format_fence_opacity(v).as_bytes())
}

/// The fence background's saved choice (inner None: follow the bar), loaded from its file on first use and
/// served from memory afterwards, so a paint never does file IO for it.
pub(crate) fn fence_opacity_setting() -> Option<u8> {
    let mut g = FENCE_OPACITY.lock().unwrap_or_else(|e| e.into_inner());
    match *g {
        Some(v) => v,
        None => { let v = load_fence_opacity_in(&fence_opacity_file()); *g = Some(v); v }
    }
}

/// Saves a new choice and only then takes it in force: on a write error the old choice stays in force and the
/// caller says so in the trace.
pub(crate) fn set_fence_opacity(v: Option<u8>) -> std::io::Result<()> {
    let v = v.map(|p| p.min(100));
    save_fence_opacity_in(&fence_opacity_file(), v)?;
    let mut g = FENCE_OPACITY.lock().unwrap_or_else(|e| e.into_inner());
    *g = Some(v);
    Ok(())
}

/// Pure: the opacity a fence paints with: its own choice, or the bar's while it follows the bar.
pub(crate) fn effective_fence_opacity_for(setting: Option<u8>, bar: u8) -> u8 { setting.map_or(bar.min(100), |p| p.min(100)) }

/// Percent to the body's alpha byte, the bar's own conversion.
pub(crate) fn fence_body_alpha(pct: u8) -> u8 { ((pct.min(100) as u32 * 255) / 100) as u8 }

/// A body at zero opacity still must take the mouse: a floor keeps the layered window hit-testable.
pub(crate) fn fence_hit_alpha(body_a: u8) -> u8 { if body_a == 0 { 1 } else { body_a } }

/// A selection on a transparent body would vanish with the body, so it keeps at least this much wash (the drop
/// target and the marquee already keep floors of their own); a solid body keeps its full wash.
pub(crate) fn fence_selection_alpha(body_a: u8) -> u8 { body_a.max(64) }

/// At low opacity the active tab's lighter tint composites to nearly the same pixel as an inactive tab's, so
/// the painter marks the active tab with an accent cue under its label instead of relying on the tint.
pub(crate) fn fence_active_cue(body_a: u8) -> bool { body_a < 128 }

/// Pure: whether the frosted-glass blur behind a see-through fence is on. While following the bar this is the
/// upstream rule unchanged (blur whenever the bar is under 100 %). A fence set to its own value gets no blur at
/// 0 % (fully transparent means the wallpaper itself, not a frosted copy of it) and none at 100 % (nothing shows
/// through to blur); between, it blurs like a translucent bar does.
pub(crate) fn fence_blur_enabled(setting: Option<u8>, bar: u8) -> bool {
    match setting {
        None => bar.min(100) < 100,
        Some(p) => { let p = p.min(100); p > 0 && p < 100 }
    }
}

/// The dimmed alpha of the dragging cues (the picked tab's placeholder and the selection being dragged): a
/// quarter of the body's, but never below this floor, or both vanish on a transparent body.
pub(crate) fn fence_drag_alpha(body_a: u8) -> u8 { (body_a / 4).max(48) }

/// At low opacity the wallpaper, not the body colour, sits behind the text, and the theme's text colour can
/// match it (white on a bright wallpaper, black on a dark one). The painter then puts a halo of the opposite
/// shade behind every glyph (see `text_shadow_pixels`); an opaque body needs none and keeps the crisp look.
pub(crate) fn fence_text_shadow(body_a: u8) -> bool { body_a < 128 }
