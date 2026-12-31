//! rust-settings: the Widgets page. Reads and saves the shared desktop widget settings
//! (%ProgramData%\WinRust\widgets.txt) and starts the desktop-widgets process when needed.

use super::*;
use std::path::PathBuf;
use winrust_common::widgets::{self, Cfg, Kind, FOCUS_MODES, SIZES, Units, ALL};
pub(crate) use crate::widgets_extra::{units_choices, units_text};

thread_local! {
    static CACHE: RefCell<Cfg> = RefCell::new(Cfg::default());
}

pub(crate) fn cached() -> Cfg {
    CACHE.with_borrow(Clone::clone)
}

fn put(c: Cfg) {
    CACHE.with_borrow_mut(|x| *x = c);
}

fn reload() -> Cfg {
    let c = widgets::load();
    put(c.clone());
    c
}

/// Where the installed desktop-widgets.exe is: beside this exe in a development build, else Program Files.
fn exe() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("desktop-widgets.exe"));
    if let Some(p) = beside.filter(|p| p.is_file()) {
        return Some(p);
    }
    let installed = PathBuf::from(winrust_common::launch::program_files_dir()).join("desktop-widgets").join("desktop-widgets.exe");
    installed.is_file().then_some(installed)
}

fn running() -> bool {
    unsafe { !FindWindowW(wide("WinRustWidgetsHost").as_ptr(), null()).is_null() }
}

fn ensure_running() {
    if running() {
        return;
    }
    if let Some(p) = exe() {
        let _ = winrust_common::launch::executable_args(&p, &[]);
    }
}

pub(crate) fn save(c: &Cfg) -> Result<(), String> {
    c.save().map_err(|e| e.to_string())?;
    put(c.clone());
    ensure_running();
    Ok(())
}

/// One row builder callback per widget (the row value functions take no arguments).
macro_rules! per_kind {
    ($( $on:ident, $size:ident => $k:ident; )+) => {
        $(
            fn $on() -> Option<bool> { Some(cached().get(Kind::$k).on) }
            fn $size() -> String { size_text(Kind::$k) }
        )+
    };
}

per_kind! {
    on_clock, size_clock => Clock;
    on_weather, size_weather => Weather;
    on_system, size_system => System;
    on_storage, size_storage => Storage;
    on_battery, size_battery => Battery;
    on_media, size_media => Media;
    on_calendar, size_calendar => Calendar;
    on_focus, size_focus => Focus;
    on_notes, size_notes => Notes;
    on_apps, size_apps => Apps;
    on_screentime, size_screentime => ScreenTime;
    on_cleanup, size_cleanup => Cleanup;
    on_github, size_github => GitHub;
    on_prayer, size_prayer => Prayer;
}

fn on_fns() -> [fn() -> Option<bool>; 14] {
    [on_clock, on_weather, on_system, on_storage, on_battery, on_media, on_calendar, on_focus, on_notes, on_apps, on_screentime, on_cleanup, on_github, on_prayer]
}

fn size_fns() -> [fn() -> String; 14] {
    [size_clock, size_weather, size_system, size_storage, size_battery, size_media, size_calendar, size_focus, size_notes, size_apps, size_screentime, size_cleanup, size_github, size_prayer]
}

fn size_index(kind: Kind) -> Option<usize> {
    let cur = cached().get(kind).size;
    SIZES.iter().position(|&s| s == cur)
}

fn size_text(kind: Kind) -> String {
    SIZES.get(size_index(kind).unwrap_or(0)).map_or(String::new(), |s| s.title().to_string())
}

fn location_text() -> String {
    cached().weather_location
}

