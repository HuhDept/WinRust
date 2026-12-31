//! The files waiting on the clipboard to be pasted (#681): a cut file shows a dimmed icon (like Explorer), a copied one a thin
//! accent outline. The set is read again whenever the clipboard changes; the rows ask it while they are drawn, so the cue
//! also comes back after going to another folder and back.
#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use std::collections::HashSet;

pub const NONE: u8 = 0;
pub const COPY: u8 = 1;
pub const CUT: u8 = 2;

/// How much of a cut item's ink remains: the icon and the label fade together, as in Explorer.
pub const CUT_ALPHA: u8 = 115;
pub const CUT_INK: f32 = CUT_ALPHA as f32 / 255.0;
/// Opacity of washing a native label toward its own painted background to leave `CUT_INK` of its text.
pub const CUT_WASH_ALPHA: u8 = 255 - CUT_ALPHA;

thread_local! {
    static CLIP: RefCell<(HashSet<String>, bool)> = RefCell::new((HashSet::new(), false)); // normalised paths, cut?
}

/// A path as it is compared: lower case, one kind of slash, no `\\?\` prefix and no trailing slash.
pub fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    let s = s.strip_prefix("\\\\?\\").unwrap_or(&s);
    if s.len() > 3 { s.trim_end_matches('\\').to_string() } else { s.to_string() }
}

/// NONE, COPY or CUT for a file: is it one of the files on the clipboard?
pub fn state(p: &Path) -> u8 {
    CLIP.with_borrow(|(set, cut)| if set.is_empty() || !set.contains(&key(p)) { NONE } else if *cut { CUT } else { COPY })
}

pub fn any() -> bool { CLIP.with_borrow(|(set, _)| !set.is_empty()) }

/// Text colour for a row or label: a cut item fades into its own background, other items keep their colour.
pub fn ink(fg: u32, bg: u32, clip: u8) -> u32 {
    if clip == CUT { crate::ui::mix(bg, fg, CUT_INK) } else { fg }
}

/// The dominant colour among samples of a painted label. A strict majority keeps glyph pixels and stray
/// pixels outside a themed selection fill from becoming the wash colour (`None` = no confident sample).
pub fn background_mode(samples: &[u32]) -> Option<u32> {
    if samples.is_empty() { return None; }
    let mut freq: Vec<(u32, usize)> = Vec::new();
    for &c in samples {
        let c = c & 0xFF_FFFF;
        if let Some(entry) = freq.iter_mut().find(|(v, _)| *v == c) { entry.1 += 1; }
        else { freq.push((c, 1)); }
    }
    let (color, count) = freq.into_iter().max_by_key(|&(_, n)| n)?; // first seen wins ties
    (count * 2 > samples.len()).then_some(color)
}

/// Starts listening to the clipboard for this window.
pub unsafe fn listen(h: HWND) {
    windows_sys::Win32::System::DataExchange::AddClipboardFormatListener(h);
    refresh();
}

/// The window closes and the program ends. Files it has put on the clipboard stay there, as in Explorer: until now the
/// clipboard only had a pointer to them in this program.
pub unsafe fn leave(h: HWND) {
    windows_sys::Win32::System::DataExchange::RemoveClipboardFormatListener(h);
    let _ = sh::when_free(|| windows::Win32::System::Ole::OleFlushClipboard()); // does nothing if they are someone else's
}

