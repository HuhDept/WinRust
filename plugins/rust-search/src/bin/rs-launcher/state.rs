use crate::*;

pub(crate) type Rgb = (u8, u8, u8);
// Colours of the WinRust style the topbar gear picks (normal, terminal, dock, tiling): used by the mod store, the app
// store and the issue dialog. The search card itself follows Windows 11 (`native::n_*`).
pub(crate) fn cr(c: u32) -> Rgb {
    (c as u8, (c >> 8) as u8, (c >> 16) as u8)
}
pub(crate) fn mixc(a: u32, b: u32, t: f32) -> u32 {
    let ch = |sh: u32| (((a >> sh) & 255) as f32 + ((((b >> sh) & 255) as f32) - ((a >> sh) & 255) as f32) * t) as u32;
    ch(0) | ch(8) << 8 | ch(16) << 16
}
pub(crate) fn c_bg() -> Rgb {
    cr(pal().bg)
}
pub(crate) fn c_border() -> Rgb {
    cr(pal().line)
}
/// Fall back to region clipping and a painted outline when DWM cannot round corners (Windows 10).
pub(crate) fn use_region_fallback(dwm_hr: i32, square: bool) -> bool {
    dwm_hr != 0 && !square
}
pub(crate) fn c_sel() -> Rgb {
    cr(pal().active)
}
pub(crate) fn c_accent() -> Rgb {
    cr(pal().accent)
}
pub(crate) fn c_text() -> Rgb {
    cr(pal().text)
}
pub(crate) fn c_dim() -> Rgb {
    cr(pal().dim)
}
pub(crate) fn c_faint() -> Rgb {
    cr(mixc(pal().dim, pal().bg, 0.4))
}
pub(crate) fn c_menu_bg() -> Rgb {
    cr(mixc(pal().bg, pal().line, 0.5))
}

// logical pixels; multiplied by the screen scale when used.
// Windows 11 search flyout metrics: 760 px card, 8 px radius, 40 px search box in a 56 px band (8 px margins),
// a 480 px result list (sections with 30 px headings, 52 px two-line rows with 32 px icons) and a 280 px details
// pane on the right, 32 px footer. The content area has a fixed height, so the card never jumps between sizes.
pub(crate) const W: i32 = 760;
pub(crate) const LIST_W: i32 = 480;
pub(crate) const INPUT_H: i32 = 56;
pub(crate) const ROW_H: i32 = 52;
pub(crate) const CONTENT_H: i32 = 320;
pub(crate) const EMPTY_H: i32 = 104;
pub(crate) const PAD: i32 = 4;
pub(crate) const FOOT_H: i32 = 32;
pub(crate) const MAX_ROWS: usize = 6;
pub(crate) const RADIUS: i32 = 8;
pub(crate) const FIELD_X: i32 = 8;
pub(crate) const FIELD_Y: i32 = 8;
pub(crate) const FIELD_H: i32 = 40;
pub(crate) const FIELD_RADIUS: i32 = 4;
/// Left edge of the typed text inside the card: field inset 8 + glyph inset 12 + 16 glyph + 10 gap.
pub(crate) const INPUT_TEXT_X: i32 = 46;
pub(crate) const ROW_ICON: i32 = 32;

pub(crate) const T_DEBOUNCE: usize = 1;
pub(crate) const T_CARET: usize = 3;
pub(crate) const T_SHORTCUTS: usize = 5;
pub(crate) const T_DEACTIVATE: usize = 6; // re-check after the card loses the activation: a transient loss must not close it (#1829)

pub(crate) const F_INPUT: usize = 0;
pub(crate) const F_NAME: usize = 1;
pub(crate) const F_PATH: usize = 2;
pub(crate) const F_ICON: usize = 3;
pub(crate) const F_HINT: usize = 4;
pub(crate) const F_STRONG: usize = 5;
pub(crate) const F_TILE: usize = 6;
pub(crate) const F_ICON_BIG: usize = 7;

