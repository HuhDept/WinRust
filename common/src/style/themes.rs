//! Saved look templates (themes.txt), shareable look codes, and bar settings reset.
use super::{
    AutoHide, Corners, Style, ThemeExtra, align_left, bar_opacity, bar_size, broadcast, clear_tray_all,
    colors_text, corners, custom_ui_font, floating, icon_size, parse_colors, read_colors, read_file,
    reset_side, save_colors, set_align_left, set_alttab_per_monitor, set_autohide_mode,
    set_bar_size, set_custom_ui_font, set_floating, set_icon_size, set_start_left,
    start_left, style, tools_style, try_set_align_left, try_set_bar_size, try_set_corners,
    try_set_icon_size, try_set_side, try_set_start_left, try_set_tools_style, windows_looks, write_file,
};

/// Upper bound on encoded share-code payload bytes before base64 decoding (untrusted input guard).
/// Maximum payload length accepted by `Theme::from_share_code` and UI import fields.
pub const MAX_SHARE_CODE_BYTES: usize = 4096;

/// A saved look (a "template"): the style, the user's colours, the bar's opacity, and optional extended
/// attributes in a 5th TAB column. One per line of %ProgramData%\WinRust\themes.txt:
/// `name<TAB>style<TAB>opacity<TAB>bg=RRGGBB;text=RRGGBB;[<TAB>corners=square;font=Inter;...]`.
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub name: String,
    pub style: Style,
    pub colors: [u32; 8],
    pub opacity: u8,
    pub extra: ThemeExtra,
}

impl Default for Theme {
    fn default() -> Self {
        Self { name: String::new(), style: Style::Normal, colors: [u32::MAX; 8], opacity: 100, extra: ThemeExtra::default() }
    }
}

