use super::*;

use super::system::{HOT, read_hotspot};
use super::vpn::{VPN_BUSY, read_vpn};

static WIFI_RADIO: AtomicI8 = AtomicI8::new(-2);
static BT: AtomicI8 = AtomicI8::new(-2);
static AIR: AtomicI8 = AtomicI8::new(-2);
// A radio was switched off by its own tile: with every radio off that is not airplane mode, until one is on again (#4501).
static OFF_ALONE: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
// Windows refused the last switch: "let apps control device radios" is off, so the radio never moved (#933).
static DENIED: AtomicBool = AtomicBool::new(false);

pub(super) fn radios() -> Vec<Radio> {
    // the worker threads run WinRT calls: without COM on the thread they fail at once and no radio is ever found
    unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
    let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default()
}

/// Reads the radios again (one thread at a time). Media refreshes on its own worker so a stalled WinRT radio broker
/// when elevated never blocks media detection (#4711).
pub fn refresh() {
    super::refresh_media();
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let started = crate::shared::spawn(|| {
        let rs = radios();
        let on = |r: &Radio| r.State().is_ok_and(|s| s == RadioState::On);
        let wifi: Vec<_> = rs.iter().filter(|r| r.Kind().is_ok_and(|k| k == RadioKind::WiFi)).collect();
        WIFI_RADIO.store(if wifi.is_empty() { -1 } else { wifi.iter().any(|r| on(r)) as i8 }, Relaxed);
        let bt: Vec<_> = rs.iter().filter(|r| r.Kind().is_ok_and(|k| k == RadioKind::Bluetooth)).collect();
        BT.store(if bt.is_empty() { -1 } else { bt.iter().any(|r| on(r)) as i8 }, Relaxed);
        let any_on = rs.iter().any(on);
        if any_on {
            OFF_ALONE.store(false, Relaxed);
        }
        AIR.store(airplane_state(rs.is_empty(), any_on, OFF_ALONE.load(Relaxed)), Relaxed);
        read_hotspot();
        if !VPN_BUSY.load(Relaxed) {
            read_vpn();
        }
        BUSY.store(false, Relaxed);
        crate::fly::radios_changed();
    });
    if !started {
        BUSY.store(false, Relaxed);
    }
}

/// Whether Windows refused the last radio switch, and forgets it: the panel reports it once. The panel also calls it when it
/// opens, to drop a refusal that arrived while no panel was open to show it.
pub fn take_radio_denied() -> bool {
    DENIED.swap(false, Relaxed)
}

pub fn wifi_radio() -> Option<bool> {
    match WIFI_RADIO.load(Relaxed) {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn bluetooth() -> Option<bool> {
    match BT.load(Relaxed) {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn airplane() -> Option<bool> {
    match AIR.load(Relaxed) {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub(super) fn wifi_available(wlan_iface: Option<bool>, radio_state: i8) -> bool {
    if wlan_iface == Some(true) || radio_state >= 0 {
        return true;
    }
    if wlan_iface == Some(false) && radio_state <= -1 {
        return false;
    }
    radio_state != -1
}

pub(super) fn bluetooth_available(bt_state: i8) -> bool {
    bt_state != -1
}

pub(super) fn airplane_available(air_state: i8) -> bool {
    air_state != -1
}

/// Airplane mode as the tile shows it: -1 without radios, else 1 when all are off and none was switched off by its own tile.
pub(super) fn airplane_state(no_radios: bool, any_on: bool, off_alone: bool) -> i8 {
    if no_radios { -1 } else { (!any_on && !off_alone) as i8 }
}

pub(super) fn hotspot_available(has_wifi: bool, has_bluetooth: bool, hot_state: i8) -> bool {
    has_wifi || has_bluetooth || hot_state >= 0
}

pub fn has_wifi() -> bool {
    wifi_available(crate::wlan_present(), WIFI_RADIO.load(Relaxed))
}

pub fn has_bluetooth() -> bool {
    bluetooth_available(BT.load(Relaxed))
}

pub fn has_airplane() -> bool {
    airplane_available(AIR.load(Relaxed))
}

pub fn has_hotspot() -> bool {
    hotspot_available(has_wifi(), has_bluetooth(), HOT.load(Relaxed))
}

/// Switches Bluetooth, or airplane mode (everything off; back from it Wi-Fi and Bluetooth come on).
pub fn set(air: bool, on: bool) {
    if air {
        OFF_ALONE.store(false, Relaxed);
        AIR.store(on as i8, Relaxed); // the tile follows the click at once; refresh() corrects it
    } else {
        BT.store(on as i8, Relaxed);
    }
    crate::shared::spawn(move || {
        let rs = radios();
        let hit = |r: &&Radio| {
            let kind = r.Kind().ok();
            if air { on || matches!(kind, Some(RadioKind::WiFi | RadioKind::Bluetooth)) } else { kind == Some(RadioKind::Bluetooth) }
        };
        let radio_on = if air { !on } else { on }; // airplane mode on: the radios go off
        let state = if radio_on { RadioState::On } else { RadioState::Off };
        // a refusal would otherwise make the tile snap back with nothing said
        DENIED.store(switch(rs.iter().filter(hit), state) == Some(false), Relaxed);
        if !air && !on {
            OFF_ALONE.store(true, Relaxed);
        }
        BUSY.store(false, Relaxed);
        refresh();
        if air { crate::fly::wifi_changed(); }
    });
}

/// Switches Wi-Fi through Windows' radio manager, like Settings does: the WLAN API alone cannot turn on a radio that airplane
/// mode or Settings switched off ("Wi-Fi is locked"). `fallback` runs when there is no Wi-Fi radio to ask or it refuses.
pub fn set_wifi(on: bool, fallback: impl FnOnce() + Send + 'static) {
    if WIFI_RADIO.load(Relaxed) >= 0 {
        WIFI_RADIO.store(on as i8, Relaxed); // the tile follows the click at once; refresh() corrects it
    }
    crate::shared::spawn(move || {
        let state = if on { RadioState::On } else { RadioState::Off };
        let res = switch(radios().iter().filter(|r| r.Kind().is_ok_and(|k| k == RadioKind::WiFi)), state);
        DENIED.store(res == Some(false), Relaxed);
        if res != Some(true) {
            fallback();
        }
        if !on {
            OFF_ALONE.store(true, Relaxed);
        }
        refresh();
        crate::fly::wifi_changed();
    });
}
// ---- energy saver ----
