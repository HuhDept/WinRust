//! topbar: the bar's settings window (the gear, "Bar settings" in the bar's right-click menu): sections on the left, the
//! rows of the chosen one on the right, drawn like rust-settings in the WinRust style. Every change applies at once.
//! Keys: Up/Down move, Left/Right pick in a row of choices, Enter/Space switch, Tab goes between the two sides, Esc closes.
use super::*;
use std::rc::Rc;

const CLASS: &str = "WinRustBarSettings"; // fg_covers() never takes it for a fullscreen app
const SIDE_W: i32 = 220; // the section list, logical px
const NAV_TOP: i32 = 12;
const NAV_H: i32 = 40;
const TOP: i32 = 76; // the first row under the section title
const ROW: i32 = 44;

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Side(usize),
    Row(usize),
    MenuRow(usize), // a row of the Bar menu editor's picture of the menu
    Chip(usize, usize),
    Search,
    Scroll, // the strip of the scrollbar at the right edge
    Reset, // the section's reset, at the top right corner of the content
}

enum Kind {
    Head,
    Note, // a paragraph under the rows: wraps, and its row grows to fit it
    MenuList, // the Bar menu editor's picture of the menu: it grows to fit the menu it draws
    PosPicker, // four clickable monitor previews for taskbar edge (Bottom, Top, Left, Right)
    Radio(bool),
    Toggle(bool),
    Choice(Vec<String>, Option<usize>), // chips at the right end, the current one lit
    Action,
    Danger,
    Field, // an inline text box (rename a look, paste a look code); its text and hint come from FIELD
}

struct Row {
    label: String,
    hint: String,
    kind: Kind,
    swatch: Option<u32>,
    confirm: bool, // a second click does it ("click again")
    preference: Option<&'static str>,
    act: Rc<dyn Fn(usize)>, // the chip's index for a Choice, 0 otherwise
}

impl Row {
    fn new(label: impl Into<String>, kind: Kind, act: impl Fn(usize) + 'static) -> Row {
        Row { label: label.into(), hint: String::new(), kind, swatch: None, confirm: false, preference: None, act: Rc::new(act) }
    }
    fn preference(mut self, key: &'static str) -> Row {
        self.preference = Some(key);
        self
    }
    fn hint(mut self, h: impl Into<String>) -> Row {
        self.hint = h.into();
        self
    }
    fn swatch(mut self, c: u32) -> Row {
        self.swatch = Some(c);
        self
    }
    fn live(&self) -> bool {
        !matches!(self.kind, Kind::Head | Kind::Note)
    }
}

fn head(label: &str) -> Row {
    Row::new(label, Kind::Head, |_| {})
}
fn radio(label: impl Into<String>, on: bool, f: impl Fn() + 'static) -> Row {
    Row::new(label, Kind::Radio(on), move |_| f())
}
fn toggle(label: impl Into<String>, on: bool, f: impl Fn() + 'static) -> Row {
    Row::new(label, Kind::Toggle(on), move |_| f())
}
fn choice<T: Copy + PartialEq + 'static>(label: &str, opts: &[(T, String)], cur: T, f: impl Fn(T) + 'static) -> Row {
    let vals: Vec<T> = opts.iter().map(|o| o.0).collect();
    Row::new(label, Kind::Choice(opts.iter().map(|o| o.1.clone()).collect(), vals.iter().position(|&v| v == cur)), move |i| {
        if let Some(&v) = vals.get(i) {
            f(v)
        }
    })
}
fn flip(o: Opt) {
    // Start layout now lives in the shared typed preferences, not in the legacy options atomics.
    let on = match o {
        Opt::StartGrid => crate::start_prefs::grid(),
        Opt::NoSearch => !crate::search_state().0,
        Opt::SearchPill => crate::search_state().1,
        Opt::NoTaskView => !crate::taskview_shown(),
        Opt::NoStore => !crate::store_shown(),
        _ => crate::opt(o) != 0,
    };
    crate::set_opt(o, (!on) as u32);
}

/// The timers of the settings window: the middle button's autoscroll, the section names' slide and the wheel's glide.
const MID_TIMER: usize = 1;
const SLIDE_TIMER: usize = 2;
const GLIDE_TIMER: usize = 3;

pub(crate) mod clock_format;
mod about;
mod dialogs;
mod draw;
mod draw_rows;
mod field;
mod line;
mod nav;
mod preferences;
mod preset_rows;
mod reset;
mod rows;
mod rows_bar;
mod rows_extra;
mod rows_panels;
mod rows_look;
mod screenshots;
mod scroll;
mod snapshot;
mod wnd;
#[cfg(test)]
mod tests;

