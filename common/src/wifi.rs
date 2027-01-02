//! Shared WLAN saved-profile fallback for Windows 11 24H2/25H2 when Location access is off for desktop apps.
//!
//! When desktop Location permission is disabled, `WlanGetAvailableNetworkList` and `WlanQueryInterface`
//! (`wlan_intf_opcode_current_connection`) return `ERROR_ACCESS_DENIED`. Both the taskbar flyout and
//! Settings fall back to the adapter's saved profiles (`WlanGetProfileList`) and the active connection
//! name from Network List Manager (`INetworkListManager`), which require no location permission.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::WiFi::{
    DOT11_AUTH_ALGO_80211_OPEN, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_AUTH_ALGO_WPA_PSK,
    DOT11_AUTH_ALGO_WPA3_SAE, WLAN_PROFILE_INFO_LIST, WlanFreeMemory, WlanGetProfile,
    WlanGetProfileList,
};
use windows_sys::core::{GUID, PWSTR};

/// A saved WLAN profile row returned by the no-location fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedProfile {
    pub name: String,
    pub auth: i32,
    pub secure: bool,
    pub connected: bool,
}

pub fn same_guid(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

/// Decodes a UTF-16 slice up to its first NUL terminator, or the full slice if none is present.
pub fn utf16_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// A profile XML tag's text (first occurrence), or "".
pub fn xml_tag<'a>(xml: &'a str, tag: &str) -> &'a str {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    xml.find(&open).map_or("", |i| {
        let rest = &xml[i + open.len()..];
        &rest[..rest.find(&close).unwrap_or(rest.len())]
    })
}

/// `(auth algorithm, secured)` from a WLAN profile XML; unknowns read as WPA2-Personal.
pub fn auth_from_xml(xml: &str) -> (i32, bool) {
    match xml_tag(xml, "authentication") {
        "open" => (DOT11_AUTH_ALGO_80211_OPEN, false),
        "WPAPSK" => (DOT11_AUTH_ALGO_WPA_PSK, true),
        "WPA2PSK" => (DOT11_AUTH_ALGO_RSNA_PSK, true),
        "WPA3SAE" => (DOT11_AUTH_ALGO_WPA3_SAE, true),
        _ if xml_tag(xml, "encryption") == "none" => (DOT11_AUTH_ALGO_80211_OPEN, false),
        _ => (DOT11_AUTH_ALGO_RSNA_PSK, true),
    }
}

/// Builds fallback rows from `(name, auth, secure)` tuples and the active connection name,
/// skipping empty names, matching case-insensitively to avoid duplicate connected rows, and
/// placing the connected network first.
pub fn saved_profiles_with_current(
    profiles: impl IntoIterator<Item = (String, i32, bool)>,
    current: Option<&str>,
) -> Vec<SavedProfile> {
    let current = current.filter(|s| !s.is_empty());
    let mut out = Vec::new();
    let mut matched = false;
    for (name, auth, secure) in profiles {
        if name.is_empty() {
            continue;
        }
        let connected = current.is_some_and(|c| c.eq_ignore_ascii_case(&name));
        matched |= connected;
        out.push(SavedProfile { name, auth, secure, connected });
    }
    if let Some(name) = current.filter(|_| !matched) {
        out.push(SavedProfile { name: name.to_string(), auth: DOT11_AUTH_ALGO_RSNA_PSK, secure: true, connected: true });
    }
    out.sort_by_key(|p| !p.connected);
    out
}

/// The connected network's name for adapter `g`, from the Network List Manager (the source of
/// `Get-NetConnectionProfile`). `WlanQueryInterface` returns `ERROR_ACCESS_DENIED` without location
/// permission.
pub fn current_profile_name(g: &GUID) -> Option<String> {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if hr.is_err() && hr.0 != windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE {
        return None;
    }
    let _com = ComGuard(hr.is_ok());
    unsafe {
        let nlm: INetworkListManager = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        let conns = nlm.GetNetworkConnections().ok()?;
        loop {
            let mut one = [None];
            let mut n = 0u32;
            if conns.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(c) = one[0].take() else { break };
            let Ok(id) = c.GetAdapterId() else { continue };
            let gid = GUID { data1: id.data1, data2: id.data2, data3: id.data3, data4: id.data4 };
            if !same_guid(g, &gid) {
                continue;
            }
            let Ok(cn) = c.GetConnectivity() else { continue };
            if cn.0 == 0 {
                continue;
            }
            return c.GetNetwork().ok().and_then(|net| net.GetName().ok()).map(|b| b.to_string());
        }
        None
    }
}

