//! Dropdown picker choices, selection handling, popup geometry, and hit-testing.

use super::{orient_names, topo_name};
use crate::*;

/// Rows whose value is picked from a list (the others act on a click). Screen modes need a second screen.
pub(crate) fn listed(op: Op) -> bool {
    if let Op::Appearance(setting) = op { return setting.listed(); }
    matches!(op, Op::Res | Op::Hz | Op::Orient | Op::Scale | Op::Monitor | Op::Plan | Op::PowerMode | Op::Screen | Op::Sleep | Op::Lid { .. } | Op::SaverAt | Op::OutDev | Op::InDev | Op::AppOut(_) | Op::UiLang | Op::CalMode | Op::CalDigits | Op::CalClock | Op::CalExplorer | Op::CaelestiaMode | Op::Look(_) | Op::BarOpt(_) | Op::ExplorerOpt(_) | Op::PictureScreen | Op::PictureFit | Op::LiveScreen | Op::DnsAdapter | Op::DnsPreset | Op::IpMode)
        || (matches!(op, Op::Topology) && display::connected() > 1)
}

/// The values a list offers and the index of the current one. None when there is nothing to choose.
pub(crate) fn choices(op: Op) -> Option<(Vec<String>, Option<usize>)> {
    let list = match op {
        Op::UiLang => (LANGS.iter().map(|l| l.name().to_string()).collect(), LANGS.iter().position(|l| *l == lang!())),
        Op::CalMode => {
            use winrust_common::jalali::CalendarMode;
            let modes = [CalendarMode::Auto, CalendarMode::BothJalaliFirst, CalendarMode::Jalali, CalendarMode::BothGregFirst, CalendarMode::Gregorian];
            let labels = vec![
                tr!("rust_settings.calendar_mode_auto").to_string(),
                tr!("rust_settings.calendar_mode_both_jalali").to_string(),
                tr!("rust_settings.calendar_mode_jalali").to_string(),
                tr!("rust_settings.calendar_mode_both_greg").to_string(),
                tr!("rust_settings.calendar_mode_gregorian").to_string(),
            ];
            let cur = winrust_common::jalali::config().mode;
            (labels, modes.iter().position(|&m| m == cur))
        }
        Op::CalDigits => {
            let labels = vec![
                tr!("rust_settings.calendar_tristate_on").to_string(),
                tr!("rust_settings.calendar_tristate_off").to_string(),
            ];
            let idx = if winrust_common::jalali::config().persian_digits { 0 } else { 1 };
            (labels, Some(idx))
        }
        Op::CalClock | Op::CalExplorer => {
            use winrust_common::jalali::TriState;
            let states = [TriState::Auto, TriState::On, TriState::Off];
            let labels = vec![
                tr!("rust_settings.calendar_tristate_auto").to_string(),
                tr!("rust_settings.calendar_tristate_on").to_string(),
                tr!("rust_settings.calendar_tristate_off").to_string(),
            ];
            let cfg = winrust_common::jalali::config();
            let cur = if matches!(op, Op::CalClock) { cfg.clock_jalali } else { cfg.explorer_jalali };
            (labels, states.iter().position(|&s| s == cur))
        }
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
            if let Some(&hz) = display::rates_at(&modes, c).get(i) {
                if hz != c.hz && display::apply(display::Mode { hz, ..c }, false) {
                    confirm();
                }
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
        (Op::CalMode, _) => {
            use winrust_common::jalali::CalendarMode;
            let modes = [CalendarMode::Auto, CalendarMode::BothJalaliFirst, CalendarMode::Jalali, CalendarMode::BothGregFirst, CalendarMode::Gregorian];
            if let Some(&mode) = modes.get(i) {
                let mut cfg = winrust_common::jalali::config();
                cfg.mode = mode;
                winrust_common::jalali::set_config(cfg);
                let p = pages();
                APP.with_borrow_mut(|a| a.pages = p);
                unsafe { refresh_page(hwnd) };
            }
        }
        (Op::CalDigits, _) => {
            let mut cfg = winrust_common::jalali::config();
            cfg.persian_digits = i == 0;
            winrust_common::jalali::set_config(cfg);
            let p = pages();
            APP.with_borrow_mut(|a| a.pages = p);
            unsafe { refresh_page(hwnd) };
        }
        (Op::CalClock | Op::CalExplorer, _) => {
            use winrust_common::jalali::TriState;
            let states = [TriState::Auto, TriState::On, TriState::Off];
            if let Some(&st) = states.get(i) {
                let mut cfg = winrust_common::jalali::config();
                if matches!(op, Op::CalClock) {
                    cfg.clock_jalali = st;
                } else {
                    cfg.explorer_jalali = st;
                }
                winrust_common::jalali::set_config(cfg);
                let p = pages();
                APP.with_borrow_mut(|a| a.pages = p);
                unsafe { refresh_page(hwnd) };
            }
        }
        (Op::UiLang, _) => {
            if let Some(&l) = LANGS.get(i) {
                if l != lang!() {
                    let written = winrust_common::set_lang(l);
                    // the titles and rows of this window are read again right away; the other programs follow the broadcast
                    let p = pages(); // outside the borrow, as in refresh_page
                    APP.with_borrow_mut(|a| a.pages = p);
                    unsafe { refresh_page(hwnd) };
                    note(if written {
                        tr!("rust_settings.language_changed_in_every_winrust_progra")
                    } else {
                        tr!("rust_settings.only_this_window_switched_programdata_wi")
                    }.to_string());
                }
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
}

pub(crate) unsafe fn open_pick(hwnd: HWND, op: Op, row: usize, at: RECT) {
    let Some((items, cur)) = choices(op) else { return };
    let top = cur.unwrap_or(0).saturating_sub(PICK_MAX / 2).min(items.len().saturating_sub(PICK_MAX));
    APP.with_borrow_mut(|a| a.pick = Some(Pick { op, row, at, items, cur, hover: cur, top, t0: std::time::Instant::now() }));
    unsafe { SetFocus(hwnd) }; // its keys go to the list, not to a search field
    if winrust_common::motion::enabled() {
        unsafe { SetTimer(hwnd, 4, frame::frame_interval_ms(frame::display_refresh_hz(hwnd)), None) };
    }
}

/// Where the open list sits (device px), how many items show, and whether it opens downward from its row.
pub(crate) fn pick_geom(a: &App, cw: i32, ch: i32) -> Option<(RECT, usize, bool)> {
    let pk = a.pick.as_ref()?;
    let p = |v: i32| (v as f64 * (a.dpi as f64 / 96.0)) as i32;
    let n = pk.items.len().min(PICK_MAX);
    let at = pk.at;
    let (w, h) = ((at.right - at.left).clamp(p(200).min(cw), p(330)), p(12 + PICK_ROW * n as i32));
    let left = at.right - w;
    let down = at.bottom + h + p(12) <= ch || at.top - h < p(12);
    let top = if down { at.bottom + p(4) } else { at.top - h - p(4) };
    Some((RECT { left, top, right: left + w, bottom: top + h }, n, down))
}

/// The list item under (x, y), as an index into its items.
pub(crate) fn pick_item(a: &App, cw: i32, ch: i32, x: i32, y: i32) -> Option<usize> {
    let (r, n, _) = pick_geom(a, cw, ch)?;
    let row = a.dpi * PICK_ROW / 96;
    let pad = a.dpi * 6 / 96;
    (x >= r.left && x < r.right && y >= r.top + pad && y < r.top + pad + row * n as i32).then(|| a.pick.as_ref().unwrap().top + ((y - r.top - pad) / row) as usize)
}
