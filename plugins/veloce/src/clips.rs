//! Clipboard history with multi-paste (Win+V): the last texts copied, newest first, pinned ones kept; tick several and
//! paste them in one go, in the order they were ticked. The rules follow topbar's Win+V panel (`plugins/topbar/src/
//! hist.rs`): in memory only, a repeat moves up instead of showing twice, "Clear all" keeps the pins, and copies an
//! app marks as private (password managers) are never kept. Text only for now. Pure and tested; the clipboard itself
//! is in `sys`.

use crate::flyout::{Metrics, frame, text};
use crate::layout::Bounds;
use crate::scene::{Action, Align, Font, Item, Paint, Scene, Weight};

/// The most clips kept, pinned ones included.
pub const MAX: usize = 25;
/// The most characters of one copy kept: a huge copy (a log, a file's text) is not history.
pub const MAX_CHARS: usize = 100_000;
/// The most rows the flyout shows at once; the list scrolls with the selection.
pub const ROWS: usize = 8;

const PIN_GLYPH: char = '\u{E718}';
const PINNED_GLYPH: char = '\u{E840}';
const CLOSE_GLYPH: char = '\u{E711}';
const CHECK_GLYPH: char = '\u{E73E}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub text: String,
    pub pinned: bool,
}

/// The history and the clips ticked for a multi-paste (indices into `list`, in the order they were ticked).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clips {
    pub list: Vec<Clip>,
    pub ticked: Vec<usize>,
}

impl Clips {
    /// A new copy goes on top; a repeat moves up keeping its pin. Blank copies are not kept. Ticks are dropped: the
    /// list they pointed into has changed under them.
    pub fn push(&mut self, text: &str) {
        if text.trim().is_empty() || text.chars().count() > MAX_CHARS {
            return;
        }
        let pinned = match self.list.iter().position(|c| c.text == text) {
            Some(i) => self.list.remove(i).pinned,
            None => false,
        };
        self.list.insert(0, Clip { text: text.to_string(), pinned });
        while self.list.len() > MAX {
            match self.list.iter().rposition(|c| !c.pinned) {
                Some(i) => {
                    self.list.remove(i);
                }
                None => self.list.truncate(MAX),
            }
        }
        self.ticked.clear();
    }

    pub fn toggle_pin(&mut self, i: usize) {
        if let Some(c) = self.list.get_mut(i) {
            c.pinned = !c.pinned;
        }
    }

    /// Ticks clip `i` for a multi-paste, or unticks it.
    pub fn toggle_tick(&mut self, i: usize) {
        if i >= self.list.len() {
            return;
        }
        match self.ticked.iter().position(|&t| t == i) {
            Some(p) => {
                self.ticked.remove(p);
            }
            None => self.ticked.push(i),
        }
    }

    /// Removes clip `i`; the ticks after it move up with the list.
    pub fn remove(&mut self, i: usize) {
        if i >= self.list.len() {
            return;
        }
        self.list.remove(i);
        self.ticked.retain(|&t| t != i);
        for t in &mut self.ticked {
            if *t > i {
                *t -= 1;
            }
        }
    }

    /// Removes all but the pinned clips.
    pub fn clear(&mut self) {
        self.list.retain(|c| c.pinned);
        self.ticked.clear();
    }

    /// What a multi-paste pastes: the ticked clips in the order they were ticked, one per line.
    pub fn joined(&self) -> Option<String> {
        let parts: Vec<&str> = self.ticked.iter().filter_map(|&i| self.list.get(i)).map(|c| c.text.as_str()).collect();
        (!parts.is_empty()).then(|| parts.join("\r\n"))
    }
}

/// A clip on one line for its row: runs of whitespace (line breaks, tabs) made single spaces, cut at `max` characters.
pub fn preview(text: &str, max: usize) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max { one } else { one.chars().take(max.saturating_sub(1)).collect::<String>() + "…" }
}

/// The first row shown so that `selected` is in view.
pub fn first_shown(selected: usize, total: usize) -> usize {
    if total <= ROWS { 0 } else { selected.saturating_sub(ROWS - 1).min(total - ROWS) }
}

/// The texts the flyout shows besides the clips.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClipsView {
    pub clips: Clips,
    pub selected: usize,
    pub title: String,
    pub clear_label: String,
    pub empty_label: String,
    /// "Space ticks several, Enter pastes"
    pub hint: String,
    /// "Paste 3 together"
    pub paste_label: String,
}

