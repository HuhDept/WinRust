//! Navigation to taskbar subpages.

use super::*;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopbarView {
    Home,
    Taskbar,
    Island,
    Position,
    Buttons,
    Windows,
    Shots,
    Clock,
    More,
    Enhancements,
    BarMenu,
}

const VIEWS: [TopbarView; 9] = [
    TopbarView::Taskbar,
    TopbarView::Island,
    TopbarView::Position,
    TopbarView::Buttons,
    TopbarView::Windows,
    TopbarView::Shots,
    TopbarView::Clock,
    TopbarView::More,
    TopbarView::Enhancements,
];

thread_local! {
    static VIEW: Cell<TopbarView> = const { Cell::new(TopbarView::Home) };
    static INDEX: RefCell<Vec<(String, Vec<Row>)>> = const { RefCell::new(Vec::new()) };
}

use tokens::panel::{CARD_TOP, CARD_H, CARD_GAP};

pub(crate) fn current_view() -> TopbarView { VIEW.get() }
pub(crate) fn is_home() -> bool { VIEW.get() == TopbarView::Home }
pub(crate) fn open_bar_menu() { VIEW.set(TopbarView::BarMenu); }
pub(crate) fn go_cards() { VIEW.set(TopbarView::Home); }
/// One level up: the bar menu's editor is opened from "Theme & editors".
pub(crate) fn close_view() { VIEW.set(if VIEW.get() == TopbarView::BarMenu { TopbarView::More } else { TopbarView::Home }); }

fn island_status() -> (bool, &'static str) {
    if read_opt("topbar-island.txt") != 0 {
        if read_opt("topbar-island-notch.txt") != 0 {
            (true, tr!("rust_settings.notch"))
        } else {
            (true, tr!("rust_settings.floating"))
        }
    } else {
        (false, tr!("rust_settings.off_4"))
    }
}

fn card_meta(v: TopbarView) -> (&'static str, String, String) {
    match v {
        TopbarView::Taskbar => ("\u{E90E}",
            tr!("rust_settings.layout_behavior").into(),
            tr!("rust_settings.position_auto_hide_and_opacity").into()),
        TopbarView::Island => ("",
            tr!("rust_settings.dynamic_island").into(),
            tr!("rust_settings.shape_alerts_and_animation").into()),
        TopbarView::Position => ("\u{E740}",
            tr!("rust_settings.icons_spacing").into(),
            tr!("rust_settings.app_indicators_and_floating_dock").into()),
        TopbarView::Buttons => ("\u{E8A9}",
            tr!("rust_settings.buttons_widgets").into(),
            tr!("rust_settings.start_power_search_and_tray").into()),
        TopbarView::Windows => ("\u{E7F4}",
            tr!("rust_settings.windows_alerts").into(),
            tr!("rust_settings.displays_previews_and_alt_tab").into()),
        TopbarView::Shots => ("\u{E722}",
            tr!("rust_settings.screenshots").into(),
            tr!("rust_settings.print_screen_recording_and_formats").into()),
        TopbarView::Clock => ("\u{E823}",
            tr!("rust_settings.clock").into(),
            tr!("rust_settings.time_date_and_calendar").into()),
        TopbarView::Enhancements => ("\u{E9E9}",
            enhancements::title().into(),
            tr!("rust_settings.file_previews_dates_and_extensions").into()),
        _ => ("\u{E771}",
            tr!("rust_settings.theme_editors").into(),
            tr!("rust_settings.dimming_menus_and_shortcuts").into()),
    }
}

pub(crate) fn parent_title() -> Option<String> {
    (VIEW.get() == TopbarView::BarMenu).then(|| card_meta(TopbarView::More).1)
}

pub(crate) fn page_title() -> String {
    match VIEW.get() {
        TopbarView::Home => String::new(),
        TopbarView::BarMenu => tr!("rust_settings.bar_menu").into(),
        v => card_meta(v).1,
    }
}

/// Reads the rows of every card for the search. Which rows a card has depends on the options, so each new search reads them again.
pub(crate) fn refresh_index() {
    INDEX.set(VIEWS.iter().map(|&v| (card_meta(v).1, sections::rows_for(v))).collect());
}

/// The title and the rows of every card, as the search saw them last.
pub(crate) fn with_index<R>(f: impl FnOnce(&[(String, Vec<Row>)]) -> R) -> R {
    if INDEX.with_borrow(Vec::is_empty) { refresh_index(); }
    INDEX.with_borrow(|v| f(v))
}

pub(crate) fn open_view(title: &str) {
    if let Some(&v) = VIEWS.iter().find(|&&v| card_meta(v).1 == title) {
        VIEW.set(v);
    }
}

pub(super) fn grid_cols(area_logical: i32) -> usize {
    if area_logical < panel::CARD_COLUMNS_AT { 1 } else { 2 }
}

pub(crate) fn card_count() -> usize { VIEWS.len() }