/// The rows of the Widgets page: each widget has a show switch and a size picker; Weather adds its location and units.
pub(crate) fn rows() -> Vec<Row> {
    let cfg = reload();
    // Opening Settings with any widget enabled must bring the host up if it is not running yet.
    if cfg.widgets.iter().any(|w| w.on) {
        ensure_running();
    }
    let mut rows = vec![Row::Header(tr!("rust_settings.widget_desktop_widgets").into())];
    if exe().is_none() {
        rows.push(Row::Info(tr!("rust_settings.widget_component").into(), tr!("rust_settings.widget_not_installed").into()));
    }
    let (ons, sizes) = (on_fns(), size_fns());
    for (i, kind) in ALL.into_iter().enumerate() {
        rows.push(Row::Header(kind.title().into()));
        rows.push(Row::Switch(tr!("rust_settings.widget_show").into(), ons[i], Op::WidgetOn(kind)));
        rows.push(Row::Cycle(tr!("rust_settings.widget_size").into(), sizes[i], Op::WidgetSize(kind)));
        match kind {
            Kind::Weather => {
                rows.push(Row::Cycle(tr!("rust_settings.widget_location").into(), location_text, Op::WidgetLoc));
                rows.push(Row::Cycle(tr!("rust_settings.widget_temperature").into(), units_text, Op::WidgetUnits));
            }
            Kind::Clock => rows.push(Row::Switch(tr!("rust_settings.widget_k_24_hour_clock").into(), crate::widgets_extra::clock_24h_on, Op::WidgetClock24)),
            Kind::Focus => rows.push(Row::Cycle(tr!("rust_settings.widget_timer_mode").into(), focus_mode_text, Op::WidgetFocusMode)),
            Kind::Calendar => {
                rows.push(Row::Switch(tr!("rust_settings.widget_hijri_date").into(), crate::widgets_extra::calendar_hijri_on, Op::WidgetHijri));
                rows.push(Row::Switch(tr!("rust_settings.widget_show_week_numbers").into(), crate::widgets_extra::calendar_week_numbers_on, Op::WidgetWeekNumbers));
            }
            Kind::ScreenTime => rows.push(Row::Switch(tr!("rust_settings.widget_track_screen_time_opt_in_local_only").into(), screen_time_on, Op::WidgetScreenTime)),
            Kind::GitHub => {
                rows.push(Row::Switch(tr!("rust_settings.widget_show_github_activity_opt_in").into(), github_on, Op::WidgetGithub));
                rows.push(Row::Cycle(tr!("rust_settings.widget_github_username").into(), github_user_text, Op::WidgetGithubUser));
            }
            Kind::Prayer => {
                rows.push(Row::Cycle(tr!("rust_settings.widget_coordinates_latitude_longitude").into(), prayer_coords_text, Op::WidgetPrayerCoords));
                rows.push(Row::Cycle(tr!("rust_settings.widget_calculation_method").into(), crate::widgets_extra::prayer_method_text, Op::WidgetPrayerMethod));
            }
            _ => {}
        }
    }
    rows.push(Row::Header(tr!("rust_settings.widget_layout").into()));
    rows.push(Row::Switch(tr!("rust_settings.widget_widget_labels").into(), crate::widgets_extra::labels_on, Op::WidgetLabels));
    rows.push(Row::Item(tr!("rust_settings.widget_reset_widget_layout").into(), tr!("rust_settings.widget_default").into(), Cmd::WidgetsReset));
    rows
}

/// Flip one widget's Show switch and save the file (the running widgets follow the broadcast).
pub(crate) fn toggle(kind: Kind) -> Result<(), String> {
    let mut c = widgets::load();
    let on = c.get(kind).on;
    c.get_mut(kind).on = !on;
    save(&c)
}

/// Pick a size of a widget by index into `SIZES`.
pub(crate) fn set_size_index(kind: Kind, i: usize) -> Result<(), String> {
    let Some(&sz) = SIZES.get(i) else { return Ok(()) };
    let mut c = widgets::load();
    if c.get(kind).size != sz {
        c.get_mut(kind).size = sz;
        save(&c)?;
    }
    Ok(())
}

/// Pick Celsius or Fahrenheit by index.
pub(crate) fn set_units_index(i: usize) -> Result<(), String> {
    let u = match i {
        1 => Units::Fahrenheit,
        _ => Units::Celsius,
    };
    let mut c = widgets::load();
    if c.weather_units != u {
        c.weather_units = u;
        save(&c)?;
    }
    Ok(())
}

/// Save the Weather widget's place name; empty or over 80 characters is refused.
pub(crate) fn set_location(text: &str) -> Result<(), String> {
    let v: String = text.chars().filter(|c| !c.is_control()).collect();
    let v = v.trim();
    if v.is_empty() || v.chars().count() > 80 {
        return Err(tr!("rust_settings.widget_location_1_to_80_characters").into());
    }
    let mut c = widgets::load();
    if c.weather_location != v {
        c.weather_location = v.to_string();
        save(&c)?;
    }
    Ok(())
}

fn focus_mode_text() -> String { cached().focus_mode.title().to_string() }

fn focus_index() -> Option<usize> { let cur = cached().focus_mode; FOCUS_MODES.iter().position(|&m| m == cur) }

/// Focus timer mode choices for the picker of `Op::WidgetFocusMode`.
pub(crate) fn focus_choices() -> (Vec<String>, Option<usize>) {
    (FOCUS_MODES.iter().map(|m| m.title().to_string()).collect(), focus_index())
}