pub fn clips_scene(v: &ClipsView, m: &Metrics, hover: Option<Action>) -> Scene {
    let s = m.scale;
    let pad = (14.0 * s).round();
    let width = (380.0 * s).round();
    let inner = width - 2.0 * pad;
    let head_h = (30.0 * s).round();
    let row_h = (40.0 * s).round();
    let gap = (4.0 * s).round();
    let r = (m.radius * 0.6).round();
    let small = (m.font_px * 0.9).round();
    let list = &v.clips.list;
    let mut items = Vec::new();
    let mut hits = Vec::new();
    let mut y = pad;

    let hb = Bounds { x: pad, y, w: inner, h: head_h };
    items.push(text(hb, &v.title, m.font_px, Weight::Bold, Align::Start, Paint::Primary));
    if list.iter().any(|c| !c.pinned) {
        let cw = (96.0 * s).round();
        let cb = Bounds { x: hb.right() - cw, w: cw, ..hb };
        if hover == Some(Action::ClearClips) {
            items.push(Item::Fill { bounds: cb, radius: r, paint: Paint::Hover, alpha: 1.0 });
        }
        items.push(text(cb, &v.clear_label, small, Weight::Regular, Align::Center, Paint::Accent));
        hits.push((cb, Action::ClearClips));
    }
    y += head_h + gap;

    if list.is_empty() {
        let b = Bounds { x: pad, y, w: inner, h: row_h * 1.5 };
        items.push(text(b, &v.empty_label, m.font_px, Weight::Regular, Align::Center, Paint::Muted));
        y += b.h;
    }
    let first = first_shown(v.selected, list.len());
    let glyph = |b: Bounds, g: char, paint: Paint| Item::Text {
        bounds: b,
        text: g.to_string(),
        font: Font::Icons,
        size_px: small,
        weight: Weight::Regular,
        align: Align::Center,
        paint,
    };
    for (i, c) in list.iter().enumerate().skip(first).take(ROWS) {
        let b = Bounds { x: pad, y, w: inner, h: row_h };
        let row_hover = matches!(hover, Some(Action::Clip(k) | Action::TickClip(k) | Action::PinClip(k) | Action::RemoveClip(k)) if k == i);
        let bg = if i == v.selected || row_hover { Paint::Active } else { Paint::Hover };
        items.push(Item::Fill { bounds: b, radius: r, paint: bg, alpha: 1.0 });
        // the tick box, with the order the clip is pasted in
        let bw = (22.0 * s).round();
        let tb = Bounds { x: b.x + (9.0 * s).round(), y: b.y + (b.h - bw) / 2.0, w: bw, h: bw };
        match v.clips.ticked.iter().position(|&t| t == i) {
            Some(n) => {
                items.push(Item::Fill { bounds: tb, radius: (5.0 * s).round(), paint: Paint::Accent, alpha: 1.0 });
                items.push(text(tb, &(n + 1).to_string(), small, Weight::Bold, Align::Center, Paint::OnAccent));
            }
            None => {
                let (sb, sr) = crate::scene::inset_stroke(tb, (5.0 * s).round(), m.border_px.max(1.0));
                items.push(Item::Stroke { bounds: sb, radius: sr, paint: Paint::Muted, width: m.border_px.max(1.0) });
                if hover == Some(Action::TickClip(i)) {
                    items.push(glyph(tb, CHECK_GLYPH, Paint::Muted));
                }
            }
        }
        // pin and remove at the right: the pin always shows on a pinned clip, both show on hover
        let xw = (26.0 * s).round();
        let xb = Bounds { x: b.right() - xw - gap, y: b.y + (b.h - xw) / 2.0, w: xw, h: xw };
        let pb = Bounds { x: xb.x - xw - gap, ..xb };
        let tx = tb.right() + (10.0 * s).round();
        let tbx = Bounds { x: tx, y: b.y, w: pb.x - tx - gap, h: b.h };
        items.push(text(tbx, &preview(&c.text, 80), m.font_px, Weight::Regular, Align::Start, Paint::Primary));
        if c.pinned || row_hover {
            if hover == Some(Action::PinClip(i)) {
                items.push(Item::Fill { bounds: pb, radius: xw / 2.0, paint: Paint::Hover, alpha: 1.0 });
            }
            items.push(glyph(pb, if c.pinned { PINNED_GLYPH } else { PIN_GLYPH }, if c.pinned { Paint::Accent } else { Paint::Primary }));
        }
        if row_hover {
            if hover == Some(Action::RemoveClip(i)) {
                items.push(Item::Fill { bounds: xb, radius: xw / 2.0, paint: Paint::Hover, alpha: 1.0 });
            }
            items.push(glyph(xb, CLOSE_GLYPH, Paint::Primary));
        }
        // the buttons first: the first hit wins
        hits.push((tb, Action::TickClip(i)));
        hits.push((pb, Action::PinClip(i)));
        hits.push((xb, Action::RemoveClip(i)));
        hits.push((b, Action::Clip(i)));
        y += row_h + gap;
    }

    // the footer: the multi-paste button once something is ticked, else how to use it
    let fb = Bounds { x: pad, y, w: inner, h: head_h };
    if v.clips.ticked.is_empty() {
        if !list.is_empty() {
            items.push(text(fb, &v.hint, small, Weight::Regular, Align::Center, Paint::Muted));
            y += head_h;
        } else {
            y -= gap;
        }
    } else {
        let paint = if hover == Some(Action::PasteClips) { Paint::Active } else { Paint::Accent };
        items.push(Item::Fill { bounds: fb, radius: r, paint, alpha: 1.0 });
        items.push(text(fb, &v.paste_label, small, Weight::Bold, Align::Center, Paint::OnAccent));
        hits.push((fb, Action::PasteClips));
        y += head_h;
    }
    y += pad;

    let mut sc = Scene { width, height: y, ..Default::default() };
    frame(&mut sc, m);
    sc.items.extend(items);
    sc.hits = hits;
    sc
}