struct WlanMem<T>(*mut T);
impl<T> Drop for WlanMem<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WlanFreeMemory(self.0 as *const _) };
        }
    }
}

/// `(auth algorithm, secured)` of a saved profile, from its XML; unknowns read as WPA2-Personal.
///
/// # Safety
/// Caller must verify `winrust_common::wlan_api()` and pass a valid open WLAN client handle `h`
/// returned by `WlanOpenHandle`.
pub unsafe fn profile_auth(h: HANDLE, g: &GUID, name: &str) -> (i32, bool) {
    let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut xml: PWSTR = null_mut();
    if unsafe { WlanGetProfile(h, g, w.as_ptr(), null(), &mut xml, null_mut(), null_mut()) } != 0 || xml.is_null() {
        return (DOT11_AUTH_ALGO_RSNA_PSK, true);
    }
    let _xml_guard = WlanMem(xml);
    let mut len = 0usize;
    while unsafe { *xml.add(len) } != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(unsafe { core::slice::from_raw_parts(xml, len) });
    auth_from_xml(&s)
}

/// Saved profiles of one adapter as fallback rows, with the connected network first.
///
/// # Safety
/// Caller must verify `winrust_common::wlan_api()` and pass a valid open WLAN client handle `h`
/// returned by `WlanOpenHandle`.
pub unsafe fn saved_profiles(h: HANDLE, g: &GUID, current: Option<String>) -> Vec<SavedProfile> {
    let mut raw = Vec::new();
    let mut list: *mut WLAN_PROFILE_INFO_LIST = null_mut();
    if unsafe { WlanGetProfileList(h, g, null(), &mut list) } == 0 && !list.is_null() {
        let _list_guard = WlanMem(list);
        let l = unsafe { &*list };
        for i in 0..l.dwNumberOfItems as usize {
            let p = unsafe { &*l.ProfileInfo.as_ptr().add(i) };
            let name = utf16_z(&p.strProfileName);
            if name.is_empty() {
                continue;
            }
            let (auth, secure) = unsafe { profile_auth(h, g, &name) };
            raw.push((name, auth, secure));
        }
    }
    saved_profiles_with_current(raw, current.as_deref())
}

#[cfg(test)]
mod tests {
    use super::{auth_from_xml, saved_profiles_with_current, utf16_z};

    #[test]
    fn utf16_z_handles_missing_nul_terminator() {
        assert_eq!(utf16_z(&[b'A' as u16, b'B' as u16, 0, b'C' as u16]), "AB");
        assert_eq!(utf16_z(&[b'A' as u16, b'B' as u16]), "AB");
        assert_eq!(utf16_z(&[0, b'A' as u16]), "");
        assert_eq!(utf16_z(&[]), "");
    }

    #[test]
    fn profile_xml_auth_is_read_from_the_first_tags() {
        assert_eq!(auth_from_xml("<x><authentication>WPA2PSK</authentication><encryption>AES</encryption></x>"), (7, true));
        assert_eq!(auth_from_xml("<authentication>open</authentication><encryption>none</encryption>"), (1, false));
        assert_eq!(auth_from_xml("<authentication>WPA3SAE</authentication>"), (9, true));
        assert_eq!(auth_from_xml("<authentication>WPAPSK</authentication>"), (4, true));
        assert_eq!(auth_from_xml("<encryption>none</encryption>"), (1, false));
        assert_eq!(auth_from_xml(""), (7, true));
    }

    #[test]
    fn saved_profiles_match_case_insensitively_and_put_current_first() {
        let got = saved_profiles_with_current(
            [("".into(), 7, true), ("Work".into(), 7, true), ("HomeWifi".into(), 9, true), ("Cafe".into(), 1, false)],
            Some("homewifi"),
        );
        assert_eq!(
            got.iter().map(|p| (p.name.as_str(), p.connected, p.auth, p.secure)).collect::<Vec<_>>(),
            [("HomeWifi", true, 9, true), ("Work", false, 7, true), ("Cafe", false, 1, false)]
        );
    }

    #[test]
    fn saved_profiles_insert_unmatched_current_network_first() {
        let got = saved_profiles_with_current(
            [("Work".into(), 7, true)],
            Some("Guest"),
        );
        assert_eq!(
            got.iter().map(|p| (p.name.as_str(), p.connected, p.auth, p.secure)).collect::<Vec<_>>(),
            [("Guest", true, 7, true), ("Work", false, 7, true)]
        );
    }

    #[test]
    fn saved_profiles_ignore_empty_current_name() {
        let got = saved_profiles_with_current([("Work".into(), 7, true)], Some(""));
        assert_eq!(got.len(), 1);
        assert!(!got[0].connected);
    }
}