impl Theme {
    pub(super) fn line(&self) -> String {
        let base = format!("{}\t{}\t{}\t{}", self.name.replace(['\t', '\r', '\n'], " "), self.style.name(), self.opacity, colors_text(&self.colors, ";"));
        if self.extra.is_empty() { base } else { format!("{base}\t{}", self.extra.format()) }
    }
    pub(super) fn parse(l: &str) -> Option<Theme> {
        let mut f = l.trim_end_matches('\r').splitn(5, '\t');
        let name = f.next().filter(|n| !n.trim().is_empty())?.to_string();
        let style = Style::parse(f.next()?);
        let opacity = f.next()?.trim().parse::<u8>().ok()?.min(100);
        let colors = parse_colors(f.next().unwrap_or(""));
        let extra = f.next().map(ThemeExtra::parse).unwrap_or_default();
        Some(Theme { name, style, colors, opacity, extra })
    }
    /// What is on screen now (base style, colours, and bar opacity; `extra` stays empty so legacy callers
    /// such as topbar's "My looks" and `windows-looks.txt` keep their exact behaviour).
    pub fn current(name: &str) -> Theme {
        let colors = windows_looks::active().map_or_else(read_colors, |look| look.colors);
        Theme { name: name.into(), style: style(), colors, opacity: bar_opacity(), extra: ThemeExtra::default() }
    }
    /// Full snapshot including shared extended attributes (`corners`, custom UI `font`, `icon_var`,
    /// `explorer_look`, `tools`, and taskbar layout fields). Used by the Theme Builder; per-user
    /// `aurora` and `flat_bar` are populated by `rust-settings`.
    pub fn current_full(name: &str) -> Theme {
        let mut t = Self::current(name);
        let explicit_side = read_file("side.txt")
            .and_then(|s| super::SIDES.into_iter().find(|x| x.name().eq_ignore_ascii_case(s.trim())));
        t.extra = ThemeExtra {
            corners: Some(corners()),
            font: custom_ui_font(),
            aurora: None,
            icon_var: Some(crate::icons::variant()),
            explorer_look: Some(crate::icons::explorer_look()),
            tools: Some(tools_style()),
            side: explicit_side,
            bar_size: Some(bar_size()),
            icon_size: Some(icon_size()),
            align_left: Some(align_left()),
            start_left: Some(start_left()),
            floating: Some(floating()),
            flat_bar: None,
        };
        t
    }
    /// Switches every WinRust window to this look, returning the first I/O error if a write is refused.
    /// Font uses 3 states: `Some("")` clears the custom UI font, `Some(name)` applies it if installed,
    /// and `None` leaves the user's current UI font untouched. When `reset_side_if_none` is true, `extra.side == None`
    /// clears `side.txt` via `reset_side()`. When `atmos_locked` is true, custom colours are not overwritten.
    pub fn try_apply(&self, reset_side_if_none: bool, atmos_locked: bool) -> std::io::Result<()> {
        super::try_set_bar_opacity(self.opacity)?;
        if !atmos_locked {
            save_colors(self.colors)?;
        }
        if let Some(c) = self.extra.corners { try_set_corners(c)?; }
        match self.extra.font.as_deref() {
            Some("") => { set_custom_ui_font("").map_err(std::io::Error::other)?; }
            Some(f) if super::font_family_installed(f) => { set_custom_ui_font(f).map_err(std::io::Error::other)?; }
            Some(_) | None => {}
        }
        if let Some(v) = self.extra.icon_var { crate::icons::try_set_variant(v)?; }
        if let Some(v) = self.extra.explorer_look { crate::icons::try_set_explorer_look(v)?; }
        if let Some(t) = self.extra.tools { try_set_tools_style(t)?; }
        match self.extra.side {
            Some(s) => try_set_side(s)?,
            None if reset_side_if_none => reset_side(),
            None => {}
        }
        if let Some(v) = self.extra.bar_size { try_set_bar_size(v)?; }
        if let Some(v) = self.extra.icon_size { try_set_icon_size(v)?; }
        if let Some(b) = self.extra.align_left { try_set_align_left(b)?; }
        if let Some(b) = self.extra.start_left { try_set_start_left(b)?; }
        if let Some(b) = self.extra.floating { set_floating(b); }
        super::try_set_style(self.style)?;
        Ok(())
    }
    /// Switches every WinRust window to this look, applying only the extended fields that are `Some`.
    pub fn apply(&self) {
        let _ = self.try_apply(false, false);
    }
    /// A single-line code that carries this look, for chat or Discord.
    pub fn share_code(&self) -> String {
        format!("{LOOK_CODE_PREFIX}{}", b64url_encode(self.line().as_bytes()))
    }
    /// Reads a code made by `share_code`; whitespace and text around it (such as backticks) are ignored.
    pub fn from_share_code(code: &str) -> Option<Theme> {
        let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let start = compact.find(LOOK_CODE_PREFIX)? + LOOK_CODE_PREFIX.len();
        let data: String = compact[start..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '/' | '=')).take(MAX_SHARE_CODE_BYTES + 1).collect();
        if data.len() > MAX_SHARE_CODE_BYTES {
            return None;
        }
        let bytes = b64url_decode(&data)?;
        Theme::parse(std::str::from_utf8(&bytes).ok()?)
    }
}

const LOOK_CODE_PREFIX: &str = "WINRUST-LOOK-1:";
const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(super) fn b64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = ((chunk[0] as u32) << 16) | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8) | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(B64URL[((n >> 18) & 63) as usize] as char);
        out.push(B64URL[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64URL[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64URL[(n & 63) as usize] as char);
        }
    }
    out
}

pub(super) fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s.bytes().filter(|&b| b != b'=').collect();
    if bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in bytes {
        acc = ((acc << 6) | val(b)?) & 0x00FF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    if bits > 0 && acc != 0 {
        return None; // leftover bits must be zero padding
    }
    Some(out)
}

/// The saved templates, oldest first.
pub fn themes() -> Vec<Theme> {
    // (a byte order mark, left by an editor or a script, is not a part of the first name)
    read_file("themes.txt").unwrap_or_default().trim_start_matches('\u{FEFF}').lines().filter_map(Theme::parse).collect()
}

pub fn try_save_themes(t: &[Theme]) -> std::io::Result<()> {
    write_file("themes.txt", &t.iter().map(|t| t.line() + "\n").collect::<String>())?;
    if windows_looks::reload() {
        broadcast();
    }
    Ok(())
}

pub fn save_themes(t: &[Theme]) {
    let _ = try_save_themes(t);
}

/// The saved looks as text: one look per line, the same lines `themes.txt` carries — what an export writes and
/// an import reads, so a file of looks travels between machines and stays openable in an editor.
pub fn themes_text(t: &[Theme]) -> String {
    t.iter().map(|t| t.line() + "\n").collect()
}

/// The looks a text carries: every line that parses as one, in order (comments and anything else are left out).
pub fn themes_from_text(text: &str) -> Vec<Theme> {
    text.trim_start_matches('\u{FEFF}').lines().filter_map(Theme::parse).collect()
}

