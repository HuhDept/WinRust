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

/// Timer ID used to re-read the clipboard when a clipboard manager transiently holds it open (`CLIPBRD_E_CANT_OPEN`).
pub const RETRY_TIMER: usize = 25;
const MAX_BUSY_RETRIES: u8 = 15;

thread_local! {
    static CLIP: RefCell<(HashSet<String>, bool)> = RefCell::new((HashSet::new(), false)); // normalised paths, cut?
    static BUSY_RETRIES: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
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

pub fn has_cut() -> bool { CLIP.with_borrow(|(set, cut)| *cut && !set.is_empty()) }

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

unsafe fn repaint_list() {
    let list = ST.with_borrow(|st| st.list);
    if list.is_null() { return; }
    if desk() { desk_alpha::request_render(list); } else { InvalidateRect(list, ptr::null(), 0); }
}

/// Applies a clipboard snapshot to `cur`. Returns `(visual_changed, should_retry)`:
/// a transient `Busy` error keeps the existing cut/copy cue intact instead of wiping it.
fn apply_clip_read(cur: &mut (HashSet<String>, bool), read: sh::ClipRead) -> (bool, bool) {
    match read {
        sh::ClipRead::Busy => (false, true),
        sh::ClipRead::Empty => {
            let changed = !cur.0.is_empty() || cur.1;
            if changed { cur.0.clear(); cur.1 = false; }
            (changed, false)
        }
        sh::ClipRead::Files(paths, cut) => {
            let set: HashSet<String> = paths.iter().map(|p| key(p)).collect();
            let changed = cur.0 != set || cur.1 != cut;
            if changed { *cur = (set, cut); }
            (changed, false)
        }
    }
}

/// Starts listening to the clipboard for this window.
pub unsafe fn listen(h: HWND) {
    windows_sys::Win32::System::DataExchange::AddClipboardFormatListener(h);
    refresh(h);
}

/// The window closes and the program ends. Files it has put on the clipboard stay there, as in Explorer: until now the
/// clipboard only had a pointer to them in this program.
pub unsafe fn leave(h: HWND) {
    KillTimer(h, RETRY_TIMER);
    windows_sys::Win32::System::DataExchange::RemoveClipboardFormatListener(h);
    let _ = sh::when_free(|| windows::Win32::System::Ole::OleFlushClipboard()); // does nothing if they are someone else's
}

/// Immediately mirrors a copy/cut initiated by this window so cut dimming appears even while a
/// clipboard manager briefly locks the clipboard during `WM_CLIPBOARDUPDATE`.
pub unsafe fn set_local(paths: &[PathBuf], cut: bool) {
    BUSY_RETRIES.set(0);
    let set: HashSet<String> = paths.iter().map(|p| key(p)).collect();
    let changed = CLIP.with_borrow_mut(|c| {
        if c.0 != set || c.1 != cut { *c = (set, cut); true } else { false }
    });
    if changed { repaint_list(); }
}

/// Clears the visual cue immediately (e.g. after pressing Esc to cancel a pending cut).
pub unsafe fn clear() {
    BUSY_RETRIES.set(0);
    let changed = CLIP.with_borrow_mut(|c| {
        let was = !c.0.is_empty() || c.1;
        c.0.clear();
        c.1 = false;
        was
    });
    if changed { repaint_list(); }
}

/// Takes the files on the clipboard and repaints the list when the cue changed.
/// If another process (such as a clipboard history manager) holds the clipboard open, preserves the
/// current cue and schedules a short retry timer instead of clearing the cut state.
pub unsafe fn refresh(h: HWND) {
    BUSY_RETRIES.set(0);
    refresh_inner(h);
}

pub unsafe fn on_retry_timer(h: HWND) {
    KillTimer(h, RETRY_TIMER);
    refresh_inner(h);
}

unsafe fn refresh_inner(h: HWND) {
    let read = sh::clip_read(3, 15);
    let (changed, retry) = CLIP.with_borrow_mut(|c| apply_clip_read(c, read));
    if retry {
        let tries = BUSY_RETRIES.get();
        if !h.is_null() && tries < MAX_BUSY_RETRIES {
            BUSY_RETRIES.set(tries + 1);
            SetTimer(h, RETRY_TIMER, 120, None);
        }
        return;
    }
    BUSY_RETRIES.set(0);
    if !h.is_null() { KillTimer(h, RETRY_TIMER); }
    if changed { repaint_list(); }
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
    fn busy_clipboard_preserves_existing_cut_cue_and_requests_retry() {
        let mut cur = (HashSet::new(), false);
        let a = PathBuf::from(r"C:\clip\video.mp4");
        assert_eq!(apply_clip_read(&mut cur, sh::ClipRead::Files(vec![a.clone()], true)), (true, false));
        assert!(cur.1 && cur.0.contains(&key(&a)));

        // Transient clipboard lock (e.g. Ditto reading on WM_CLIPBOARDUPDATE) must NOT wipe the cut cue.
        assert_eq!(apply_clip_read(&mut cur, sh::ClipRead::Busy), (false, true));
        assert!(cur.1 && cur.0.contains(&key(&a)), "cut cue must remain intact while clipboard is busy");

        // Same files arriving later produces no redundant repaint.
        assert_eq!(apply_clip_read(&mut cur, sh::ClipRead::Files(vec![a.clone()], true)), (false, false));

        // Genuine empty/non-file clipboard clears the cue cleanly.
        assert_eq!(apply_clip_read(&mut cur, sh::ClipRead::Empty), (true, false));
        assert!(!cur.1 && cur.0.is_empty());
        assert_eq!(apply_clip_read(&mut cur, sh::ClipRead::Empty), (false, false));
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