pub(crate) fn card_rect(idx: usize, cw: i32, dpi: i32, scroll: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (start_x, end) = col(cw, dpi);
    let area_w = end - start_x;
    let cols = grid_cols(area_w * 96 / dpi.max(1));
    let gap = p(CARD_GAP);
    let card_w = (area_w - gap * (cols as i32 - 1)) / cols as i32;
    let card_h = p(CARD_H);
    let (c, row) = ((idx % cols) as i32, (idx / cols) as i32);
    let left = start_x + c * (card_w + gap);
    let top = p(CARD_TOP) - scroll + row * (card_h + gap);
    RECT { left, top, right: left + card_w, bottom: top + card_h }
}

pub(crate) fn home_max_scroll(cw: i32, ch: i32, dpi: i32) -> i32 {
    let ch_l = ch * 96 / dpi.max(1);
    let (l, r) = col(cw, dpi);
    let cols = grid_cols((r - l) * 96 / dpi.max(1));
    let rows_n = VIEWS.len().div_ceil(cols) as i32;
    (CARD_TOP + rows_n * CARD_H + (rows_n - 1) * CARD_GAP + 28 - ch_l).max(0)
}

pub(crate) fn card_at(cw: i32, dpi: i32, scroll: i32, x: i32, y: i32) -> Option<usize> {
    if y < HEAD * dpi / 96 {
        return None;
    }
    (0..VIEWS.len()).find(|&i| {
        let r = card_rect(i, cw, dpi, scroll * dpi / 96);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    })
}

pub(crate) fn click_card(idx: usize) -> bool {
    let Some(&v) = VIEWS.get(idx) else { return false };
    VIEW.set(v);
    true
}

pub(crate) unsafe fn paint_home(mem: HDC, a: &App, t: &Theme, cw: i32, ch: i32, scroll: i32, ink: &mut Ink) {
    let p = |v: i32| v * a.dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let sub_fg = mix(t.dim, t.fg, 0.25);
    let badge_sz = p(28);
    for (i, &v) in VIEWS.iter().enumerate() {
        let r = card_rect(i, cw, a.dpi, scroll);
        if r.bottom < p(HEAD) || r.top > ch {
            continue;
        }
        let (glyph, title, sub) = card_meta(v);
        let hot = a.hover == Some(i);
        let bt = r.top + (r.bottom - r.top - badge_sz) / 2;
        let badge = RECT { left: r.left + p(16), top: bt, right: r.left + p(16) + badge_sz, bottom: bt + badge_sz };
        let tint = mix(t.accent, t.fg, 0.18);
        let tx = badge.right + p(space::CONTROL);
        let right_edge = r.right - p(36);
        let status = (v == TopbarView::Island).then(|| {
            let (on, label) = island_status();
            let pw = unsafe { text_width(mem, a.fonts[0], label) }.min((right_edge - tx) / 3);
            let pr = RECT { left: right_edge - pw, right: right_edge, ..r };
            (on, label, pr)
        });
        unsafe {
            glass::with_canvas(mem, |g| {
                if hot { glass::fill_rounded_on(g, r, t.fg, 0.06, rd(diameter::CONTROL)); }
                glass::fill_rounded_on(g, RECT { top: r.bottom - 1, ..r }, t.fg, 0.10, 0);
                if v == TopbarView::Island {
                    let (cx, cy) = ((badge.left + badge.right) / 2, (badge.top + badge.bottom) / 2);
                    let screen = RECT { left: cx - p(10), top: cy - p(7), right: cx + p(10), bottom: cy + p(7) };
                    glass::outline(g, screen, tint, 1.0, 1.25 * a.dpi as f32 / 96.0, rd(5));
                    let island = RECT { left: cx - p(5), top: cy - p(4), right: cx + p(5), bottom: cy - p(1) };
                    glass::fill_rounded_on(g, island, tint, 1.0, rd(3));
                }
            });
            if !glyph.is_empty() {
                ink.icon(glyph_size::CATEGORY, glyph, badge, tint, DT_CENTER);
            }
            if let Some((on, label, pr)) = &status {
                ink.body(type_scale::DETAIL, label, *pr, if *on { t.fg } else { t.dim }, DT_RIGHT);
            }
            let title_right = status.as_ref().map_or(right_edge, |(_, _, pr)| (pr.left - p(8)).max(tx));
            ink.icon(glyph_size::CHEVRON, "\u{E76C}", RECT { left: r.right - p(26), top: r.top, right: r.right - p(space::CONTROL), bottom: r.bottom }, if hot { t.accent } else { mix(t.dim, t.fg, 0.35) }, DT_CENTER);
            ink.bold(type_scale::LINK, &title, RECT { left: tx, top: r.top + p(20), right: title_right, bottom: r.top + p(42) }, t.fg, DT_LEFT);
            ink.body(type_scale::CAPTION, &sub, RECT { left: tx, top: r.top + p(44), right: title_right, bottom: r.bottom - p(6) }, sub_fg, DT_LEFT | DT_WORDBREAK);
        }
    }
}