#[cfg(windows)]
pub mod sys {
    //! The clipboard: listening for copies, reading text, and pasting into the window that had focus.

    use super::Clips;
    use std::cell::{Cell, RefCell};
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL,
    };
    use windows::core::w;

    const CF_UNICODETEXT: u32 = 13;

    thread_local! {
        static CLIPS: RefCell<Clips> = RefCell::default();
        /// The clipboard's sequence number after veloce put a clip there to paste it: that copy is not history.
        static OWN: Cell<u32> = const { Cell::new(0) };
        /// The window that was in front when the history opened: a pick is pasted there.
        static TARGET: Cell<isize> = const { Cell::new(0) };
    }

    /// Remembers the window in front as where a pick is pasted, unless it is one of veloce's own (the launcher the
    /// history was opened from): then the one remembered when that opened stays.
    pub fn remember_target() {
        use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId};
        // SAFETY: plain queries.
        let (h, pid) = unsafe {
            let h = GetAncestor(GetForegroundWindow(), GA_ROOT);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            (h, pid)
        };
        if !h.is_invalid() && pid != std::process::id() {
            TARGET.with(|t| t.set(h.0 as isize));
        }
    }

    /// Posted to the host to open the history after the launcher has closed (its "Clipboard" command).
    pub const WM_APP_OPEN: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 31;

    pub fn open_later(host: HWND) {
        // SAFETY: posting to our own window.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(host), WM_APP_OPEN, Default::default(), Default::default()) };
    }

    pub fn target() -> HWND {
        HWND(TARGET.with(Cell::get) as *mut _)
    }

    pub fn with<T>(f: impl FnOnce(&mut Clips) -> T) -> T {
        CLIPS.with(|c| f(&mut c.borrow_mut()))
    }

    /// Asks Windows to tell `host` about every copy (WM_CLIPBOARDUPDATE).
    pub fn listen(host: HWND) {
        // SAFETY: our own window.
        if let Err(e) = unsafe { AddClipboardFormatListener(host) } {
            eprintln!("veloce: clipboard history is off: {e}");
        }
    }

    /// Whether the app that copied asked clipboard history to leave this copy out (password managers do).
    fn private() -> bool {
        // SAFETY: format names are static strings.
        let (exclude, ignore, can) = unsafe {
            (
                RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
                RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
                RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            )
        };
        // SAFETY: plain queries while the clipboard is open.
        if unsafe { IsClipboardFormatAvailable(exclude).is_ok() || IsClipboardFormatAvailable(ignore).is_ok() } {
            return true;
        }
        // CanIncludeInClipboardHistory holds a DWORD: 0 forbids keeping it
        // SAFETY: the clipboard is open; the handle is only read while locked.
        unsafe {
            if IsClipboardFormatAvailable(can).is_err() {
                return false;
            }
            let Ok(h) = GetClipboardData(can) else { return false };
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u32;
            let no = !p.is_null() && GlobalSize(g) >= 4 && p.read_unaligned() == 0;
            let _ = GlobalUnlock(g);
            no
        }
    }

    /// WM_CLIPBOARDUPDATE: keeps the new text, unless veloce put it there or the app that copied asked not to.
    pub fn on_update(host: HWND) {
        // SAFETY: plain query.
        let seq = unsafe { GetClipboardSequenceNumber() };
        if seq != 0 && seq == OWN.with(Cell::get) {
            return;
        }
        // SAFETY: opened and closed here; the text is copied out while the handle is locked.
        let text = unsafe {
            if OpenClipboard(Some(host)).is_err() {
                return;
            }
            let t = if private() || IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
                None
            } else {
                GetClipboardData(CF_UNICODETEXT).ok().and_then(|h| {
                    let g = HGLOBAL(h.0);
                    let p = GlobalLock(g) as *const u16;
                    if p.is_null() {
                        return None;
                    }
                    let cap = GlobalSize(g) / 2;
                    let mut n = 0;
                    while n < cap && *p.add(n) != 0 {
                        n += 1;
                    }
                    let s = (n <= super::MAX_CHARS * 2).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                    let _ = GlobalUnlock(g);
                    s
                })
            };
            let _ = CloseClipboard();
            t
        };
        if let Some(t) = text {
            with(|c| c.push(&t));
        }
    }

    /// Posted to the host when a pick is to be pasted (`paste_later`).
    pub const WM_APP_PASTE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 30;

    thread_local! {
        static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Pastes `text` once the host gets to it: after the flyout has closed.
    pub fn paste_later(host: HWND, text: String) {
        PENDING.with(|p| *p.borrow_mut() = Some(text));
        // SAFETY: posting to our own window.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(host), WM_APP_PASTE, Default::default(), Default::default()) };
    }

    /// WM_APP_PASTE: pastes what `paste_later` left.
    pub fn paste_pending(host: HWND) {
        if let Some(t) = PENDING.with(|p| p.borrow_mut().take()) {
            paste(host, &t, target());
        }
    }

    /// Puts `text` on the clipboard (not kept as a new clip), brings `target` back to the front and sends it Ctrl+V.
    fn paste(host: HWND, text: &str, target: HWND) {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: the memory is handed to the clipboard, which owns it from then on; freed here only on failure.
        let ok = unsafe {
            if OpenClipboard(Some(host)).is_err() {
                return;
            }
            let _ = EmptyClipboard();
            let ok = match GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
                Ok(g) => {
                    let p = GlobalLock(g) as *mut u16;
                    if !p.is_null() {
                        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    }
                    let _ = GlobalUnlock(g);
                    if p.is_null() || SetClipboardData(CF_UNICODETEXT, Some(HANDLE(g.0))).is_err() {
                        let _ = GlobalFree(Some(g));
                        false
                    } else {
                        true
                    }
                }
                Err(_) => false,
            };
            let _ = CloseClipboard();
            ok
        };
        if !ok {
            eprintln!("veloce: could not put the clip on the clipboard");
            return;
        }
        // SAFETY: plain query.
        OWN.with(|o| o.set(unsafe { GetClipboardSequenceNumber() }));
        if !target.is_invalid() {
            winrust_common::fg::force(target.0);
        }
        // Ctrl+V once the window is in front again (a moment for the focus to settle)
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: crate::keys::OURS },
                },
            };
            let v = VIRTUAL_KEY(b'V'.into());
            let inputs = [key(VK_CONTROL, false), key(v, false), key(v, true), key(VK_CONTROL, true)];
            // SAFETY: the array and its element size are passed together.
            unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clips(texts: &[&str]) -> Clips {
        let mut c = Clips::default();
        for t in texts.iter().rev() {
            c.push(t);
        }
        c
    }

    fn texts(c: &Clips) -> Vec<&str> {
        c.list.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn newest_first_repeats_move_up_and_keep_their_pin() {
        let mut c = clips(&["b", "a"]);
        assert_eq!(texts(&c), ["b", "a"]);
        c.toggle_pin(1);
        c.push("a");
        assert_eq!(texts(&c), ["a", "b"]);
        assert!(c.list[0].pinned, "a repeat keeps its pin");
        c.push("   \n");
        assert_eq!(c.list.len(), 2, "blank copies are not kept");
    }

    #[test]
    fn the_oldest_unpinned_clip_goes_first_when_full() {
        let mut c = Clips::default();
        c.push("pinned");
        c.toggle_pin(0);
        for i in 0..MAX {
            c.push(&i.to_string());
        }
        assert_eq!(c.list.len(), MAX);
        assert!(c.list.iter().any(|x| x.text == "pinned"), "a pinned clip stays");
        assert!(!c.list.iter().any(|x| x.text == "0"), "the oldest unpinned one went");
    }

    #[test]
    fn clear_all_keeps_the_pins() {
        let mut c = clips(&["a", "b", "c"]);
        c.toggle_pin(1);
        c.toggle_tick(0);
        c.clear();
        assert_eq!(texts(&c), ["b"]);
        assert!(c.ticked.is_empty());
    }

    #[test]
    fn a_multi_paste_follows_the_order_of_the_ticks() {
        let mut c = clips(&["first", "second", "third"]);
        c.toggle_tick(2);
        c.toggle_tick(0);
        assert_eq!(c.joined().as_deref(), Some("third\r\nfirst"));
        c.toggle_tick(2);
        assert_eq!(c.joined().as_deref(), Some("first"), "a second tick unticks");
        c.toggle_tick(9);
        assert_eq!(c.ticked, [0], "no tick past the end");
        assert_eq!(Clips::default().joined(), None);
    }

    #[test]
    fn removing_a_clip_keeps_the_other_ticks_on_their_clips() {
        let mut c = clips(&["a", "b", "c", "d"]);
        c.toggle_tick(3);
        c.toggle_tick(1);
        c.remove(0);
        assert_eq!(c.joined().as_deref(), Some("d\r\nb"));
        c.remove(0);
        assert_eq!(c.joined().as_deref(), Some("d"), "the removed clip's tick went with it");
    }

    #[test]
    fn a_new_copy_drops_the_ticks() {
        let mut c = clips(&["a", "b"]);
        c.toggle_tick(0);
        c.push("c");
        assert!(c.ticked.is_empty());
    }

    #[test]
    fn previews_are_one_line_and_cut() {
        assert_eq!(preview("one\r\n\ttwo   three", 80), "one two three");
        assert_eq!(preview("abcdef", 4), "abc…");
    }

    #[test]
    fn the_list_scrolls_with_the_selection() {
        assert_eq!(first_shown(3, 5), 0);
        assert_eq!(first_shown(ROWS - 1, 20), 0);
        assert_eq!(first_shown(ROWS, 20), 1);
        assert_eq!(first_shown(19, 20), 20 - ROWS);
    }

    fn m() -> Metrics {
        Metrics { scale: 1.0, font_px: 14.0, radius: 10.0, border_px: 1.0 }
    }

    fn view(c: Clips) -> ClipsView {
        ClipsView {
            clips: c,
            selected: 0,
            title: "Clipboard".into(),
            clear_label: "Clear all".into(),
            empty_label: "Nothing copied yet".into(),
            hint: "Space ticks".into(),
            paste_label: "Paste 2".into(),
        }
    }

    #[test]
    fn the_buttons_win_over_their_row_and_ticks_show_the_paste_button() {
        let mut c = clips(&["a", "b"]);
        let sc = clips_scene(&view(c.clone()), &m(), None);
        for a in [Action::TickClip(1), Action::PinClip(1), Action::RemoveClip(1)] {
            let (b, _) = sc.hits.iter().find(|(_, x)| *x == a).unwrap();
            assert_eq!(sc.hit(b.x + b.w / 2.0, b.y + b.h / 2.0), Some(a));
        }
        assert!(sc.texts().contains(&"Space ticks"));
        assert!(!sc.hits.iter().any(|(_, a)| *a == Action::PasteClips));
        c.toggle_tick(1);
        c.toggle_tick(0);
        let sc = clips_scene(&view(c), &m(), None);
        assert!(sc.hits.iter().any(|(_, a)| *a == Action::PasteClips));
        assert!(sc.texts().contains(&"2"), "the order a clip is pasted in shows in its box");
    }

    #[test]
    fn an_empty_history_says_so_and_has_nothing_to_click() {
        let sc = clips_scene(&view(Clips::default()), &m(), None);
        assert!(sc.texts().contains(&"Nothing copied yet"));
        assert!(sc.hits.is_empty());
    }
}
