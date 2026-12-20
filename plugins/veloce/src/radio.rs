//! What the quick settings flyout reads and switches besides the volume: the radios (Windows.Devices.Radios, as
//! topbar's quick settings and WinRust Settings do), the Wi-Fi networks in range (WLAN API) and the panel's brightness
//! (the `\\.\LCD` driver, as topbar does). Radio and WLAN calls wait, so they run on a thread; the flyout reads the
//! cached answer once a second.

use crate::quick::{Found, Tile, rank_networks};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI8, Ordering::Relaxed};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS,
    WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanConnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanOpenHandle, WlanScan, dot11_BSS_type_any, wlan_connection_mode_profile,
};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::core::{GUID, HSTRING, PCWSTR, w};
use winrust_common::radios::switch;

// -2 not read yet, -1 no such radio, 0 off, 1 on
static WIFI: AtomicI8 = AtomicI8::new(-2);
static BT: AtomicI8 = AtomicI8::new(-2);
static AIR: AtomicI8 = AtomicI8::new(-2);
static BUSY: AtomicBool = AtomicBool::new(false);
static NETWORKS: Mutex<Vec<Found>> = Mutex::new(Vec::new());

fn radios() -> Vec<Radio> {
    // SAFETY: this worker thread's own apartment; WinRT calls fail at once without one.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default()
}

fn kind_is(r: &Radio, k: RadioKind) -> bool {
    r.Kind().is_ok_and(|x| x == k)
}

/// Reads the radios and the networks again, on a thread (one at a time). `scan` asks the adapters to look for
/// networks first; the list then fills in on a later read.
pub fn refresh(scan: bool) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("radios".into()).spawn(move || {
        let rs = radios();
        let on = |r: &Radio| r.State().is_ok_and(|s| s == RadioState::On);
        let state = |k: RadioKind| {
            let of: Vec<&Radio> = rs.iter().filter(|r| kind_is(r, k)).collect();
            if of.is_empty() { -1 } else { of.iter().any(|r| on(r)) as i8 }
        };
        WIFI.store(state(RadioKind::WiFi), Relaxed);
        BT.store(state(RadioKind::Bluetooth), Relaxed);
        AIR.store(if rs.is_empty() { -1 } else { rs.iter().all(|r| !on(r)) as i8 }, Relaxed);
        let nets = if WIFI.load(Relaxed) == 0 { Vec::new() } else { rank_networks(read_networks(scan)) };
        if let Ok(mut n) = NETWORKS.lock() {
            *n = nets;
        }
        BUSY.store(false, Relaxed);
    });
}

/// A tile's state; None while unread or when the PC has no such radio (the tile is left out).
pub fn tile(t: Tile) -> Option<bool> {
    let v = match t {
        Tile::Wifi => WIFI.load(Relaxed),
        Tile::Bluetooth => BT.load(Relaxed),
        Tile::Airplane => AIR.load(Relaxed),
    };
    (v >= 0).then_some(v == 1)
}

/// Turns a tile on or off. The tile follows the click at once; the next read corrects it if Windows refused
/// (for example when "let apps control device radios" is off).
pub fn set_tile(t: Tile, on: bool) {
    match t {
        Tile::Wifi => WIFI.store(on as i8, Relaxed),
        Tile::Bluetooth => BT.store(on as i8, Relaxed),
        Tile::Airplane => AIR.store(on as i8, Relaxed),
    }
    let _ = std::thread::Builder::new().name("radio switch".into()).spawn(move || {
        let rs = radios();
        let (hit, radio_on): (Box<dyn Fn(&Radio) -> bool>, bool) = match t {
            Tile::Wifi => (Box::new(|r| kind_is(r, RadioKind::WiFi)), on),
            Tile::Bluetooth => (Box::new(|r| kind_is(r, RadioKind::Bluetooth)), on),
            // on: every radio off; off: Wi-Fi and Bluetooth back on
            Tile::Airplane => (
                Box::new(move |r| on || kind_is(r, RadioKind::WiFi) || kind_is(r, RadioKind::Bluetooth)),
                crate::quick::radio_after_airplane(on),
            ),
        };
        let state = if radio_on { RadioState::On } else { RadioState::Off };
        let _ = switch(rs.iter().filter(|r| hit(r)), state);
        while BUSY.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        refresh(t != Tile::Bluetooth);
    });
}

/// The networks last read, connected first.
pub fn networks() -> Vec<Found> {
    NETWORKS.lock().map(|n| n.clone()).unwrap_or_default()
}

