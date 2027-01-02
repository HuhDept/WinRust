//! Topbar card grid: responsive glass cards opening focused sub-pages.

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
    Mixer,
    Shots,
    Clock,
    More,
    Enhancements,
    BarMenu,
}

const VIEWS: [TopbarView; 10] = [
    TopbarView::Taskbar,
    TopbarView::Island,
    TopbarView::Position,
    TopbarView::Buttons,
    TopbarView::Windows,
    TopbarView::Mixer,
    TopbarView::Shots,
    TopbarView::Clock,
    TopbarView::More,
    TopbarView::Enhancements,
];

thread_local! {
    static VIEW: Cell<TopbarView> = const { Cell::new(TopbarView::Home) };
    static INDEX: RefCell<Vec<(String, Vec<Row>)>> = const { RefCell::new(Vec::new()) };
}

const CARD_TOP: i32 = HEAD + 12;
const CARD_H: i32 = 92;
const CARD_GAP: i32 = 12;

pub(crate) fn current_view() -> TopbarView { VIEW.get() }
pub(crate) fn is_home() -> bool { VIEW.get() == TopbarView::Home }
pub(crate) fn open_bar_menu() { VIEW.set(TopbarView::BarMenu); }
pub(crate) fn go_cards() { VIEW.set(TopbarView::Home); }
/// One level up: the bar menu's editor is opened from "Theme & editors".
pub(crate) fn close_view() { VIEW.set(if VIEW.get() == TopbarView::BarMenu { TopbarView::More } else { TopbarView::Home }); }

fn island_pill() -> (bool, &'static str) {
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

fn card_meta(v: TopbarView) -> (&'static str, u32, String, String) {
    match v {
        TopbarView::Taskbar => ("\u{E90E}", rgb(10, 132, 255),
            tr!("rust_settings.taskbar_2").into(),
            tr!("rust_settings.position_auto_hide_size_opacity_layout_a").into()),
        TopbarView::Island => ("", rgb(191, 90, 242),
            tr!("rust_settings.dynamic_island").into(),
            tr!("rust_settings.shape_resting_look_alerts_stats_and_anim").into()),
        TopbarView::Position => ("\u{E740}", rgb(50, 173, 230),
            tr!("rust_settings.position_size").into(),
            tr!("rust_settings.icon_sizes_spacing_running_mark_text_and").into()),
        TopbarView::Buttons => ("\u{E8A9}", rgb(255, 159, 10),
            tr!("rust_settings.buttons_widgets").into(),
            tr!("rust_settings.search_start_layout_power_buttons_tray_a").into()),
        TopbarView::Windows => ("\u{E7F4}", rgb(88, 86, 214),
            tr!("rust_settings.windows_alerts").into(),
            tr!("rust_settings.monitors_previews_wheel_alt_tab_and_noti").into()),
        TopbarView::Mixer => ("\u{E767}", rgb(255, 112, 67),
            tr!("rust_settings.mixer").into(),
            tr!("rust_settings.mixer_about").into()),
        TopbarView::Shots => ("\u{E722}", rgb(255, 55, 95),
            tr!("rust_settings.screenshots").into(),
            tr!("rust_settings.prtsc_hotkey_magnifier_format_and_sound").into()),
        TopbarView::Clock => ("\u{E823}", rgb(48, 209, 88),
            tr!("rust_settings.clock").into(),
            tr!("rust_settings.k_12_24_h_time_date_format_seconds_weekday").into()),
        TopbarView::Enhancements => ("\u{E9E9}", rgb(30, 165, 133),
            enhancements::title().into(),
            tr!("rust_settings.f1_previews_folders_extensions_and_pasti").into()),
        _ => ("\u{E771}", rgb(48, 176, 199),
            tr!("rust_settings.theme_editors").into(),
            tr!("rust_settings.colors_dimming_looks_bar_menu_hotkeys_an").into()),
    }
}

pub(crate) fn subtitle() -> &'static str {
    tr!("rust_settings.configure_the_taskbar_dynamic_island_but")
}

pub(crate) fn page_title() -> String {
    match VIEW.get() {
        TopbarView::Home => String::new(),
        TopbarView::BarMenu => tr!("rust_settings.bar_menu").into(),
        v => card_meta(v).2,
    }
}