pub(crate) fn set_focus_index(i: usize) -> Result<(), String> {
    let Some(&m) = FOCUS_MODES.get(i) else { return Ok(()) };
    let mut c = widgets::load();
    if c.focus_mode != m {
        c.focus_mode = m;
        save(&c)?;
    }
    Ok(())
}

fn screen_time_on() -> Option<bool> { Some(cached().screen_time) }

fn github_on() -> Option<bool> { Some(cached().github_enabled) }

fn github_user_text() -> String {
    let u = cached().github_user;
    if u.is_empty() { tr!("rust_settings.widget_not_set").to_string() } else { u }
}

fn prayer_coords_text() -> String { let c = cached(); format!("{:.4}, {:.4}", c.prayer_lat_e4 as f64 / 10_000.0, c.prayer_lon_e4 as f64 / 10_000.0) }

pub(crate) fn toggle_screen_time() -> Result<(), String> {
    let mut c = widgets::load();
    c.screen_time = !c.screen_time;
    save(&c)
}

pub(crate) fn toggle_github() -> Result<(), String> {
    let mut c = widgets::load();
    c.github_enabled = !c.github_enabled;
    save(&c)
}

/// Saves the GitHub username; empty clears it, only letters, digits and hyphens are accepted.
pub(crate) fn set_github_user(text: &str) -> Result<(), String> {
    let v = text.trim();
    if !v.is_empty() && (v.len() > 39 || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
        return Err(tr!("rust_settings.widget_github_username_letters_digits_and_hyphen_up_to_39").into());
    }
    let mut c = widgets::load();
    if c.github_user != v {
        c.github_user = v.to_string();
        save(&c)?;
    }
    Ok(())
}

/// Parses "latitude, longitude" and saves the prayer coordinates.
pub(crate) fn set_prayer_coords(text: &str) -> Result<(), String> {
    let parts: Vec<&str> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
    let parsed = if parts.len() == 2 { Some((parts[0].parse::<f64>(), parts[1].parse::<f64>())) } else { None };
    let (lat, lon) = match parsed {
        Some((Ok(a), Ok(b))) if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) => (a, b),
        _ => return Err(tr!("rust_settings.widget_coordinates_latitude_90_90_longitude_180_180").into()),
    };
    let (la, lo) = ((lat * 10_000.0).round() as i32, (lon * 10_000.0).round() as i32);
    let mut c = widgets::load();
    if c.prayer_lat_e4 != la || c.prayer_lon_e4 != lo {
        c.prayer_lat_e4 = la;
        c.prayer_lon_e4 = lo;
        save(&c)?;
    }
    Ok(())
}

/// Default grid cells and sizes, keeping which widgets are shown and the weather preferences.
fn reset_of(c: Cfg) -> Cfg {
    let d = Cfg::default();
    let mut out = c;
    for kind in ALL {
        let st = out.get_mut(kind);
        let def = d.get(kind);
        (st.size, st.col, st.row, st.free, st.fx, st.fy) = (def.size, def.col, def.row, def.free, def.fx, def.fy);
        out.monitor_keys[kind.index()].clear();
    }
    out
}

/// Reset every widget to the default layout and save.
pub(crate) fn reset_layout() -> Result<(), String> {
    let c = reset_of(widgets::load());
    save(&c)
}

/// Size choices for the picker of `Op::WidgetSize`.
pub(crate) fn size_choices(kind: Kind) -> (Vec<String>, Option<usize>) {
    (SIZES.iter().map(|s| s.title().to_string()).collect(), size_index(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resetting_layout_keeps_visibility_and_weather() {
        let mut c = Cfg::default();
        c.get_mut(Kind::Clock).size = winrust_common::widgets::Size::Tall;
        c.get_mut(Kind::Clock).col = 5;
        c.get_mut(Kind::Clock).free = true;
        c.get_mut(Kind::Storage).on = false;
        c.weather_location = "Казань".into();
        c.weather_units = Units::Fahrenheit;
        let r = reset_of(c);
        assert_eq!(r.get(Kind::Clock).size, Cfg::default().get(Kind::Clock).size);
        assert_eq!((r.get(Kind::Clock).col, r.get(Kind::Clock).free), (0, false));
        assert!(!r.get(Kind::Storage).on);
        assert_eq!((r.weather_location.as_str(), r.weather_units), ("Казань", Units::Fahrenheit));
    }
}