#[derive(Default)]
pub(crate) struct St {
    pub(crate) scale: f32,
    pub(crate) round_with_region: bool, // DWM could not round the corners (Windows 10): clip with a region instead
    pub(crate) fonts: [isize; 8],
    pub(crate) edit: editor::Edit,
    pub(crate) text: Vec<u16>,
    pub(crate) pending_input: Option<u16>,
    pub(crate) results: Vec<String>,
    pub(crate) lines: Vec<lines::Line>, // headings and rows the list shows, rebuilt with `results` / `run` / `recent`
    pub(crate) missing: Vec<char>,
    pub(crate) needs_install: bool,
    pub(crate) checking_drives: bool,
    pub(crate) room: i32,
    pub(crate) recent: bool, // `results` is the search history (empty query), not an answer to a query
    pub(crate) top: usize, // first visible LINE of `lines` (a heading or a row)
    pub(crate) sel: usize, // selected result index
    pub(crate) stale: bool, // the text changed, `results` still belong to the old one
    pub(crate) enter: Option<(Enter, Instant)>, // Enter pressed while they were stale, waiting for the new ones
    pub(crate) open: bool, // the card is on screen (everything applies at once: no fade, slide or height easing)
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) caret: bool,
    pub(crate) all: bool, // Ctrl+A: the whole field is selected
    pub(crate) mouse: (i32, i32),
    pub(crate) icons: HashMap<String, isize>,
    pub(crate) types: HashMap<String, String>, // Windows' own type name of a result ("PNG File", "Shortcut", ...)
    pub(crate) rename: Option<String>, // full path being renamed in the input box
    pub(crate) saved: Vec<u16>,        // the search text to restore when the rename ends
    pub(crate) busy: bool,             // a dialog is up: losing focus must not close the card
    pub(crate) menu: Option<MenuSt>,
    pub(crate) purge: Option<Purge>,
    pub(crate) run: bool,              // Run mode (Win+R through the topbar): rows are commands, Enter starts the selected one
    pub(crate) run_src: Vec<run::Src>, // where each row of `results` comes from, in Run mode
    pub(crate) programs: Vec<String>,  // what Run can start by name (PATH, App Paths): read when Run mode opens
    pub(crate) folder: run::Folder,    // the entries of the folder typed last into Run
    pub(crate) folder_asked: String,   // the folder being read, or read last
    pub(crate) mods: Vec<winrust_common::mods::Mod>, // the user's mods, re-read on every open
    pub(crate) pins: Vec<String>,      // results pinned to the top of search (right-click menu), re-read on every open
    pub(crate) mod_keys: Vec<String>,  // command of each registered mod hotkey (hotkey id = MOD_KEY0 + index)
    pub(crate) scripts: Vec<(std::path::PathBuf, std::time::SystemTime, Option<std::sync::Arc<script::Script>>)>, // loaded script mods (None: failed)
    pub(crate) ime: Option<(i32, i32, i32)>, // (caret x, composition y, candidate y) for the TSF fallback, see `place_ime`
}
/// A slower answer than this does not act on the Enter: the user may have given up on it.
const ENTER_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
impl St {
    pub(crate) fn card_position(&mut self, work: RECT) -> (i32, i32) {
        let y = work.top + (work.bottom - work.top) / 5;
        self.room = work.bottom - y;
        (work.left + (work.right - work.left - (W as f32 * self.scale) as i32) / 2, y)
    }

    /// The headings and rows for the current `results`, `run` and `recent` flags.
    pub(crate) fn rebuild(&mut self) {
        self.lines = lines::build(&self.results, self.run, self.recent);
    }

    /// Enter on the selected row: Some = open it now, None = wait, the rows are not those of the typed text yet.
    pub(crate) fn press_enter(&mut self, how: Enter, now: Instant) -> Option<Enter> {
        if !self.open {
            return None; // the card is hidden: a second or a held Enter must not open the row again
        }
        self.enter = self.stale.then_some((how, now));
        (!self.stale).then_some(how)
    }
    /// The Enter that waited for the rows which have just come.
    pub(crate) fn waiting_enter(&mut self, now: Instant) -> Option<Enter> {
        self.enter.take().filter(|(_, at)| now.duration_since(*at) < ENTER_WAIT).map(|(how, _)| how)
    }
    pub(crate) fn set_stale(&mut self, stale: bool) {
        (self.stale, self.enter) = (stale, None);
    }
}
thread_local!(static ST: RefCell<St> = RefCell::new(St::default()));

