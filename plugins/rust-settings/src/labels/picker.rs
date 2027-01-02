//! Dropdown picker choices, selection handling, popup geometry, and hit-testing.

use super::{orient_names, topo_name};
use crate::*;

/// Rows whose value is picked from a list (the others act on a click). Screen modes need a second screen.
pub(crate) fn listed(op: Op) -> bool {
    if let Op::Appearance(setting) = op { return setting.listed(); }
    matches!(op, Op::Res | Op::Hz | Op::Orient | Op::Scale | Op::Monitor | Op::Plan | Op::PowerMode | Op::Screen | Op::Sleep | Op::Lid { .. } | Op::SaverAt | Op::OutDev | Op::InDev | Op::AppOut(_) | Op::UiLang | Op::CaelestiaMode | Op::Look(_) | Op::BarOpt(_) | Op::ExplorerOpt(_) | Op::PictureScreen | Op::PictureFit | Op::LiveScreen | Op::DnsAdapter | Op::DnsPreset | Op::IpMode)
        || (matches!(op, Op::Topology) && display::connected() > 1)
}

#[test]
fn combo_menu_stays_aligned_and_inside_the_window() {
    for dpi in [96, 106, 120, 144, 168, 192] {
        let p = |x| x * dpi / 96;
        for w in [680, 1010] {
            let (left, right) = col(p(w), dpi);
            for y in [100, 370] {
                let at = combo_rect(RECT { left, right, top: p(y), bottom: p(y + ROW_H) }, dpi);
                let mut a = App { dpi, ..App::default() };
                a.pick = Some(Pick { keyboard: false, op: Op::OutDev, row: 1, at, items: vec!["Speakers".into(), "Headphones".into()],
                    cur: None, hover: None, top: 0, visible: 2, t0: std::time::Instant::now() });
                let (r, n, down) = pick_geom(&a, p(w), p(440)).unwrap();
                assert_eq!((r.left, r.right, n, down), (at.left, at.right, 2, y == 100));
                assert!(r.top > 0 && r.bottom < p(440));
                let hit = |offset| pick_item(&a, p(w), p(440), r.left + p(control::TEXT_PAD), r.top + offset);
                let edge = |i| p(popup::PAD + i * PICK_ROW);
                assert_eq!(hit(edge(0) - 1), None);
                assert_eq!(hit(edge(1) - 1), Some(0));
                assert_eq!(hit(edge(1)), Some(1));
                assert_eq!(hit(edge(2) - 1), Some(1));
                assert_eq!(hit(edge(2)), None);
            }
        }
    }
}

/// The values a list offers and the index of the current one. None when there is nothing to choose.
pub(crate) fn choices(op: Op) -> Option<(Vec<String>, Option<usize>)> {
    let list = match op {
        Op::UiLang => (LANGS.iter().map(|l| l.name().to_string()).collect(), LANGS.iter().position(|l| *l == lang!())),
        Op::Look(id) => look::choices(id),
        Op::CaelestiaMode => look::caelestia::choices(),
        Op::Appearance(setting) => return setting.choices(),
        Op::BarOpt(id) => topbar_opts::choices(id),
        Op::ExplorerOpt(0) => explorer_opts::extension_choices(),
        Op::PictureScreen => backdrop::choices(),
        Op::PictureFit => backdrop::fit_choices(),
        Op::LiveScreen => live::screen_choices(),
        Op::Res => {
            let (modes, c) = (display::modes(), display::current()?);
            let r = display::resolutions(&modes);
            (r.iter().map(|(w, h)| format!("{w} x {h}")).collect(), r.iter().position(|&x| x == (c.w, c.h)))
        }
        Op::Hz => {
            let (modes, c) = (display::modes(), display::current()?);
            let r = display::rates_at(&modes, c);
            (r.iter().map(|h| format!("{h} Hz")).collect(), r.iter().position(|&h| h == c.hz))
        }
        Op::Orient => (orient_names().iter().map(|s| s.to_string()).collect(), display::orientation().map(|o| o as usize)),
        Op::Scale => {
            let (v, i) = display::scales()?;
            (v.iter().map(|p| format!("{p}%")).collect(), Some(i))
        }
        Op::Monitor => (display::monitor_names(), Some(display::selected_index())),
        Op::Topology if display::connected() > 1 => {
            let cur = display::topology();
            (display::Topo::ALL.iter().map(|&t| topo_name(t).to_string()).collect(), display::Topo::ALL.iter().position(|&t| Some(t) == cur))
        }
        Op::OutDev | Op::InDev => {
            let d = audio::devices(matches!(op, Op::InDev));
            (d.iter().map(|d| d.name.clone()).collect(), d.iter().position(|d| d.default))
        }
        Op::AppOut(pid) => audio::app_out::choices(pid),
        Op::Plan => power::plans(),
        Op::PowerMode => power_mode::choices(),
        Op::Lid { battery, actions } => actions.choices(battery),
        Op::SaverAt => power::saver_levels(),
        Op::Screen => power::timeouts(power::Timeout::Screen),
        Op::Sleep => power::timeouts(power::Timeout::Sleep),
        Op::DnsAdapter => net::dns::adapter_choices()?,
        Op::DnsPreset => net::dns::preset_choices()?,
        Op::IpMode => net::ip::mode_choices()?,
        _ => return None,
    };
    (!list.0.is_empty()).then_some(list)
}