use dialogs::*;
use draw::paint; // ours, not the bar's of the same name
use field::*;
use line::Line;
use nav::*;
use nav::{activate, frame, hit}; // ours, not the bar's of the same name
use reset::*;
use rows::*;
use screenshots::*;

pub(crate) use dialogs::{ask_color, pick_file, pick_file_dir};
pub(crate) use screenshots::record_key;
pub(crate) use wnd::{bar_settings, is_open};

/// True when the "Prevent changes to Taskbar and Start Menu Settings" GPO is on: the bar's settings are read-only.
pub(crate) fn bar_settings_locked() -> bool {
    i18n::policy::read_shell_policy().no_set_taskbar
}

/// A setting answers the search when the typed text is part of its label or its hint (case does not matter).
fn row_matches(label: &str, hint: &str, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    !q.is_empty() && (label.to_lowercase().contains(&q) || hint.to_lowercase().contains(&q))
}

mod cache;
use cache::*;

/// The rows the content shows: the chosen section's, or, while there is text in the search, every setting of every
/// section whose label or hint carries it — each one an action that opens the row in its own section, in view and
/// with the focus ring on.
unsafe fn current_rows() -> Vec<Row> {
    let q = Q.with_borrow(|q| q.text.clone());
    if q.trim().is_empty() {
        return rows(SEC.get());
    }
    let secs = sections();
    let mut v: Vec<Row> = Vec::new();
    for s in 0..secs.len() {
        for (i, r) in rows(s).into_iter().enumerate() {
            if r.live() && row_matches(&r.label, &r.hint, &q) {
                let name = secs[s].1;
                v.push(Row::new(r.label, Kind::Action, move |_| {
                    let h = WIN.get();
                    Q.take(); // the list is the row's own section's rows again
                    SEARCH_F.set(false);
                    goto(h, s); // a change of section clears the focus and the scroll
                    IN_SIDE.set(false);
                    KEYS.set(true);
                    FOCUS.set(Some(i)); // the found row, in view at once
                    SEEK.set(Some(i)); // its real tops are the next paint's: a note may be taller than a row
                    InvalidateRect(h, null(), 0);
                })
                .hint(name));
            }
        }
    }
    if v.is_empty() {
        v.push(head(tr!("topbar.nothing_found")));
    }
    v
}

thread_local! {
    static WIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static SEC: Cell<usize> = const { Cell::new(0) };
    static FOCUS: Cell<Option<usize>> = const { Cell::new(None) }; // the keyboard's row in the content
    static IN_SIDE: Cell<bool> = const { Cell::new(true) }; // the keyboard is in the section list
    static KEYS: Cell<bool> = const { Cell::new(false) }; // the last input was a key: the focus ring shows
    static HOVER: Cell<Option<Hit>> = const { Cell::new(None) }; // last hit, to skip repaints on mouse moves within it
    static POINTER: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static SCROLL: Cell<i32> = const { Cell::new(0) }; // logical px
    static ARMED: Cell<bool> = const { Cell::new(false) }; // a confirm row was clicked once
    static RESET_ARMED: Cell<bool> = const { Cell::new(false) }; // the section reset was clicked once (it asks twice)
    static Q: RefCell<Line> = RefCell::default(); // what is typed to find a setting
    static SEARCH_F: Cell<bool> = const { Cell::new(false) }; // the search field holds the keyboard (its caret shows)
    static SLIDE: Cell<u32> = const { Cell::new(0) }; // the section names' slide: ms since it began
    static ANIM: Cell<bool> = const { Cell::new(false) }; // the last paint drew a sliding name
    static SLIDE_AT: Cell<u64> = const { Cell::new(0) }; // when the slide moved last
    static MID_AT: Cell<(u64, f32)> = const { Cell::new((0, 0.0)) }; // when autoscroll moved last, and the part of a px left over
    static SLIDE_T: Cell<bool> = const { Cell::new(false) }; // the slide timer is armed
    static MID_ON: Cell<bool> = const { Cell::new(false) }; // the middle button's autoscroll is on
    static MIDS: Cell<(i32, i32)> = const { Cell::new((0, 0)) }; // its anchor (device px)
    static MID_V: Cell<i32> = const { Cell::new(0) }; // its speed (logical px in 25 ms)
    static SEEK: Cell<Option<usize>> = const { Cell::new(None) }; // a search result to bring into view on the next paint (its real tops)
    static HITS: RefCell<Vec<(RECT, Hit)>> = const { RefCell::new(Vec::new()) }; // what the last paint drew where
    static TOPS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) }; // the last paint's row tops (logical px from the first row), and the end
}

