//! The status modules (network, volume, battery): which icon and color a state shows, and how the wheel moves the
//! volume. Pure, tested; reading the system is in `modules::sys`.
//!
//! Icons are code points of the Windows icon font (Segoe Fluent Icons on Windows 11, Segoe MDL2 Assets on Windows 10;
//! both use the same points for these glyphs). The renderer picks whichever is installed.

use crate::link::Link;
use crate::scene::Paint;

pub const WIFI_1: char = '\u{E872}';
pub const WIFI_2: char = '\u{E873}';
pub const WIFI_3: char = '\u{E874}';
pub const WIFI_FULL: char = '\u{E701}';
pub const ETHERNET: char = '\u{E839}';
pub const MUTE: char = '\u{E74F}';
pub const VOLUME_1: char = '\u{E993}';
pub const VOLUME_2: char = '\u{E994}';
pub const VOLUME_3: char = '\u{E995}';
/// Battery0 .. Battery9 are consecutive from here; Battery10 (full) is `BATTERY_FULL`.
pub const BATTERY_0: u32 = 0xE850;
pub const BATTERY_FULL: char = '\u{E83F}';
/// MobBatteryCharging0 .. MobBatteryCharging10 are consecutive from here.
pub const BATTERY_CHARGING_0: u32 = 0xEBAB;

/// A battery at or below this percent, not charging, shows in the danger color.
pub const BATTERY_LOW: u32 = 15;
/// Percent per wheel notch on the volume pill.
pub const VOLUME_STEP: i32 = 2;

/// Signal bars for a Wi-Fi quality of `q` percent.
pub fn wifi_glyph(q: i32) -> char {
    match q {
        75.. => WIFI_FULL,
        50..=74 => WIFI_3,
        25..=49 => WIFI_2,
        _ => WIFI_1,
    }
}

/// The network pill's icon: the connection in use (see `link`). Red without internet, dimmed when offline.
pub fn network_icon(l: Link) -> (char, Paint) {
    match l {
        Link::Wifi(q) => (wifi_glyph(q), Paint::Primary),
        Link::NoInternet(q) => (wifi_glyph(q), Paint::Danger),
        Link::Cable => (ETHERNET, Paint::Primary),
        Link::Offline => (WIFI_FULL, Paint::Muted),
    }
}

/// The volume pill's icon; `level` None when there is no output device.
pub fn volume_icon(level: Option<u32>, muted: bool) -> (char, Paint) {
    match level {
        None => (MUTE, Paint::Muted),
        Some(_) if muted => (MUTE, Paint::Muted),
        Some(0) => (MUTE, Paint::Primary),
        Some(1..=33) => (VOLUME_1, Paint::Primary),
        Some(34..=66) => (VOLUME_2, Paint::Primary),
        Some(_) => (VOLUME_3, Paint::Primary),
    }
}

/// The battery pill's icon: tenths of the charge, the charging variant on power.
pub fn battery_icon(percent: u32, charging: bool) -> (char, Paint) {
    let p = percent.min(100);
    let tenth = (p + 5) / 10; // 0..=10, rounded
    if charging {
        (char::from_u32(BATTERY_CHARGING_0 + tenth).unwrap_or(BATTERY_FULL), Paint::Success)
    } else {
        let glyph = if tenth >= 10 { BATTERY_FULL } else { char::from_u32(BATTERY_0 + tenth).unwrap_or(BATTERY_FULL) };
        (glyph, if p <= BATTERY_LOW { Paint::Danger } else { Paint::Primary })
    }
}

/// The volume after a wheel turn of `delta` (120 per notch, negative toward the user), in 0..=100.
pub fn volume_after_wheel(current: u32, delta: i32) -> u32 {
    let notches = delta as f32 / 120.0;
    let step = (notches * VOLUME_STEP as f32).round() as i32;
    // A fine-grained wheel (touchpad) still moves at least one percent.
    let step = if step == 0 && delta != 0 { delta.signum() } else { step };
    (current as i32 + step).clamp(0, 100) as u32
}

