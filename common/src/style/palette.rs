//! Built-in style palettes, custom colour overrides, and colour mixing helpers.
use super::{
    Cached, CardAnchor, OnAccentMode, PaletteSource, broadcast, data_file, own,
    windows_looks, write_file,
};
use std::io;

/// Colours of one style, as COLORREF (0x00BBGGRR) like GDI wants them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pal {
    pub bg: u32,
    pub line: u32,
    pub hover: u32,
    pub active: u32,
    pub accent: u32,
    pub text: u32,
    pub dim: u32,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

/// In the order of `ALL`. Neutral, low-contrast surfaces and one restrained accent (the look of macOS / modern fintech apps).
pub const PALS: [Pal; 21] = [
    // normal: graphite with the Apple system blue
    Pal { bg: rgb(22, 22, 24), line: rgb(46, 46, 50), hover: rgb(36, 36, 40), active: rgb(44, 44, 49), accent: rgb(10, 132, 255), text: rgb(245, 245, 247), dim: rgb(142, 142, 147) },
    // terminal: green on black
    Pal { bg: rgb(8, 11, 9), line: rgb(30, 48, 35), hover: rgb(16, 28, 20), active: rgb(22, 38, 27), accent: rgb(74, 222, 128), text: rgb(204, 232, 212), dim: rgb(98, 132, 108) },
    // dock: midnight ink with indigo
    Pal { bg: rgb(17, 18, 25), line: rgb(40, 42, 56), hover: rgb(29, 31, 42), active: rgb(37, 40, 54), accent: rgb(124, 134, 255), text: rgb(240, 241, 246), dim: rgb(138, 142, 160) },
    // tiling: dark with amber
    Pal { bg: rgb(16, 17, 20), line: rgb(38, 40, 46), hover: rgb(27, 29, 34), active: rgb(35, 37, 43), accent: rgb(245, 182, 82), text: rgb(224, 226, 231), dim: rgb(120, 125, 138) },
    // white road: warm ivory with gold
    Pal { bg: rgb(247, 245, 240), line: rgb(226, 220, 207), hover: rgb(238, 233, 222), active: rgb(232, 225, 210), accent: rgb(176, 134, 52), text: rgb(28, 26, 22), dim: rgb(124, 117, 104) },
    // ruby: deep garnet surfaces, a bright ruby accent, warm rose-white text
    Pal { bg: rgb(26, 7, 13), line: rgb(72, 22, 36), hover: rgb(46, 13, 24), active: rgb(60, 17, 31), accent: rgb(232, 52, 84), text: rgb(252, 238, 241), dim: rgb(178, 126, 139) },
    // win98: button-face grey, navy title colour
    Pal { bg: rgb(192, 192, 192), line: rgb(128, 128, 128), hover: rgb(212, 208, 200), active: rgb(160, 160, 160), accent: rgb(0, 0, 128), text: rgb(0, 0, 0), dim: rgb(64, 64, 64) },
    // win7: Aero glass blue
    Pal { bg: rgb(38, 62, 92), line: rgb(92, 122, 158), hover: rgb(58, 90, 128), active: rgb(78, 115, 158), accent: rgb(112, 200, 255), text: rgb(255, 255, 255), dim: rgb(184, 201, 222) },
    // win7-dark: sleek charcoal surfaces with a cool blue accent (the dark look #1422 was merged with)
    Pal { bg: rgb(18, 20, 26), line: rgb(46, 51, 63), hover: rgb(33, 37, 47), active: rgb(45, 51, 65), accent: rgb(88, 156, 255), text: rgb(243, 245, 249), dim: rgb(150, 158, 174) },
    // Windows 11 light: neutral surfaces, subtle borders, and the system blue accent
    Pal { bg: rgb(243, 243, 243), line: rgb(229, 229, 229), hover: rgb(234, 234, 234), active: rgb(214, 214, 214), accent: rgb(0, 103, 192), text: rgb(26, 26, 26), dim: rgb(97, 97, 97) },
    // Windows 11 dark: charcoal surfaces and the brighter dark-mode system accent
    Pal { bg: rgb(32, 32, 32), line: rgb(59, 59, 59), hover: rgb(42, 42, 42), active: rgb(51, 51, 51), accent: rgb(96, 205, 255), text: rgb(255, 255, 255), dim: rgb(157, 157, 157) },
    // macos: dark vibrancy. Window graphite, separator grey, the system blue, label white and secondary label grey
    Pal { bg: rgb(30, 30, 32), line: rgb(62, 62, 66), hover: rgb(50, 50, 54), active: rgb(64, 64, 68), accent: rgb(10, 132, 255), text: rgb(242, 242, 247), dim: rgb(152, 152, 158) },
    // sakura: blush paper, raspberry accent, plum-brown text
    Pal { bg: rgb(253, 240, 245), line: rgb(243, 205, 220), hover: rgb(249, 226, 236), active: rgb(244, 212, 226), accent: rgb(214, 51, 121), text: rgb(58, 24, 40), dim: rgb(142, 92, 112) },
    // lagoon: deep sea green, a bright turquoise accent, foam-white text
    Pal { bg: rgb(6, 30, 34), line: rgb(24, 74, 80), hover: rgb(12, 48, 54), active: rgb(18, 62, 69), accent: rgb(45, 212, 191), text: rgb(226, 250, 247), dim: rgb(128, 176, 178) },
    // caelestia: used until the wallpaper's colours are ready
    Pal { bg: rgb(19, 19, 24), line: rgb(70, 70, 80), hover: rgb(31, 31, 37), active: rgb(42, 41, 48), accent: rgb(190, 194, 255), text: rgb(229, 225, 233), dim: rgb(199, 197, 208) },
    // winxp-classic: Luna Blue window surfaces (bar colours projected from ExtendedPalette)
    Pal { bg: rgb(255, 255, 255), line: rgb(127, 157, 185), hover: rgb(242, 201, 119), active: rgb(230, 139, 44), accent: rgb(49, 106, 197), text: rgb(0, 0, 0), dim: rgb(84, 84, 76) },
    // win7-classic: Aero Glass window surfaces (bar and titlebar projected from ExtendedPalette)
    Pal { bg: rgb(255, 255, 255), line: rgb(168, 184, 204), hover: rgb(229, 243, 251), active: rgb(203, 232, 246), accent: rgb(0, 102, 204), text: rgb(0, 0, 0), dim: rgb(109, 109, 109) },
    // win8-classic: Metro flat white windows with dark translucent taskbar
    Pal { bg: rgb(255, 255, 255), line: rgb(180, 180, 180), hover: rgb(229, 243, 251), active: rgb(204, 232, 255), accent: rgb(0, 114, 198), text: rgb(0, 0, 0), dim: rgb(102, 102, 102) },
    // win81-classic: Modern white windows, sky-blue titlebars, dark translucent taskbar
    Pal { bg: rgb(255, 255, 255), line: rgb(66, 126, 188), hover: rgb(229, 243, 251), active: rgb(204, 232, 255), accent: rgb(0, 114, 198), text: rgb(0, 0, 0), dim: rgb(102, 102, 102) },
    // win10-classic: Fluent dark surfaces with classic square corners
    Pal { bg: rgb(0, 0, 0), line: rgb(51, 51, 51), hover: rgb(43, 43, 43), active: rgb(58, 58, 58), accent: rgb(0, 120, 215), text: rgb(255, 255, 255), dim: rgb(153, 153, 153) },
    // win11-classic: Fluent light surfaces with crisp 1.54:1 borders
    Pal { bg: rgb(243, 243, 243), line: rgb(198, 198, 198), hover: rgb(234, 234, 234), active: rgb(214, 214, 214), accent: rgb(0, 103, 192), text: rgb(26, 26, 26), dim: rgb(97, 97, 97) },
];