/// Applies entry `i` of `choices(op)`. Display modes are temporary until confirmed (the 15 s countdown in the bottom bar).
pub(crate) unsafe fn choose(hwnd: HWND, op: Op, i: usize) {
    if let Op::Appearance(setting) = op { return setting.apply(Some(i)); }
    let confirm = || unsafe {
        APP.with_borrow_mut(|a| a.pending = CONFIRM_SECS);
        SetTimer(hwnd, 1, 1000, None);
    };
    let (modes, cur) = (display::modes(), display::current());
    match (op, cur) {
        (Op::Res, Some(c)) => {
            if let Some(&(w, h)) = display::resolutions(&modes).get(i) {
                let m = display::with_res(&modes, c, w, h);
                if m != c && display::apply(m, false) {
                    confirm();
                }
            }
        }
        (Op::Hz, Some(c)) => {
            if let Some(&hz) = display::rates_at(&modes, c).get(i)
                && hz != c.hz && display::apply(display::Mode { hz, ..c }, false) {
                    confirm();
                }
        }
        (Op::Orient, _) if display::orientation() != Some(i as u32) && display::set_orientation(i as u32, false) => confirm(),
        (Op::Scale, _) => {
            if display::set_scale_index(i) {
                confirm();
            }
        }
        // not during the countdown: keep / revert act on the selected display
        (Op::Monitor, _) => if APP.with_borrow(|a| a.pending == 0) {
            display::select_monitor(i);
            bright::refresh(ping);
        },
        (Op::Look(id), _) => look::choose(id, i),
        (Op::CaelestiaMode, _) => look::caelestia::choose(i),
        (Op::BarOpt(id), _) => topbar_opts::choose(hwnd, id, i),
        (Op::ExplorerOpt(0), _) => explorer_opts::choose_extension(i),
        (Op::PictureScreen, _) => backdrop::pick(i),
        (Op::PictureFit, _) if !backdrop::pick_fit(i) => note(tr!("rust_settings.could_not_change_the_wallpaper_fit").into()),
        (Op::LiveScreen, _) => live::pick_screen(i),
        (Op::UiLang, _) => {
            if let Some(&l) = LANGS.get(i)
                && l != lang!() {
                    let written = winrust_common::set_lang(l);
                    // the titles and rows of this window are read again right away; the other programs follow the broadcast
                    let p = pages(); // outside the borrow, as in refresh_page
                    APP.with_borrow_mut(|a| a.pages = p);
                    unsafe { refresh_page(hwnd) };
                    unsafe { SetTimer(hwnd, FILL_TIMER, 10, None) }; // ends with the list for the other searches, in the new language
                    note(if written {
                        tr!("rust_settings.language_changed_in_every_winrust_progra")
                    } else {
                        tr!("rust_settings.only_this_window_switched_programdata_wi")
                    }.to_string());
                }
        }
        (Op::Topology, _) => {
            if display::Topo::ALL.get(i).is_some_and(|&t| display::set_topology_to(t)) {
                confirm();
            }
        }
        (Op::OutDev | Op::InDev, _) => {
            if let Some(d) = audio::devices(matches!(op, Op::InDev)).get(i) {
                audio::set_default(&d.id);
            }
        }
        (Op::AppOut(pid), _) if !audio::app_out::choose(pid, i) => note(tr!("rust_settings.could_not_change_the_app_s_output_device").to_string()),
        (Op::Plan, _) => {
            power::set_plan(i);
            power_cache::changed(ping_page);
        }
        (Op::PowerMode, _) => {
            if power_mode::choose(i) {
                power_cache::changed(ping_page);
            } else {
                note(tr!("rust_settings.could_not_change_the_power_mode").into());
            }
        }
        (Op::Lid { battery, actions }, _) => {
            if actions.apply(battery, i) {
                power_cache::changed(ping_page);
            } else {
                note(tr!("rust_settings.could_not_apply_the_lid_close_action").into());
            }
        }
        (Op::SaverAt, _) => {
            if power::set_saver_at(i) {
                power_cache::changed(ping_page);
            } else {
                note(tr!("rust_settings.could_not_change_the_energy_saver_level").into());
            }
        }
        (Op::Screen, _) => {
            power::set_timeout(power::Timeout::Screen, i);
            power_cache::changed(ping_page);
        }
        (Op::Sleep, _) => {
            power::set_timeout(power::Timeout::Sleep, i);
            power_cache::changed(ping_page);
        }
        (Op::DnsAdapter, _) => {
            net::dns::select_adapter(i);
            unsafe { refresh_page(hwnd) };
        }
        (Op::DnsPreset, _) => unsafe { net::dns::choose_preset(hwnd, i) },
        (Op::IpMode, _) => unsafe { net::ip::choose_mode(hwnd, i) },
        _ => {}
    }
    if matches!(op, Op::BarOpt(40)) {
        unsafe { refresh_page(hwnd) };
    }
}

