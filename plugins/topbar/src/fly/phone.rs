//! Phone Link integration for the Start menu: the connected CrossDevice phone, Send files and Phone photos.

use super::*;
use std::{fs, path::PathBuf, sync::Mutex, time::Instant};

pub(super) const PANEL_W: i32 = 224;
pub(super) const PANEL_MIN_H: i32 = 280; // keeps photos_rect (178..222) and status text (236..h-24) inside panel_rect (12..h-12)
const PHONE_TTL_MS: u64 = 5_000;
static STATUS: Mutex<String> = Mutex::new(String::new());
static PHONE_CACHE: Mutex<Option<(Option<Phone>, Instant)>> = Mutex::new(None);
thread_local! {
    static OPEN_SNAPSHOT: Cell<Option<bool>> = const { Cell::new(None) };
}

#[derive(Clone)]
pub(super) struct Phone {
    pub(super) name: String,
}

fn cache_fresh(age_ms: u64) -> bool {
    age_ms < PHONE_TTL_MS
}

/// The connected phone's CrossDevice folder, if Phone Link exposes one.
fn scan() -> Option<Phone> {
    let base = PathBuf::from(std::env::var_os("USERPROFILE")?).join("CrossDevice");
    let mut names: Vec<String> = fs::read_dir(&base).ok()?.filter_map(|e| {
        let e = e.ok()?;
        let name = e.file_name().to_str()?.to_string();
        (!name.starts_with('.') && e.path().is_dir()).then_some(name)
    }).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.into_iter().next().map(|name| Phone { name })
}

/// Recently detected phone; avoids filesystem scans on every paint, layout and mouse move.
pub(super) fn find() -> Option<Phone> {
    let mut cached = PHONE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((phone, at)) = cached.as_ref()
        && cache_fresh(at.elapsed().as_millis() as u64)
    {
        return phone.clone();
    }
    let phone = scan();
    *cached = Some((phone.clone(), Instant::now()));
    phone
}

/// Forces a fresh probe and snapshots phone presence for this Start session so mid-open cache expiry
/// cannot shift footer controls under the cursor.
pub(super) fn refresh() {
    *PHONE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    #[cfg(not(test))]
    OPEN_SNAPSHOT.set(Some(find().is_some()));
}

/// The right-side phone column is part of the default (Windows 11 style) Start.
#[cfg(test)]
pub(super) fn panel_on() -> bool { false }
#[cfg(not(test))]
pub(super) fn panel_on() -> bool {
    let snap = if super::is_open(super::Kind::Start) { OPEN_SNAPSHOT.get() } else { None };
    !crate::start_win7() && !crate::mac() && snap.unwrap_or_else(|| find().is_some())
}

pub(super) fn clamp_start_h(base_h: i32, phone_on: impl FnOnce() -> bool) -> i32 {
    if base_h < PANEL_MIN_H && phone_on() { PANEL_MIN_H } else { base_h }
}

pub(super) fn panel_w() -> i32 { if panel_on() { PANEL_W } else { 0 } }
pub(super) fn content_w(w: i32) -> i32 { (w - panel_w()).max(0) }

pub(super) fn panel_rect(w: i32, h: i32) -> RECT { r(w - PANEL_W + 8, 12, w - 8, h - 12) }
pub(super) fn send_rect(w: i32, _h: i32) -> RECT { r(w - PANEL_W + 16, 124, w - 16, 168) }
pub(super) fn photos_rect(w: i32, _h: i32) -> RECT { r(w - PANEL_W + 16, 178, w - 16, 222) }

pub(super) fn status() -> String { STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone() }

fn set_status(text: String) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = text;
    let h = crate::fly::active_hwnd();
    if !h.is_null() {
        unsafe { PostMessageW(h, PHONE_STATUS_CHANGED, 0, 0); }
    }
}

/// Phone Link's device id from the Mobility registry (the key `AccountDeviceInfo` lists).
fn device_id() -> Option<String> {
    let info = winrust_common::reg::get_text(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Mobility", "AccountDeviceInfo")?;
    let rest = info.split_once("\"Devices\":{")?.1.strip_prefix('"')?;
    let end = rest.find('"')?;
    let id = &rest[..end];
    (!id.is_empty()).then(|| id.to_string())
}

fn uri_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Opens the native Windows/Phone Link "Send files" window for the connected phone.
pub(super) unsafe fn open_send_window() {
    let Some(phone) = find() else {
        set_status(tr!("topbar.phone_not_connected").into());
        return;
    };
    let Some(id) = device_id() else {
        set_status(tr!("topbar.phone_not_found_in_phone_link").into());
        return;
    };
    let uri = format!("ms-crossdevice-share:?scenarioId=WinShareSendFiles&deviceId={}&deviceName={}", uri_encode(&id), uri_encode(&phone.name));
    if !open_uri(&uri) {
        set_status(tr!("topbar.could_not_open_send_files").into());
    }
}

/// Opens Phone Link's native Photos page (phone pictures and videos).
pub(super) unsafe fn open_photos_window() {
    if !open_uri("ms-phone:photos") {
        set_status(tr!("topbar.could_not_open_phone_photos").into());
    }
}

#[cfg(test)]
mod tests {
    use super::{cache_fresh, uri_encode, PHONE_TTL_MS};

    #[test]
    fn uri_encodes_spaces_and_keeps_unreserved() {
        assert_eq!(uri_encode("OnePlus Nord 3 5G"), "OnePlus%20Nord%203%205G");
        assert_eq!(uri_encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn phone_cache_expires_at_the_ttl() {
        assert!(cache_fresh(0));
        assert!(cache_fresh(PHONE_TTL_MS - 1));
        assert!(!cache_fresh(PHONE_TTL_MS));
        assert!(!cache_fresh(PHONE_TTL_MS + 1));
    }
}