/// Status colours shared by every style (Apple's dark-mode system green, yellow, red).
pub const GOOD: u32 = rgb(48, 209, 88);
pub const WARN: u32 = rgb(255, 214, 10);
pub const BAD: u32 = rgb(255, 69, 58);

fn intern_pal(resolved: Pal) -> &'static Pal {
    if let Some(p) = PALS.iter().find(|&&p| p == resolved) {
        return p;
    }
    if resolved == MAC_LIGHT {
        return &MAC_LIGHT;
    }
    // one leaked copy per distinct custom palette: a handful at most, and pal() has to hand out a reference
    static CACHE: std::sync::Mutex<Vec<&'static Pal>> = std::sync::Mutex::new(Vec::new());
    let mut v = CACHE.lock().unwrap();
    if let Some(&p) = v.iter().find(|&&p| *p == resolved) {
        return p;
    }
    if v.len() >= 128 { return &PALS[0]; }
    let p: &'static Pal = Box::leak(Box::new(resolved));
    v.push(p);
    p
}

pub fn pal() -> &'static Pal {
    if let Some(t) = super::atmos::current() { return &t.pal; }
    let mut resolved = super::resolved().pal;
    let s = super::style();
    if super::is_win11_style(s)
        && super::custom_colors().is_none_or(|o| o[4] == u32::MAX)
        && let Some(acc) = super::windows_accent::current(s.light()) {
        resolved.accent = acc;
    }
    intern_pal(resolved)
}