/// `42%`
pub fn percent_text(p: u32) -> String {
    format!("{p}%")
}

#[cfg(windows)]
pub mod sys {
    //! Reading and changing the system for the status modules. Mirrors topbar's `status.rs`, including its fixes:
    //! the volume follows the default device as it changes (#360), a cable in use outranks a connected Wi-Fi (#555),
    //! Wi-Fi without the location permission still counts as Wi-Fi (#174), wlanapi.dll may be missing (#390), and
    //! the connectivity hint is looked up at run time for Windows before 2004 (#318).

    use super::*;
    use crate::link::link;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HANDLE, HMODULE};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry, IF_TYPE_IEEE80211, MIB_IFROW};
    use windows::Win32::NetworkManagement::WiFi::{
        WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory,
        WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected, wlan_intf_opcode_current_connection,
    };
    use windows::Win32::Networking::WinSock::{
        NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess,
        NetworkConnectivityLevelHintInternetAccess,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::core::{s, w};

    /// What the status pills show, read once per tick.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Status {
        pub network: Option<Link>,
        /// Percent and mute; None without an output device.
        pub volume: Option<(u32, bool)>,
        /// Percent and charging; None on a PC without a battery.
        pub battery: Option<(u32, bool)>,
    }

    /// Long-lived handles: the audio enumerator and endpoint, the WLAN client.
    #[derive(Default)]
    pub struct Devices {
        audio: Option<IMMDeviceEnumerator>,
        /// The default output's id and its volume control.
        endpoint: Option<(String, IAudioEndpointVolume)>,
        wlan: Option<HANDLE>,
    }

    impl Devices {
        pub fn read(&mut self, want_network: bool, want_volume: bool, want_battery: bool) -> Status {
            Status {
                network: want_network.then(|| self.network()),
                volume: if want_volume { self.volume() } else { None },
                battery: if want_battery { battery() } else { None },
            }
        }

        /// The volume control of the device that plays now: the default is compared on every call (cheap), so
        /// headphones that connect take over at once.
        fn endpoint(&mut self) -> Option<IAudioEndpointVolume> {
            if self.audio.is_none() {
                // SAFETY: COM is initialized on this thread (win::run).
                self.audio = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
            }
            let en = self.audio.as_ref()?;
            // SAFETY: a live enumerator.
            let Ok(dev) = (unsafe { en.GetDefaultAudioEndpoint(eRender, eConsole) }) else {
                // the audio service restarted, or no output: a new enumerator next time
                self.audio = None;
                self.endpoint = None;
                return None;
            };
            let id = winrust_common::audio::dev_id(&dev)?;
            if self.endpoint.as_ref().is_none_or(|(cur, _)| *cur != id) {
                // SAFETY: a live device; no activation parameters.
                let ep = unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.ok()?;
                self.endpoint = Some((id, ep));
            }
            self.endpoint.as_ref().map(|(_, ep)| ep.clone())
        }

        pub fn volume(&mut self) -> Option<(u32, bool)> {
            let ep = self.endpoint()?;
            // SAFETY: a live endpoint.
            let v = unsafe { Some(((ep.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u32, ep.GetMute().ok()?.as_bool())) };
            if v.is_none() {
                self.endpoint = None; // device gone: look it up again next time
            }
            v
        }

        /// Sets the volume (0..=100); 0 also mutes, since some drivers still play at 0 (#340).
        pub fn set_volume(&mut self, v: u32) {
            if let Some(ep) = self.endpoint() {
                // SAFETY: a live endpoint; no event context.
                unsafe {
                    let _ = ep.SetMasterVolumeLevelScalar(v.min(100) as f32 / 100.0, std::ptr::null());
                    let _ = ep.SetMute(v == 0, std::ptr::null());
                }
            }
        }

        /// The volume a wheel turn of `delta` leads to, from the device itself (not the last tick).
        pub fn wheel_volume(&mut self, delta: i32) {
            if let Some((now, _)) = self.volume() {
                self.set_volume(volume_after_wheel(now, delta));
            }
        }

        pub fn toggle_mute(&mut self) {
            if let Some(ep) = self.endpoint() {
                // SAFETY: a live endpoint; no event context.
                unsafe {
                    if let Ok(m) = ep.GetMute() {
                        let _ = ep.SetMute(!m.as_bool(), std::ptr::null());
                    }
                }
            }
        }

        fn network(&mut self) -> Link {
            link(self.wifi_quality(), online(), wired_in_use())
        }

        /// The signal of the connected Wi-Fi interface, 0..100; -1 when none is connected.
        fn wifi_quality(&mut self) -> i32 {
            if !winrust_common::wlan_api() {
                return -1; // no wlanapi.dll (Windows Server without the WLAN service): never call into it
            }
            let h = match self.wlan {
                Some(h) => h,
                None => {
                    let (mut ver, mut h) = (0u32, HANDLE::default());
                    // SAFETY: out values outlive the call.
                    if unsafe { WlanOpenHandle(2, None, &mut ver, &mut h) } != 0 {
                        return -1;
                    }
                    self.wlan = Some(h);
                    h
                }
            };
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            // SAFETY: an open handle; the list is freed below.
            if unsafe { WlanEnumInterfaces(h, None, &mut list) } != 0 || list.is_null() {
                // stale handle (service restarted): reopen next time
                // SAFETY: our own handle.
                unsafe { WlanCloseHandle(h, None) };
                self.wlan = None;
                return -1;
            }
            let mut q = -1;
            // SAFETY: the list from WlanEnumInterfaces holds dwNumberOfItems entries; each query result is freed.
            unsafe {
                let l = &*list;
                let items = std::slice::from_raw_parts(l.InterfaceInfo.as_ptr(), l.dwNumberOfItems as usize);
                for ifc in items {
                    if ifc.isState != wlan_interface_state_connected {
                        continue;
                    }
                    let (mut size, mut data) = (0u32, std::ptr::null_mut::<c_void>());
                    let r = WlanQueryInterface(h, &ifc.InterfaceGuid, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None);
                    if r == 0 && !data.is_null() {
                        q = q.max((*(data as *const WLAN_CONNECTION_ATTRIBUTES)).wlanAssociationAttributes.wlanSignalQuality as i32);
                        WlanFreeMemory(data);
                    } else {
                        // the details need the location permission (Windows 11 24H2): still Wi-Fi, never "cable" (#174)
                        q = q.max(100);
                    }
                }
                WlanFreeMemory(list as *const c_void);
            }
            q
        }
    }

    impl Drop for Devices {
        fn drop(&mut self) {
            if let Some(h) = self.wlan.take() {
                // SAFETY: our own handle.
                unsafe { WlanCloseHandle(h, None) };
            }
        }
    }

    /// Windows' own verdict on internet access (the one its tray icon shows). A failed call counts as online: never
    /// "no internet" on a guess.
    fn online() -> bool {
        type Hint = unsafe extern "system" fn(*mut NL_NETWORK_CONNECTIVITY_HINT) -> u32;
        static HINT: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
        // looked up at run time: before Windows 10 2004 a static import stops the program from loading (#318)
        let f = *HINT.get_or_init(|| {
            // SAFETY: system DLL by name; the procedure name is a static C string.
            unsafe {
                let m = LoadLibraryExW(w!("iphlpapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).unwrap_or(HMODULE::default());
                GetProcAddress(m, s!("GetNetworkConnectivityHint")).map(|p| p as usize)
            }
        });
        let Some(f) = f else { return true };
        let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
        // SAFETY: the address of GetNetworkConnectivityHint, which has this signature; `hint` outlives the call.
        let ok = unsafe { std::mem::transmute::<usize, Hint>(f)(&mut hint) } == 0;
        !ok || hint.ConnectivityLevel == NetworkConnectivityLevelHintInternetAccess
            || hint.ConnectivityLevel == NetworkConnectivityLevelHintConstrainedInternetAccess
    }

    /// True when the interface that carries the default route is not Wi-Fi (#555).
    fn wired_in_use() -> bool {
        let mut idx = 0u32;
        // SAFETY: out value outlives the call. No route at all: keep the Wi-Fi reading rather than claim a cable.
        if unsafe { GetBestInterface(0, &mut idx) } != 0 {
            return false;
        }
        let mut row = MIB_IFROW { dwIndex: idx, ..Default::default() };
        // SAFETY: `row` outlives the call.
        unsafe { GetIfEntry(&mut row) == 0 && row.dwType != IF_TYPE_IEEE80211 }
    }

    /// Charge and charging; None without a battery (flag 128) or with an unknown charge (255).
    fn battery() -> Option<(u32, bool)> {
        let mut p = SYSTEM_POWER_STATUS::default();
        // SAFETY: `p` outlives the call.
        unsafe { GetSystemPowerStatus(&mut p) }.ok()?;
        if p.BatteryFlag & 128 != 0 || p.BatteryLifePercent > 100 {
            return None;
        }
        // AC line on (1) and not full counts as charging; the flag 8 says so directly.
        let charging = p.BatteryFlag & 8 != 0 || (p.ACLineStatus == 1 && p.BatteryLifePercent < 100);
        Some((u32::from(p.BatteryLifePercent), charging))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_bars_follow_signal() {
        assert_eq!(wifi_glyph(100), WIFI_FULL);
        assert_eq!(wifi_glyph(60), WIFI_3);
        assert_eq!(wifi_glyph(30), WIFI_2);
        assert_eq!(wifi_glyph(5), WIFI_1);
    }

    #[test]
    fn network_states() {
        assert_eq!(network_icon(Link::Wifi(90)), (WIFI_FULL, Paint::Primary));
        assert_eq!(network_icon(Link::NoInternet(90)).1, Paint::Danger);
        assert_eq!(network_icon(Link::Cable), (ETHERNET, Paint::Primary));
        assert_eq!(network_icon(Link::Offline).1, Paint::Muted);
    }

    #[test]
    fn volume_levels() {
        assert_eq!(volume_icon(None, false), (MUTE, Paint::Muted));
        assert_eq!(volume_icon(Some(80), true), (MUTE, Paint::Muted));
        assert_eq!(volume_icon(Some(0), false), (MUTE, Paint::Primary));
        assert_eq!(volume_icon(Some(20), false).0, VOLUME_1);
        assert_eq!(volume_icon(Some(50), false).0, VOLUME_2);
        assert_eq!(volume_icon(Some(100), false).0, VOLUME_3);
    }

    #[test]
    fn battery_levels() {
        assert_eq!(battery_icon(100, false), (BATTERY_FULL, Paint::Primary));
        assert_eq!(battery_icon(96, false).0, BATTERY_FULL);
        assert_eq!(battery_icon(54, false).0, '\u{E855}');
        assert_eq!(battery_icon(12, false), ('\u{E851}', Paint::Danger));
        assert_eq!(battery_icon(0, false).0, '\u{E850}');
        assert_eq!(battery_icon(50, true), ('\u{EBB0}', Paint::Success));
        assert_eq!(battery_icon(100, true).0, '\u{EBB5}');
        assert_eq!(battery_icon(250, false).0, BATTERY_FULL, "bad readings are clamped");
    }

    #[test]
    fn wheel_moves_volume() {
        assert_eq!(volume_after_wheel(50, 120), 52);
        assert_eq!(volume_after_wheel(50, -240), 46);
        assert_eq!(volume_after_wheel(99, 120), 100);
        assert_eq!(volume_after_wheel(1, -120), 0);
        assert_eq!(volume_after_wheel(50, 10), 51, "a touchpad's small step still moves");
        assert_eq!(volume_after_wheel(50, -10), 49);
        assert_eq!(volume_after_wheel(50, 0), 50);
    }

    #[test]
    fn percent() {
        assert_eq!(percent_text(7), "7%");
    }
}