/// Limit the viewport to whole rows so a long menu never covers its trigger.
fn visible_rows(at: RECT, height: i32, dpi: i32, total: usize) -> usize {
    let p = |v| v * dpi / 96;
    let room = at.top.max(height - at.bottom) - p(popup::GAP) - p(popup::VIEW_MARGIN);
    (1..=total.min(PICK_MAX)).rev().find(|&n| p(2 * popup::PAD + PICK_ROW * n as i32) <= room).unwrap_or(1)
}

pub(crate) unsafe fn open_pick(hwnd: HWND, op: Op, row: usize, at: RECT) {
    let Some((items, cur)) = choices(op) else { return };
    let (dpi, font) = APP.with_borrow(|a| (a.dpi, a.fonts[0]));
    if items.is_empty() { return; }
    let mut bounds = RECT::default();
    unsafe { GetClientRect(hwnd, &mut bounds) };
    let visible = visible_rows(at, bounds.bottom, dpi, items.len());
    let top = cur.unwrap_or(0).saturating_sub(visible / 2).min(items.len().saturating_sub(visible));
    let mut at = at;
    // Measure once on open. Long device names may widen the menu to the left.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if !dc.is_null() {
            let width = items.iter().map(|s| text_width(dc, font, s)).max().unwrap_or(0) + popup::EXTRA_W * dpi / 96;
            at.left = at.left.min(at.right - width);
            DeleteDC(dc);
        }
    }
    APP.with_borrow_mut(|a| a.pick = Some(Pick { keyboard: a.keyed == Some(row), op, row, at, items, cur, hover: cur, top, visible, t0: std::time::Instant::now() }));
    unsafe { SetFocus(hwnd) }; // its keys go to the list, not to a search field
    if winrust_common::motion::enabled() {
        unsafe { SetTimer(hwnd, 4, frame::frame_interval_ms(frame::display_refresh_hz(hwnd)), None) };
    }
}

/// Where the open list sits (device px), how many items show, and whether it opens downward from its row.
pub(crate) fn pick_geom(a: &App, cw: i32, ch: i32) -> Option<(RECT, usize, bool)> {
    let pk = a.pick.as_ref()?;
    let p = |v: i32| v * a.dpi / 96;
    let n = pk.visible;
    let at = pk.at;
    let (w, h) = ((at.right - at.left).clamp(p(popup::MIN_W).min(cw), p(popup::MAX_W).min(cw)), p(2 * popup::PAD + PICK_ROW * n as i32));
    let left = (at.right - w).clamp(0, cw - w);
    let down = at.bottom + h + p(popup::GAP) + p(popup::VIEW_MARGIN) <= ch || at.top - h - p(popup::GAP) < p(popup::VIEW_MARGIN);
    let top = (if down { at.bottom + p(popup::GAP) } else { at.top - h - p(popup::GAP) }).clamp(p(popup::PAD), (ch - h - p(popup::PAD)).max(p(popup::PAD)));
    Some((RECT { left, top, right: left + w, bottom: top + h }, n, down))
}

/// The list item under (x, y), as an index into its items.
pub(crate) fn pick_item(a: &App, cw: i32, ch: i32, x: i32, y: i32) -> Option<usize> {
    let (r, n, _) = pick_geom(a, cw, ch)?;
    if x < r.left || x >= r.right { return None; }
    let first = a.pick.as_ref()?.top;
    let edge = |i| r.top + popup::item_edge(i, a.dpi);
    (0..n).find(|&i| (edge(i)..edge(i + 1)).contains(&y)).map(|i| first + i)
}

#[test]
fn long_menus_fit_beside_their_trigger_at_minimum_height() {
    for dpi in [96, 106, 120, 144, 168, 192] {
        let p = |v| v * dpi / 96;
        for y in (HEAD..=440 - FIELD_H).step_by(3) {
            let at = RECT { left: p(400), right: p(610), top: p(y), bottom: p(y + FIELD_H) };
            let visible = visible_rows(at, p(440), dpi, 30);
            let pk = Pick { keyboard: false, op: Op::UiLang, row: 0, at, items: vec![String::new(); 30],
                cur: None, hover: None, top: 30 - visible, visible, t0: std::time::Instant::now() };
            let a = App { dpi, pick: Some(pk), ..App::default() };
            let (r, n, _) = pick_geom(&a, p(680), p(440)).unwrap();
            assert!(r.bottom + p(popup::GAP) <= at.top || r.top >= at.bottom + p(popup::GAP));
            assert!(r.top >= 0 && r.bottom <= p(440) && n <= PICK_MAX);
            assert_eq!(pick_item(&a, p(680), p(440), r.left + p(20), r.top + popup::item_edge(n, dpi) - 1), Some(29));
        }
    }
}