/// Takes the files on the clipboard and repaints the list when the cue changed.
pub unsafe fn refresh() {
    let now = if windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable(15 /* CF_HDROP */) != 0 { sh::clip_get() } else { sh::clip_portable() };
    let (set, cut) = now.map_or((HashSet::new(), false), |(paths, cut)| (paths.iter().map(|p| key(p)).collect(), cut));
    let changed = CLIP.with_borrow_mut(|c| if *c != (set.clone(), cut) { *c = (set, cut); true } else { false });
    if !changed { return; }
    let list = ST.with_borrow(|st| st.list);
    if list.is_null() { return; }
    if desk() { desk_alpha::request_render(list); } else { InvalidateRect(list, ptr::null(), 0); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ignore_case_slashes_prefix_and_trailing_slash() {
        assert_eq!(key(Path::new(r"C:\Users\Bob\A.TXT")), key(Path::new("c:/users/bob/a.txt")));
        assert_eq!(key(Path::new(r"\\?\C:\Dir\")), key(Path::new(r"c:\dir")));
        assert_eq!(key(Path::new(r"C:\")), r"c:\");
        assert_ne!(key(Path::new(r"C:\a")), key(Path::new(r"C:\ab")));
    }

    #[test]
    fn state_follows_the_set_and_the_cut_flag() {
        CLIP.with_borrow_mut(|c| *c = ([key(Path::new(r"C:\x\a.txt"))].into_iter().collect(), true));
        assert_eq!(state(Path::new(r"c:\X\A.txt")), CUT);
        assert_eq!(state(Path::new(r"C:\x\b.txt")), NONE);
        CLIP.with_borrow_mut(|c| c.1 = false);
        assert_eq!(state(Path::new(r"C:\x\a.txt")), COPY);
        CLIP.with_borrow_mut(|c| *c = (HashSet::new(), false));
        assert_eq!(state(Path::new(r"C:\x\a.txt")), NONE);
    }

    #[test]
    fn cut_pending_fades_text_into_the_row_background() {
        let (fg, bg) = (0x00F2_F2F2, 0x002D_3A4A);
        assert_eq!(ink(fg, bg, NONE), fg);
        assert_eq!(ink(fg, bg, COPY), fg);
        let faded = ink(fg, bg, CUT);
        assert_ne!(faded, fg);
        assert_eq!(faded, crate::ui::mix(bg, fg, CUT_INK));
        assert!(faded != bg && faded != fg);
        // a selected row fades against its own (lighter) card, not the bare list background
        assert_ne!(ink(fg, 0x0068_8AB4, CUT), faded);
    }

    #[test]
    fn selected_label_wash_uses_the_actual_painted_highlight_not_the_details_card() {
        // ComCtl32's themed selection has its own highlight background and text, distinct from our details pill.
        let (sel_bg, sel_text, card) = (0x00CC_E8FF, 0x0012_1212, 0x0068_8AB4);
        assert_ne!(ink(sel_text, card, CUT), ink(sel_text, sel_bg, CUT));
        let wash = CUT_WASH_ALPHA as f32 / 255.0;
        // Washing the painted text pixel toward the sampled selection background leaves CUT_INK of the text.
        assert_eq!(crate::ui::mix(sel_text, sel_bg, wash), ink(sel_text, sel_bg, CUT));
        assert_eq!(crate::ui::mix(sel_bg, sel_bg, wash), sel_bg);
        assert_eq!(CUT_ALPHA + CUT_WASH_ALPHA, 255);
    }

    #[test]
    fn background_mode_rejects_glyphs_and_outside_highlight_pixels() {
        // White glyphs on a dark selection fill: furthest-from-pal().text would pick the white glyph, not sel_bg.
        let (sel_bg, glyph, list_bg) = (0x002D_4F7C, 0x00FF_FFFF, 0x002D_3A4A);
        let mut samples = vec![sel_bg; 12];
        samples.extend([glyph, glyph, glyph, list_bg, list_bg]);
        assert_eq!(background_mode(&samples), Some(sel_bg));

        let (light_sel, dark_glyph, white) = (0x00CC_E8FF, 0x0000_0000, 0x00FF_FFFF);
        let mut samples = vec![light_sel; 11];
        samples.extend([dark_glyph, dark_glyph, dark_glyph, white, white]);
        assert_eq!(background_mode(&samples), Some(light_sel));

        // Unselected labels: the bare list background dominates the glyph strokes in both themes.
        let mut light = vec![white; 12];
        light.extend([dark_glyph; 3]);
        assert_eq!(background_mode(&light), Some(white));
        let mut dark = vec![list_bg; 12];
        dark.extend([glyph; 3]);
        assert_eq!(background_mode(&dark), Some(list_bg));

        // Ambiguous or empty samples must never produce a wash colour.
        assert_eq!(background_mode(&[sel_bg, glyph, sel_bg, glyph]), None);
        assert!(background_mode(&[]).is_none());
    }
}