/// Reads the rows of every card for the search. Which rows a card has depends on the options, so each new search reads them again.
pub(crate) fn refresh_index() {
    INDEX.set(VIEWS.iter().map(|&v| (card_meta(v).2, sections::rows_for(v))).collect());
}

/// The title and the rows of every card, as the search saw them last.
pub(crate) fn with_index<R>(f: impl FnOnce(&[(String, Vec<Row>)]) -> R) -> R {
    if INDEX.with_borrow(Vec::is_empty) { refresh_index(); }
    INDEX.with_borrow(|v| f(v))
}

pub(crate) fn open_view(title: &str) {
    if let Some(&v) = VIEWS.iter().find(|&&v| card_meta(v).2 == title) {
        VIEW.set(v);
    }
}

pub(super) fn grid_cols(area_logical: i32) -> usize {
    if area_logical < 420 { 1 } else { 2 }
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
    let badge_sz = p(40);
    for (i, &v) in VIEWS.iter().enumerate() {
        let r = card_rect(i, cw, a.dpi, scroll);
        if r.bottom < p(HEAD) || r.top > ch {
            continue;
        }
        let (glyph, color, title, sub) = card_meta(v);
        let hot = a.hover == Some(i);
        let bt = r.top + (r.bottom - r.top - badge_sz) / 2;
        let badge = RECT { left: r.left + p(16), top: bt, right: r.left + p(16) + badge_sz, bottom: bt + badge_sz };
        let tint = if t.square { t.accent } else if t.light { color } else { mix(color, rgb(255, 255, 255), 0.15) };
        let tx = badge.right + p(14);
        let right_edge = r.right - p(30);
        let pill = (v == TopbarView::Island).then(|| {
            let (on, label) = island_pill();
            let pw = unsafe { text_width(mem, a.fonts[3], label) } + p(16);
            let pr = RECT { left: (right_edge - pw).max(tx), top: r.top + p(16), right: right_edge, bottom: r.top + p(36) };
            (on, label, pr)
        });
        unsafe {
            glass::with_canvas(mem, |g| {
                glass::card(g, r, t, rd(28));
                if hot { glass::chosen(g, r, t, rd(28)); }
                glass::fill_rounded_on(g, badge, tint, if t.square { 1.0 } else { 0.85 }, rd(18));
                if v == TopbarView::Island {
                    let (cx, cy) = ((badge.left + badge.right) / 2, (badge.top + badge.bottom) / 2);
                    let cap = RECT { left: cx - p(11), top: cy - p(4), right: cx + p(11), bottom: cy + p(5) };
                    glass::fill_rounded_on(g, cap, rgb(255, 255, 255), 1.0, rd(9));
                    let lens = RECT { left: cx + p(4), top: cy - p(2), right: cx + p(8), bottom: cy + p(2) };
                    glass::fill_rounded_on(g, lens, tint, 0.9, rd(4));
                }
                if let Some((on, _, pr)) = &pill {
                    let (bg, alpha) = if *on { (winrust_common::style::GOOD, 0.18) } else { (t.fg, 0.10) };
                    glass::fill_rounded_on(g, *pr, bg, alpha, rd(20));
                }
            });
            if !glyph.is_empty() {
                ink.icon(19.0, glyph, badge, rgb(255, 255, 255), DT_CENTER);
            }
            if let Some((on, label, pr)) = &pill {
                ink.body(12.0, label, *pr, if *on { crate::sidebar::good(t) } else { t.dim }, DT_CENTER);
            }
            let title_right = pill.as_ref().map_or(right_edge, |(_, _, pr)| (pr.left - p(8)).max(tx));
            ink.icon(12.0, "\u{E76C}", RECT { left: r.right - p(26), top: r.top, right: r.right - p(12), bottom: r.bottom }, if hot { t.accent } else { mix(t.dim, t.fg, 0.35) }, DT_CENTER);
            ink.bold(14.0, &title, RECT { left: tx, top: r.top + p(15), right: title_right, bottom: r.top + p(37) }, t.fg, DT_LEFT);
            ink.body(12.0, &sub, RECT { left: tx, top: r.top + p(40), right: right_edge, bottom: r.bottom - p(12) }, sub_fg, DT_LEFT | DT_WORDBREAK);
        }
    }
}