pub unsafe fn invalidate() {
    let h = WIN.get();
    if !h.is_null() && IsWindow(h) != 0 {
        refresh_page();
        InvalidateRect(h, null(), 0);
    }
}

fn title() -> &'static str {
    tr!("topbar.bar_settings")
}

/// (glyph, name, what it holds) of each section, in order.
fn sections() -> [(&'static str, &'static str, &'static str); 12] {
    rows_look::named([
        ("\u{E790}", tr!("topbar.theme_and_colors"), tr!("topbar.a_ready_made_look_for_the_bar_and_window")),
        ("\u{E8F1}", tr!("topbar.saved_looks"), tr!("topbar.your_own_looks_for_any_mood")),
        ("\u{E740}", tr!("topbar.position_and_size"), tr!("topbar.which_edge_of_the_screen_and_how_big")),
        ("\u{E8A9}", tr!("topbar.buttons_on_the_bar"), tr!("topbar.where_they_sit_and_which_are_shown")),
        ("\u{E7F4}", tr!("topbar.windows_and_notifications"), tr!("topbar.how_windows_monitors_and_notifications_b")),
        ("\u{E7F8}", tr!("topbar.dynamic_island"), tr!("topbar.a_pill_at_the_top_of_the_screen_clock_mu")),
        ("\u{E722}", tr!("topbar.screenshots"), tr!("topbar.hotkey_where_to_save_and_format")),
        ("\u{E774}", tr!("topbar.language"), tr!("topbar.the_language_of_every_winrust_program")),
        ("\u{E777}", tr!("topbar.reset"), tr!("topbar.theme_colors_bar_saved_looks_stay")),
        ("\u{E700}", tr!("topbar.bar_menu"), tr!("topbar.what_a_right_click_on_the_bar_opens_and")),
        ("\u{E823}", clock_format::label(), tr!("topbar.date_and_time")),
        ("\u{E946}", tr!("topbar.about"), tr!("topbar.the_version_of_winrust_and_its_updates")),
    ])
}

pub(crate) fn style_name(s: i18n::style::Style) -> &'static str {
    s.title()
}

pub(crate) fn side_name(s: i18n::style::Side) -> &'static str {
    use i18n::style::Side::*;
    match s {
        Bottom => tr!("topbar.bottom"),
        Top => tr!("topbar.top"),
        Left => tr!("topbar.left"),
        Right => tr!("topbar.right"),
    }
}

pub(crate) fn size_name(n: u8) -> &'static str {
    match n {
        3 => tr!("topbar.very_small"),
        0 => tr!("topbar.small"),
        2 => tr!("topbar.large"),
        _ => tr!("topbar.normal"),
    }
}

/// Repaints the bar in the new look; `moved` = its place or size may have changed too.
pub(crate) unsafe fn relook(moved: bool) {
    let bar = BAR.load(Relaxed) as HWND;
    if bar.is_null() { return; } // `--preview settings`: no bar to move, and no work area of anyone else's to reserve
    crate::bar::timer::cleanup_inactive_style();
    place(bar);
    if moved {
        fs_update(bar); bar_anim(bar);
    }
    crate::system_theme::sync(); apply_opacity(bar); crate::island::update(); crate::always_on_top::sync_borders();
    InvalidateRect(bar, null(), 0);
}

/// Bar transparency. Below 100 % only the background fades: the bar is then drawn with per-pixel alpha (see `present`).
pub(crate) unsafe fn apply_opacity(hwnd: HWND) {
    // a window of Liquid Glass shows its frames with UpdateLayeredWindow itself (liquid.rs)
    if !GetPropW(hwnd, crate::wide("liquid").as_ptr()).is_null() {
        return;
    }
    layer(hwnd, crate::paint::bar_alpha_for(hwnd) < 255);
}

fn pct(v: impl std::fmt::Display) -> String {
    format!("{v} %")
}

/// Height of the Bar menu editor's picture of the menu, in logical px: the menu's own paddings, its rows, and
/// the room a divider takes above the row it breaks.
fn menu_preview_h() -> i32 {
    let preview = MENU_ROWS.with_borrow(|entries| crate::barmenu::shown(entries, |_| true));
    12 + preview.iter().map(|(_, sep)| if *sep { 9 } else { 0 } + crate::fly::menu_row_h()).sum::<i32>()
}