/// Taskbar palette (`resolved_bar().pal`), projecting era taskbar tokens (`taskbar_bg`, `taskbar_fg`).
pub fn bar_pal() -> &'static Pal {
    if let Some(t) = super::atmos::current() { return &t.pal; }
    intern_pal(super::resolved_bar().pal)
}

/// The style's palette with the user's colours on top. Lines, hover and pressed colours that were not set follow the
/// background and text colours, so changing just the background still gives a consistent bar.
pub(super) fn custom_pal(base: &Pal, o: [u32; 8]) -> Pal {
    let get = |i: usize, d: u32| if o[i] == u32::MAX { d } else { o[i] };
    let bg = get(0, base.bg);
    let text = get(5, base.text);
    let derive = o[0] != u32::MAX || o[5] != u32::MAX;
    Pal {
        bg,
        line: get(1, if derive { mix(bg, text, 0.12) } else { base.line }),
        hover: get(2, if derive { mix(bg, text, 0.07) } else { base.hover }),
        active: get(3, if derive { mix(bg, text, 0.12) } else { base.active }),
        accent: get(4, base.accent),
        text,
        dim: get(6, if derive { mix(bg, text, 0.55) } else { base.dim }),
    }
}

/// Names of the colours the user can set, in the order of `Pal`'s fields (bg, line, hover, active, accent, text, dim).
/// The macOS style's own settings, from %ProgramData%\WinRust\glass.txt (`name=value` lines, written by the Glass
/// The macOS style's light colours (light glass, dark text).
pub const MAC_LIGHT: Pal = Pal { bg: rgb(236, 238, 242), line: rgb(204, 206, 212), hover: rgb(224, 226, 231), active: rgb(212, 215, 221), accent: rgb(0, 122, 255), text: rgb(28, 28, 30), dim: rgb(98, 100, 108) };

pub const COLOR_NAMES: [&str; 8] = ["bg", "line", "hover", "active", "accent", "text", "dim", "icon"];

static COLORS: Cached<[u32; 8]> = Cached::new("colors.txt", [u32::MAX; 8]); // COLORREF, u32::MAX = the style's own

/// The `colors.txt` mirror read back. Truth is `UserOverrides.custom_colors` (`overrides.txt`); this
/// is only what an older WinRust program, or a saved look applied by one, left behind.
pub(super) fn cached_file_colors() -> [u32; 8] {
    COLORS.get(|t| parse_colors(t.unwrap_or_default()))
}

/// The user's colours as one value: the overrides bag first, then the mirror.
pub(super) fn effective_colors() -> [u32; 8] {
    super::user_overrides().custom_colors.unwrap_or_else(cached_file_colors)
}

/// The colours after setting slot `i` (None = the style's own), None when nothing is left set.
pub(super) fn with_color(cur: Option<[u32; 8]>, i: usize, c: Option<u32>) -> Option<[u32; 8]> {
    let mut next = cur.unwrap_or([u32::MAX; 8]);
    if i >= next.len() { return cur; }
    next[i] = c.unwrap_or(u32::MAX);
    next.iter().any(|&v| v != u32::MAX).then_some(next)
}

