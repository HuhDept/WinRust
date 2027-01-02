//! rust-settings: the current values shown as text.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;


mod picker;
pub(super) use picker::{choose, listed, open_pick, pick_geom, pick_item};

pub(super) fn lang_text() -> String {
    lang!().name().to_string()
}

pub(super) fn is_on(val: Option<u32>, on_when: u32, default: u32) -> bool {
    val.unwrap_or(default) == on_when
}

pub(super) fn os_name(product: &str, build: u32) -> String {
    // the registry still says "Windows 10" on Windows 11
    if build >= 22000 { product.replace("Windows 10", "Windows 11") } else { product.to_string() }
}

pub(super) fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
}

/// The page a name or an ms-settings: address points at; the first page when nothing matches or the page is hidden.
pub(super) fn page_for(arg: &str) -> usize {
    page_for_with(arg, topbar_installed())
}

pub(super) fn page_for_with(arg: &str, has_topbar: bool) -> usize {
    let a = arg.to_ascii_lowercase();
    if a.contains("easeofaccess") || a.contains("accessibility") { return ACCESS_PAGE; }
    // "ms-settings:defaultapps" also contains another page's word "apps"
    if a.contains("defaultapps") {
        return DEFAULT_APPS_PAGE;
    }
    // "winrust-update://..." and "ms-settings:winrust-updates" also contain Windows Update's word "update"
    if a.contains("winrust") {
        return WINRUST_UPDATE_PAGE;
    }
    if a.contains("personalization-background") || a.contains("lockscreen") {
        return WALL_PAGE; // "personalization-background" also says "personal"
    }
    let idx = PAGE_KEYS.iter().position(|ks| ks.iter().any(|k| a.contains(k))).unwrap_or(0);
    if page_visible_with(idx, has_topbar) { idx } else { 0 }
}

pub(super) fn res_text() -> String {
    display::current().map_or("?".into(), |m| format!("{} x {}", m.w, m.h))
}

pub(super) fn hz_text() -> String {
    display::current().map_or("?".into(), |m| format!("{} Hz", m.hz))
}

pub(super) fn monitor_text() -> String {
    match display::monitor_info() {
        Some((n, total, name, _)) if total > 1 => format!("{n}/{total} · {name}"),
        Some((_, _, name, _)) => name,
        None => "?".into(),
    }
}

pub(super) fn topo_text() -> String {
    if display::connected() < 2 {
        return tr!("rust_settings.single_display").into();
    }
    display::topology().map_or("?".into(), |t| topo_name(t).into())
}

pub(super) fn topo_name(t: display::Topo) -> &'static str {
    use display::Topo::*;
    match t {
        Extend => tr!("rust_settings.extend"),
        Duplicate => tr!("rust_settings.duplicate"),
        PcOnly => tr!("rust_settings.pc_screen_only"),
        SecondOnly => tr!("rust_settings.second_screen_only"),
    }
}

pub(super) fn primary_text() -> String {
    match display::monitor_info() {
        Some((_, _, _, true)) => tr!("rust_settings.this_is_the_main_display").into(),
        Some(_) => tr!("rust_settings.make_main").into(),
        None => "?".into(),
    }
}

pub(super) fn scale_text() -> String {
    display::scale().map_or("?".into(), |p| format!("{p}%"))
}

/// The HDR switch: None (drawn disabled) when the display cannot do HDR.
pub(super) fn hdr_on() -> Option<bool> {
    display::hdr()
}

/// Adaptive brightness switch: None (drawn disabled) when no ambient light sensor is present.
pub(super) fn adaptive_brightness_on() -> Option<bool> {
    (bright::has_light_sensor() == Some(true)).then(winrust_common::adaptive_brightness::get).flatten()
}

thread_local! {
    // (read at, selected display, the switch): the row is painted on every hover frame, the display list need not be read each time
    static BAR_HERE: std::cell::Cell<Option<(std::time::Instant, usize, Option<bool>)>> = const { std::cell::Cell::new(None) };
}

/// The taskbar switch of the selected display: None (drawn disabled) on the display that hosts topbar's main
/// bar (the Windows main display, or the "Bar's monitor" choice), which always keeps its bar.
pub(super) fn bar_here_on() -> Option<bool> {
    let sel = display::selected_index();
    if let Some(c) = BAR_HERE.get().filter(|c| c.1 == sel && c.0.elapsed().as_millis() < 500) {
        return c.2;
    }
    let on = if display::selected_hosts_bar() {
        None
    } else {
        display::selected_key().map(|k| !winrust_common::bar_displays::listed(&winrust_common::bar_displays::list(), &k))
    };
    BAR_HERE.set(Some((std::time::Instant::now(), sel, on)));
    on
}

/// The switch was flipped: read it again at the next paint.
pub(crate) fn bar_here_changed() {
    BAR_HERE.set(None);
}

pub(super) fn orient_text() -> String {
    display::orientation().and_then(|o| orient_names().get(o as usize).copied()).unwrap_or("?").into()
}

pub(super) fn orient_names() -> [&'static str; 4] {
    [tr!("rust_settings.landscape"), tr!("rust_settings.portrait"), tr!("rust_settings.landscape_flipped"), tr!("rust_settings.portrait_flipped")]
}

/// "72%", a dash when there is no value.
pub(super) fn percent_text(v: Option<f32>) -> String {
    v.map_or("—".into(), |v| format!("{}%", (v * 100.0).round() as u32))
}

pub(super) fn brightness_text() -> &'static str {
    tr!("rust_settings.brightness")
}

pub(super) fn out_dev_text() -> String {
    audio::default_name(false)
}

pub(super) fn in_dev_text() -> String {
    audio::default_name(true)
}

pub(super) fn bt_on() -> Option<bool> {
    bt::state().bt
}

pub(super) fn air_on() -> Option<bool> {
    bt::state().air
}

pub(super) fn hot_on() -> Option<bool> {
    hotspot::state().on
}

pub(super) fn hot_name() -> String {
    hotspot::state().ssid
}

pub(super) fn hot_pass() -> String {
    hotspot::state().pass
}

/// The Wi-Fi switch: None (drawn disabled) without an adapter or with the hardware switch off.
pub(super) fn radio_on() -> Option<bool> {
    RADIO.get().filter(|r| r.1).map(|r| r.0)
}

pub(super) fn sound_muted() -> Option<bool> {
    audio::muted(false)
}

pub(super) fn mic_muted() -> Option<bool> {
    audio::muted(true)
}