/// Everything the bar settings window sets, back to how a fresh install looks (the saved templates stay).
pub fn reset_all() {
    reset_side();
    set_bar_size(1);
    set_icon_size(60);
    set_autohide_mode(AutoHide::Off);
    set_floating(false);
    set_align_left(!crate::win11()); // as a fresh install on this Windows: left on 10, centered on 11
    clear_tray_all();
    set_start_left(false);
    set_alttab_per_monitor(false);
    let _ = try_set_corners(Corners::Style);
    Theme::default().apply();
}

#[cfg(test)]
mod tests {
    use super::super::{OwnStyle, rgb};
    use super::*;

    /// Simulates the legacy 4-column reader (`splitn(4, '\t')` + `parse_colors`) from older plugins.
    fn legacy_parse(l: &str) -> Option<(String, Style, u8, [u32; 8])> {
        let mut f = l.trim_end_matches('\r').splitn(4, '\t');
        let name = f.next().filter(|n| !n.trim().is_empty())?.to_string();
        let style = Style::parse(f.next()?);
        let opacity = f.next()?.trim().parse::<u8>().ok()?.min(100);
        Some((name, style, opacity, parse_colors(f.next().unwrap_or(""))))
    }

    #[test]
    fn legacy_four_column_format_is_byte_identical_and_forward_compatible() {
        let mut colors = [u32::MAX; 8];
        colors[0] = rgb(16, 24, 32);
        colors[4] = rgb(250, 128, 0);
        let plain = Theme { name: "Plain".into(), style: Style::Dock, colors, opacity: 85, extra: ThemeExtra::default() };
        let line = plain.line();
        assert_eq!(line.matches('\t').count(), 3, "empty extra must not emit a 5th column");
        assert_eq!(Theme::parse(&line), Some(plain.clone()));

        let extended = Theme {
            extra: ThemeExtra {
                corners: Some(Corners::Square),
                font: Some("Inter;Bold=1".into()),
                aurora: Some(false),
                icon_var: Some(2),
                explorer_look: Some(1),
                tools: Some(OwnStyle::Windows),
                side: Some(super::super::Side::Top),
                bar_size: Some(2),
                icon_size: Some(70),
                align_left: Some(true),
                start_left: Some(true),
                floating: Some(true),
                flat_bar: Some(true),
            },
            ..plain
        };
        let ext_line = extended.line();
        assert_eq!(ext_line.matches('\t').count(), 4);
        assert_eq!(Theme::parse(&ext_line), Some(extended.clone()));

        // Guardrail: an older plugin using splitn(4, '\t') + parse_colors reads colors without corruption.
        let (lname, lstyle, lopacity, lcolors) = legacy_parse(&ext_line).unwrap();
        assert_eq!((lname, lstyle, lopacity, lcolors), (extended.name.clone(), extended.style, extended.opacity, extended.colors));

        // Same forward-compatibility check when colors are completely empty.
        let no_colors = Theme { colors: [u32::MAX; 8], ..extended };
        let (_, _, _, empty_legacy_colors) = legacy_parse(&no_colors.line()).unwrap();
        assert_eq!(empty_legacy_colors, [u32::MAX; 8]);
    }

    #[test]
    fn share_code_round_trips_extended_and_rejects_oversized_input() {
        let mut colors = [u32::MAX; 8];
        colors[5] = rgb(240, 240, 245);
        let t = Theme {
            name: "Custom Night".into(),
            style: Style::Lagoon,
            colors,
            opacity: 70,
            extra: ThemeExtra {
                corners: Some(Corners::Round),
                font: Some("Segoe UI".into()),
                aurora: Some(true),
                icon_var: Some(0),
                explorer_look: Some(2),
                tools: Some(OwnStyle::Bar),
                side: Some(super::super::Side::Bottom),
                bar_size: Some(1),
                icon_size: Some(60),
                align_left: Some(false),
                start_left: Some(false),
                floating: Some(false),
                flat_bar: Some(false),
            },
        };
        let code = t.share_code();
        assert_eq!(Theme::from_share_code(&code), Some(t));
        let huge = format!("{LOOK_CODE_PREFIX}{}", "A".repeat(MAX_SHARE_CODE_BYTES + 16));
        assert!(Theme::from_share_code(&huge).is_none());
    }
}