/// `bg=RRGGBB` pairs, one per line or separated by `;` (colors.txt and the templates); unknown names and junk are skipped.
pub(super) fn parse_colors(text: &str) -> [u32; 8] {
    let mut o = [u32::MAX; 8];
    for l in text.split(['\n', ';']) {
        if let Some((k, v)) = l.split_once('=')
            && let (Some(i), Ok(v)) = (COLOR_NAMES.iter().position(|n| *n == k.trim()), u32::from_str_radix(v.trim(), 16))
                && v <= 0xFFFFFF { o[i] = rgb((v >> 16) as u8, (v >> 8) as u8, v as u8); }
    }
    o
}

pub(super) fn colors_text(c: &[u32; 8], sep: &str) -> String {
    c.iter().enumerate().filter(|(_, v)| **v != u32::MAX).map(|(i, v)| format!("{}={:02X}{:02X}{:02X}{sep}", COLOR_NAMES[i], v & 255, (v >> 8) & 255, (v >> 16) & 255)).collect()
}

/// The user's colours (one per `COLOR_NAMES`, u32::MAX = not set), None when none is set. Re-read once a second.
pub fn custom_colors() -> Option<[u32; 8]> {
    if let Some(own) = own::active() {
        // colours chosen in Settings were picked for the shared style; wallpaper colours follow WallpaperDynamic
        let dyn_wall = super::overrides_io::effective_palette_source(own, true) == PaletteSource::WallpaperDynamic;
        return dyn_wall.then(super::scheme::colors).filter(|c| c[0] != u32::MAX);
    }
    if let Some(look) = windows_looks::active() {
        return look.colors.iter().any(|&v| v != u32::MAX).then_some(look.colors);
    }
    let mut c = effective_colors();
    if super::overrides_io::effective_palette_source(super::bar_style(), false) == PaletteSource::WallpaperDynamic {
        // colours chosen in Settings win over the wallpaper's
        for (mine, wall) in c.iter_mut().zip(super::scheme::colors()) {
            if *mine == u32::MAX { *mine = wall; }
        }
    }
    c.iter().any(|v| *v != u32::MAX).then_some(c)
}

/// Sets colour `i` (COLORREF; None = back to the style's own) and tells the other WinRust windows to repaint.
/// The colour is one `UserOverrides` field; `colors.txt` follows as a mirror an older program reads.
pub fn try_set_custom_color(i: usize, c: Option<u32>) -> io::Result<()> {
    let cur = effective_colors();
    let next = with_color(Some(cur), i, c);
    super::try_update_overrides(|o| o.custom_colors = next)?;
    windows_looks::clear();
    let _ = mirror_colors(next.unwrap_or([u32::MAX; 8]));
    COLORS.store(next.unwrap_or([u32::MAX; 8]));
    broadcast();
    Ok(())
}

pub fn set_custom_color(i: usize, c: Option<u32>) {
    let _ = try_set_custom_color(i, c);
}

/// Back to the style's own colours and opacity (clears custom overrides instead of stamping `100%`).
pub fn try_reset_custom() -> io::Result<()> {
    save_colors([u32::MAX; 8])?;
    super::overrides_io::clear_custom_color_and_opacity_overrides()?;
    broadcast();
    Ok(())
}

pub fn reset_custom() {
    let _ = try_reset_custom();
}

/// Stores the colours as the one `UserOverrides` field, with `colors.txt` written after it for the
/// programs that still read the mirror.
pub(super) fn save_colors(c: [u32; 8]) -> io::Result<()> {
    let next = c.iter().any(|&v| v != u32::MAX).then_some(c);
    super::try_update_overrides(|o| o.custom_colors = next)?;
    windows_looks::clear();
    let _ = mirror_colors(c);
    COLORS.store(c);
    super::overrides_io::bump_overrides_gen();
    broadcast();
    Ok(())
}

/// The `colors.txt` mirror: written, never read back as truth.
fn mirror_colors(c: [u32; 8]) -> io::Result<()> {
    let text = colors_text(&c, "\n");
    let f = data_file("colors.txt").ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "ProgramData"))?;
    if !text.is_empty() || f.exists() {
        write_file("colors.txt", &text)?;
    }
    Ok(())
}


/// The bar's own icons: the text colour unless the user gave them one. A preset has its own colours, as in `pal`.
pub fn icon_ink() -> u32 {
    custom_colors().filter(|_| super::atmos::current().is_none()).map(|c| c[7]).filter(|&c| c != u32::MAX).unwrap_or(pal().text)
}