// Keep borrows short: window messages re-enter the proc, so never call Win32 from inside `f`.
pub(crate) fn st<R>(f: impl FnOnce(&mut St) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub(crate) fn rgb(c: Rgb) -> u32 {
    c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16
}
pub(crate) fn argb(c: Rgb) -> u32 {
    0xff00_0000 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}

/// Asks every drive's service, in drive order; a drive whose service is down or busy is skipped.
pub(crate) fn ask(q: &str) -> Vec<String> {
    winrust_common::search::ask_all(q)
}

/// Asks every drive's service; if nothing matched, retries with the query flipped to the opposite keyboard layout.
pub(crate) fn ask_with_layout(q: &str) -> Vec<String> {
    let found = ask(q);
    if !found.is_empty() {
        return found;
    }
    let flipped = winrust_common::search::flip_layout(q);
    if flipped == q { found } else { ask(&flipped) }
}

pub(crate) fn is_app(path: &str) -> bool {
    let l = path.to_lowercase();
    l.ends_with(".lnk") && l.contains("\\start menu\\programs\\")
}

/// (title, subtitle) for a result row.
pub(crate) fn labels(path: &str) -> (String, String) {
    use winrust_common::{apps, tr};
    if let Some((a, b, ..)) = quick::split(path) {
        return (a.into(), b.into());
    }
    let application = || tr!("rust_search.application").to_string();
    // an app found by its name in the Apps folder (a Store app has no file to show)
    if let Some(id) = apps::id_of(path) {
        return (apps::name_of(path).unwrap_or_else(|| id.to_string()), application());
    }
    let (dir, file) = path.rsplit_once('\\').unwrap_or(("", path));
    if is_app(path) {
        let stem = file.trim_end_matches(".lnk").trim_end_matches(".LNK");
        (apps::system_label(path, winrust_common::lang()).unwrap_or_else(|| winrust_common::tables::start_name(stem)).to_owned(), application())
    } else {
        (file.to_string(), dir.to_string())
    }
}

/// (title, subtitle) for a Run mode row.
pub(crate) fn run_labels(line: &str, src: Option<run::Src>) -> (String, String) {
    use winrust_common::tr;
    let desc = |i: usize| {
        winrust_common::tables::pick_es(run::KNOWN[i].1, run::KNOWN[i].2, run::KNOWN[i].3, run::KNOWN[i].4, run::KNOWN[i].5, run::KNOWN[i].6)
    };
    let known = run::describe(line).map(desc); // a typed or recent command we know gets its description too
    match src {
        Some(run::Src::Typed) => (line.to_string(), known.unwrap_or(tr!("rust_search.run")).into()),
        Some(run::Src::Folder) => {
            let (dir, name) = line.trim_end_matches('\\').rsplit_once('\\').unwrap_or(("", line));
            (format!("{name}{}", if line.ends_with('\\') { "\\" } else { "" }), dir.to_string())
        }
        Some(run::Src::Known(i)) => (line.to_string(), desc(i).into()),
        Some(run::Src::Program) => (line.to_string(), tr!("rust_search.program").into()),
        _ => (line.to_string(), known.map_or(tr!("rust_search.recent_2").into(), |d| format!("{}  \u{00B7}  {d}", tr!("rust_search.recent_2")))),
    }
}

/// Height of the list + details area in logical px: `CONTENT_H`, or less when the work area is short, so the card
/// (with the drive notice below the footer, when that is shown) always fits on screen.
pub(crate) fn content_h(s: &St) -> i32 {
    if s.room <= 0 {
        return CONTENT_H;
    }
    let room = (s.room as f32 / s.scale.max(f32::EPSILON)) as i32;
    let extra = if drives::visible(s) { FOOT_H + PAD } else { 0 };
    let avail = room - (history_h(s) + INPUT_H + PAD + FOOT_H + extra);
    avail.clamp(96, CONTENT_H)
}

pub(crate) fn target_height(s: &St) -> f32 {
    let p = |v: i32| v as f32 * s.scale;
    let base = p(history_h(s)) + if s.results.is_empty() {
        if s.text.is_empty() { p(INPUT_H) } else { p(INPUT_H + PAD + EMPTY_H) } // just the box, or the empty state
    } else {
        p(INPUT_H + PAD + content_h(s) + FOOT_H) // list + details pane + footer: the same height for any number of hits
    };
    if s.purge.is_some() {
        p(history_h(s)+INPUT_H + PAD + PANEL_H)
    } else if let Some(m) = &s.menu {
        base.max(p(history_h(s)+INPUT_H + PAD + MENU_PAD * 2 + m.len as i32 * MENU_ITEM_H + 6))
    } else {
        base + if drives::visible(s) { p(FOOT_H + PAD) } else { 0.0 }
    }
}

/// Applies the card's current height and place at once: there are no animations, so nothing is ever eased or queued
/// for a later frame. A hidden card is hidden here too.
pub(crate) unsafe fn start_anim(h: HWND) {
    let (open, x, y, w, hgt, region, scale) = st(|s| (s.open, s.x, s.y, (W as f32 * s.scale) as i32, target_height(s).round() as i32, s.round_with_region, s.scale));
    if open {
        // no z-order change: show() put the card on top, and raising it every frame covered the IME candidate list (#138)
        SetWindowPos(h, null_mut(), x, y, w, hgt, SWP_NOACTIVATE | SWP_NOZORDER);
        if region {
            let r = (RADIUS as f32 * scale) as i32 * 2;
            SetWindowRgn(h, CreateRoundRectRgn(0, 0, w + 1, hgt + 1, r, r), 1);
        }
        InvalidateRect(h, null(), 0);
    } else {
        ShowWindow(h, SW_HIDE);
        KillTimer(h, T_CARET);
    }
}

/// Whether a card that lost the activation closes: it must still be open and the foreground must still be somewhere
/// else. The check runs after a short delay, because losing the activation is often transient: the card's own
/// `fg::force` dance and a window taking the foreground back right after the card appeared both deactivate it for a
/// few milliseconds, and the foreground returns on its own (#1829).
pub(crate) fn close_after_deactivate(visible: bool, open: bool, foreground_is_card: bool) -> bool {
    visible && open && !foreground_is_card
}

#[cfg(test)]
mod tests {
    #[test]
    fn system_link_uses_display_label() {
        let path = format!(r"{}System Tools\Command Prompt.lnk", winrust_common::apps::own_start_menus()[0]);
        let expected = winrust_common::apps::system_label(&path, winrust_common::lang()).unwrap();
        assert_eq!(super::labels(&path).0, expected);
    }

    use super::*;
    use std::time::Duration;

    fn typed() -> St {
        let mut s = St { results: vec![r"C:\old.txt".into(), r"C:\old2.txt".into()], open: true, ..St::default() };
        s.rebuild();
        s.set_stale(true);
        s
    }

    #[test]
    fn missing_drive_notice_has_its_own_space_even_when_a_shortcut_matches() {
        for results in [vec![], vec![r"C:\Examples\Budget.xlsb.lnk".to_string()]] {
            let mut s = St { scale: 1.5, results, text: "Budget xlsb".encode_utf16().collect(), ..St::default() };
            let normal = target_height(&s);
            s.missing = vec!['D'];
            assert!(target_height(&s) >= normal + FOOT_H as f32 * s.scale);
            s.run = true;
            assert_eq!(target_height(&s), normal);
            s.run = false;
            s.rename = Some("Budget.xlsb.lnk".into());
            assert_eq!(target_height(&s), normal);
            s.rename = None;
            s.text.clear();
            let recent = target_height(&s);
            s.missing.clear();
            assert_eq!(target_height(&s), recent);
        }
    }

    #[test]
    fn enter_waits_for_the_rows_of_the_typed_text() {
        let now = Instant::now();
        let after = |ms| now + Duration::from_millis(ms);
        for how in [Enter::Open, Enter::Reveal, Enter::Admin] {
            let mut s = typed();
            assert_eq!(s.press_enter(how, now), None, "the rows are of the old text");
            assert_eq!(s.waiting_enter(after(200)), Some(how));
            s.set_stale(false);
            assert_eq!(s.waiting_enter(after(200)), None, "once");
            assert_eq!(s.press_enter(how, after(300)), Some(how), "the rows are there");
            s.open = false; // as `hide` leaves it
            assert_eq!(s.press_enter(how, after(400)), None, "the card is hidden");
        }
        let mut s = typed();
        s.press_enter(Enter::Open, now);
        assert_eq!(s.waiting_enter(after(5000)), None, "a late answer only shows its rows");
        s.press_enter(Enter::Open, now);
        s.set_stale(true);
        assert_eq!(s.waiting_enter(after(200)), None, "typed on after Enter");
    }

    #[test]
    fn enter_opens_a_row_picked_with_the_arrows() {
        let now = Instant::now();
        st(|s| *s = typed());
        move_sel(-1);
        assert_eq!(st(|s| s.press_enter(Enter::Open, now)), None, "already on the first row: nothing picked");
        move_sel(1);
        assert_eq!(st(|s| s.waiting_enter(now)), None, "the arrow after Enter takes over");
        assert_eq!(st(|s| (s.sel, s.press_enter(Enter::Open, now))), (1, Some(Enter::Open)));
        st(|s| *s = St::default());
    }

    #[test]
    fn an_open_card_closes_when_the_foreground_went_elsewhere_for_good() {
        assert!(close_after_deactivate(true, true, false));
    }

    #[test]
    fn a_card_that_regained_the_foreground_stays_open() {
        assert!(!close_after_deactivate(true, true, true));
    }

    #[test]
    fn a_hidden_or_already_closing_card_is_left_alone() {
        assert!(!close_after_deactivate(false, true, false));
        assert!(!close_after_deactivate(true, false, false));
    }
}