/// Opens a WLAN client handle and runs `f` with it; None without the WLAN service.
fn with_wlan<T>(f: impl FnOnce(HANDLE) -> T) -> Option<T> {
    if !winrust_common::wlan_api() {
        return None;
    }
    let (mut ver, mut h) = (0u32, HANDLE::default());
    // SAFETY: out values outlive the call; the handle is closed below.
    unsafe {
        if WlanOpenHandle(2, None, &mut ver, &mut h) != 0 {
            return None;
        }
        let r = f(h);
        WlanCloseHandle(h, None);
        Some(r)
    }
}

/// The interfaces' GUIDs.
fn interfaces(h: HANDLE) -> Vec<GUID> {
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: an open handle; the list holds dwNumberOfItems entries and is freed here.
    unsafe {
        if WlanEnumInterfaces(h, None, &mut list) != 0 || list.is_null() {
            return Vec::new();
        }
        let l = &*list;
        let out = std::slice::from_raw_parts(l.InterfaceInfo.as_ptr(), l.dwNumberOfItems as usize).iter().map(|i| i.InterfaceGuid).collect();
        WlanFreeMemory(list as *const _);
        out
    }
}

fn read_networks(scan: bool) -> Vec<Found> {
    with_wlan(|h| {
        let mut all = Vec::new();
        for g in interfaces(h) {
            // SAFETY: an open handle and an interface it listed; the list is freed below.
            unsafe {
                if scan {
                    WlanScan(h, &g, None, None, None);
                }
                let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
                if WlanGetAvailableNetworkList(h, &g, 0, None, &mut list) != 0 || list.is_null() {
                    continue;
                }
                let l = &*list;
                for n in std::slice::from_raw_parts(l.Network.as_ptr(), l.dwNumberOfItems as usize) {
                    let len = (n.dot11Ssid.uSSIDLength as usize).min(n.dot11Ssid.ucSSID.len());
                    let end = n.strProfileName.iter().position(|&c| c == 0).unwrap_or(n.strProfileName.len());
                    all.push(Found {
                        ssid: String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..len]).into_owned(),
                        quality: n.wlanSignalQuality as i32,
                        connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                        secured: n.bSecurityEnabled.as_bool(),
                        profile: if n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 {
                            String::from_utf16_lossy(&n.strProfileName[..end])
                        } else {
                            String::new()
                        },
                        iface: g.to_u128(),
                    });
                }
                WlanFreeMemory(list as *const _);
            }
        }
        all
    })
    .unwrap_or_default()
}

/// Connects to a network that has a saved profile; false when it has none (Settings asks for the password).
pub fn connect(n: &Found) -> bool {
    if n.profile.is_empty() {
        return false;
    }
    let profile = HSTRING::from(n.profile.as_str());
    let g = GUID::from_u128(n.iface);
    let _ = std::thread::Builder::new().name("wlan connect".into()).spawn(move || {
        with_wlan(|h| {
            let params = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(profile.as_ptr()),
                pDot11Ssid: std::ptr::null_mut(),
                pDesiredBssidList: std::ptr::null_mut(),
                dot11BssType: dot11_BSS_type_any,
                dwFlags: 0,
            };
            // SAFETY: an open handle; `params` and the profile name outlive the call.
            unsafe { WlanConnect(h, &g, &params, None) }
        });
        std::thread::sleep(std::time::Duration::from_millis(1500));
        refresh(false);
    });
    true
}

const IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS: u32 = 0x23_0498;
const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x23_049C;

/// One call to the panel's driver; None without a panel (a desktop monitor).
fn lcd_io(code: u32, input: Option<[u8; 3]>) -> Option<[u8; 3]> {
    // SAFETY: the handle is checked and closed; buffers outlive the calls.
    unsafe {
        let h = CreateFileW(w!(r"\\.\LCD"), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?;
        let (mut out, mut n) = ([0u8; 3], 0u32);
        let ok = match input {
            Some(i) => DeviceIoControl(h, code, Some(i.as_ptr().cast()), 3, None, 0, Some(&mut n), None),
            None => DeviceIoControl(h, code, None, 0, Some(out.as_mut_ptr().cast()), 3, Some(&mut n), None),
        }
        .is_ok();
        let _ = CloseHandle(h);
        ok.then_some(out)
    }
}

fn on_power() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: out value outlives the call.
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 1
}

/// The panel's brightness, 0..=100 (the value for the power source in use); None on a desktop monitor.
pub fn brightness() -> Option<u32> {
    let b = lcd_io(IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS, None)?;
    let v = if on_power() { b[1] } else { b[2] };
    (v <= 100).then_some(u32::from(v))
}

/// Sets the brightness for both power sources, as the Settings slider does.
pub fn set_brightness(v: u32) {
    let b = v.min(100) as u8;
    let _ = lcd_io(IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS, Some([3, b, b])); // 3: AC and DC
}