/// Taskbar icon ink: custom icon colour if set, otherwise `bar_pal().text`.
pub fn bar_icon_ink() -> u32 {
    custom_colors().filter(|_| super::atmos::current().is_none()).map(|c| c[7]).filter(|&c| c != u32::MAX).unwrap_or(bar_pal().text)
}

/// A raised surface (a card, a tile): pure white on the light style, a step up from the background on the dark ones.
pub fn card() -> u32 {
    if let Some(t) = super::atmos::current() { return t.surface; }
    let r = super::resolved();
    match r.card_anchor {
        CardAnchor::PureWhite => rgb(255, 255, 255),
        CardAnchor::MixBgText => mix(r.pal.bg, r.pal.text, 0.06),
    }
}

/// Text and glyphs drawn on an accent fill.
pub fn on_accent() -> u32 {
    let p = pal();
    if super::is_win11_style(super::style()) {
        return on_win11_accent(p.accent);
    }
    let r = super::resolved();
    match r.on_accent {
        OnAccentMode::AlwaysWhite => rgb(255, 255, 255),
        OnAccentMode::AlwaysBg => p.bg,
        OnAccentMode::Auto => if r.light || dark(p.accent) { rgb(255, 255, 255) } else { p.bg },
    }
}

fn accent_lum(accent: u32) -> u32 {
    let [r, g, b, _] = accent.to_le_bytes().map(u32::from);
    r * 299 + g * 587 + b * 114
}

fn on_win11_accent(accent: u32) -> u32 {
    if accent_lum(accent) < 140_000 { rgb(255, 255, 255) } else { rgb(26, 26, 26) }
}

/// Too dark for dark text on it: only an accent the user picked is.
fn dark(accent: u32) -> bool {
    accent_lum(accent) < 90_000
}

/// `a` moved toward `b` by `t` (0..1), per channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * t.clamp(0.0, 1.0)).round() as u32
    };
    ch(0) | ch(8) << 8 | ch(16) << 16
}

/// The White road background over `r`: faceted ivory triangles, a few of them traced in gold.
/// Does nothing in the other styles. Needs GDI+ started (GdiplusStartup) by the program.
pub(super) fn refresh_colors_if_stale() {
    if COLORS.refresh_if_changed(|t| parse_colors(t.unwrap_or_default())) {
        super::overrides_io::bump_overrides_gen();
    }
}

pub(super) fn invalidate_colors() {
    COLORS.invalidate();
    super::scheme::invalidate();
    super::windows_accent::invalidate();
    super::overrides_io::bump_overrides_gen();
}

#[cfg(test)]
mod tests {
    use super::super::ALL;
    use super::*;

    #[test]
    fn setting_a_colour_keeps_the_other_slots_and_clears_the_field_when_none_is_left() {
        let first = with_color(None, 0, Some(rgb(1, 2, 3))).unwrap();
        assert_eq!(first, [rgb(1, 2, 3), u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX]);
        let second = with_color(Some(first), 4, Some(rgb(250, 128, 0))).unwrap();
        assert_eq!((second[0], second[4]), (rgb(1, 2, 3), rgb(250, 128, 0)));
        let back = with_color(Some(second), 0, None).unwrap();
        assert_eq!(back[0], u32::MAX);
        assert_eq!(with_color(Some(back), 4, None), None); // nothing left: the field goes back to the preset
        assert_eq!(with_color(None, 9, Some(rgb(1, 2, 3))), None); // no such slot
    }

    #[test]
    fn only_a_picked_accent_is_too_dark_for_dark_text() {
        for (style, p) in ALL.iter().zip(&PALS).filter(|(s, _)| !s.light()) {
            assert!(!dark(p.accent), "{}", style.name());
        }
        assert!(dark(rgb(0, 0, 160)) && dark(rgb(120, 20, 40)) && dark(rgb(90, 90, 80)));
        assert!(!dark(rgb(0, 200, 0)) && !dark(rgb(255, 255, 255)));
        assert_eq!(on_win11_accent(rgb(0, 103, 192)), rgb(255, 255, 255));
        assert_eq!(on_win11_accent(rgb(96, 205, 255)), rgb(26, 26, 26));
        assert_eq!(on_win11_accent(rgb(217, 157, 0)), rgb(26, 26, 26));
    }
}
