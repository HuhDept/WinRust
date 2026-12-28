//! One WLAN client per join. A late callback can only wake the panel and
//! update its own attempt, never the state of a subsequent join.
use super::*;
use std::sync::{Arc, atomic::{AtomicU8, Ordering::Relaxed}};
use windows_sys::core::GUID;

const WAITING: u8 = 0;
const STARTED: u8 = 1;
const FAILED: u8 = 2;
const COMPLETE: u8 = 3;
const SUPERSEDED: u8 = 4;

struct Listener {
    g: GUID,
    ssid: String,
    profile: Vec<u16>,
    phase: AtomicU8,
}

impl Listener {
    fn notify(&self, code: i32, data: &WLAN_CONNECTION_NOTIFICATION_DATA) {
        let profile = &data.strProfileName;
        let len = profile.iter().position(|&c| c == 0).unwrap_or(profile.len());
        let target = if len == 0 {
            ssid_label(wlan::ssid_bytes(&data.dot11Ssid)) == self.ssid
        } else {
            profile[..len] == self.profile
        };
        // A retry can cancel an earlier request for the same profile. Ignore
        // its completion until ACM announces the start of this one.
        let phase = self.phase.load(Relaxed);
        let next = match (phase, code) {
            (WAITING, c) if c == wlan_notification_acm_connection_start && target => STARTED,
            (STARTED, c) if c == wlan_notification_acm_connection_start && !target => SUPERSEDED,
            (STARTED, c) if c == wlan_notification_acm_connection_complete && target => {
                if data.wlanReasonCode == 0 { COMPLETE } else { FAILED }
            }
            // An individual association may fail while Windows tries another AP.
            (_, c) if target && (c == wlan_notification_acm_connection_attempt_fail || c == wlan_notification_acm_disconnected) => {
                wifi_changed();
                return;
            }
            _ => return,
        };
        if self.phase.compare_exchange(phase, next, Relaxed, Relaxed).is_ok() {
            wake_reads(READS_READY);
        }
    }
}

unsafe extern "system" fn notification(data: *mut L2_NOTIFICATION_DATA, context: *mut std::ffi::c_void) {
    let (Some(n), Some(listener)) = (data.as_ref(), context.cast::<Listener>().as_ref()) else { return };
    if n.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM || !same_adapter(&n.InterfaceGuid, &listener.g) {
        return;
    }
    let code = n.NotificationCode as i32;
    if ![wlan_notification_acm_connection_start, wlan_notification_acm_connection_complete,
        wlan_notification_acm_connection_attempt_fail, wlan_notification_acm_disconnected].contains(&code) {
        return;
    }
    // Only the fixed prefix through the reason code is needed. Never read the profile XML.
    let needed = std::mem::offset_of!(WLAN_CONNECTION_NOTIFICATION_DATA, wlanReasonCode) + size_of::<u32>();
    if !n.pData.is_null() && n.dwDataSize as usize >= needed {
        let mut info = WLAN_CONNECTION_NOTIFICATION_DATA::default();
        std::ptr::copy_nonoverlapping(n.pData.cast::<u8>(), std::ptr::from_mut(&mut info).cast(), needed);
        listener.notify(code, &info);
    }
}

pub(in crate::fly) struct Attempt {
    listener: Arc<Listener>,
    since: u64,
    handle: HANDLE,
}

impl Attempt {
    pub(super) fn new(profile: &str, ssid: &str, g: &GUID) -> Self {
        let listener = Listener { g: *g, ssid: ssid.into(), profile: profile.encode_utf16().collect(), phase: AtomicU8::new(WAITING) };
        Self { listener: Arc::new(listener), since: unsafe { now_ms() }, handle: null_mut() }
    }

    /// Take ownership before submitting so even an immediate notification is observed.
    /// If registration is unavailable, the snapshot and deadline still work.
    pub(super) unsafe fn watch(&mut self, handle: HANDLE) {
        self.handle = handle;
        let rc = WlanRegisterNotification(handle, WLAN_NOTIFICATION_SOURCE_ACM, 0, Some(notification),
            Arc::as_ptr(&self.listener).cast(), null(), null_mut());
        if rc != 0 {
            trace_error("WlanRegisterNotification", rc);
        }
    }

    pub(in crate::fly) fn matches(&self, n: &Net) -> bool {
        // A second adapter joining the same SSID may have no row of its own.
        // Its way can appear on several connected rows. Keep their status intact.
        n.ssid == self.listener.ssid && (same_adapter(&n.g, &self.listener.g)
            || (!n.connected && n.ways.iter().any(|w| same_adapter(&w.g, &self.listener.g))))
    }

    pub(super) fn failed(&self) {
        let target = &self.listener;
        wlan::connection_failed(&target.ssid);
        LAST_FAILURE.set(Some((target.ssid.clone(), target.g, NOTE.with_borrow(Clone::clone))));
    }
}

fn trace_error(api: &str, code: u32) {
    use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringW;
    let message = wide(&format!("topbar Wi-Fi: {api} failed ({code})\n"));
    unsafe { OutputDebugStringW(message.as_ptr()); }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if self.handle.is_null() { return; }
        // Close discards pending notifications and waits for running callbacks.
        // Never close from the callback or hold a lock it needs.
        // https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/nf-wlanapi-wlanclosehandle#remarks
        let rc = unsafe { WlanCloseHandle(self.handle, null()) };
        if rc != 0 {
            // Windows may still use the borrowed context if close failed.
            std::mem::forget(self.listener.clone());
            trace_error("WlanCloseHandle", rc);
        }
    }
}

thread_local! {
    static LAST_FAILURE: RefCell<Option<(String, GUID, String)>> = const { RefCell::new(None) };
}

pub(super) fn clear_failure() { LAST_FAILURE.set(None); }

pub(super) fn reconcile(nets: &[Net]) {
    let connected = |ssid: &str, g: &GUID| nets.iter().any(|n| n.connected && n.ssid == ssid && same_adapter(&n.g, g));
    if CONNECTING.with_borrow(|a| a.as_ref().is_some_and(|a| connected(&a.listener.ssid, &a.listener.g))) {
        CONNECTING.set(None);
    }
    // A connection may succeed after the deadline. Do not erase a newer message.
    LAST_FAILURE.with_borrow_mut(|last| {
        if let Some((ssid, g, text)) = last && connected(ssid, g) {
            if NOTE.with_borrow(|note| note == text) { NOTE.set(String::new()); }
            *last = None;
        }
    });
}

/// Called on both the panel's one-second timer and read wakeups, even if a
/// background scan hasn't returned. Decisions and UI changes stay on this thread.
pub(in crate::fly) fn poll_connection(now: u64) -> bool {
    let failed = CONNECTING.with_borrow(|slot| {
        let a = slot.as_ref()?;
        match a.listener.phase.load(Relaxed) {
            COMPLETE | SUPERSEDED => Some(false),
            FAILED => Some(true),
            _ if now.saturating_sub(a.since) >= 25_000 => Some(true),
            _ => None,
        }
    });
    let Some(failed) = failed else { return false };
    if let Some(a) = CONNECTING.take() && failed { a.failed(); }
    networks_changed();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt() -> Attempt {
        let mut a = Attempt::new("saved", "wifi", &GUID::from_u128(1));
        a.since = 100;
        a
    }

    fn event(listener: &Listener, code: i32, profile: &str, reason: u32) {
        let mut info = WLAN_CONNECTION_NOTIFICATION_DATA { wlanReasonCode: reason, ..Default::default() };
        let name = wide(profile);
        info.strProfileName[..name.len()].copy_from_slice(&name);
        let mut data = L2_NOTIFICATION_DATA {
            NotificationSource: WLAN_NOTIFICATION_SOURCE_ACM, NotificationCode: code as u32,
            InterfaceGuid: listener.g, dwDataSize: size_of_val(&info) as u32, pData: std::ptr::from_mut(&mut info).cast(),
        };
        unsafe { notification(&mut data, std::ptr::from_ref(listener).cast_mut().cast()); }
    }

    #[test]
    fn wifi_completion_is_terminal_but_a_single_failed_association_is_not() {
        for reason in [0, 163851] {
            NOTE.set(String::new());
            let a = attempt();
            let l = a.listener.clone();
            CONNECTING.set(Some(a));
            event(&l, wlan_notification_acm_connection_start, "saved", 0);
            event(&l, wlan_notification_acm_connection_attempt_fail, "saved", 1);
            event(&l, wlan_notification_acm_connection_complete, "other", 1);
            assert!(!poll_connection(101));
            event(&l, wlan_notification_acm_connection_complete, "saved", reason);
            assert!(poll_connection(102));
            assert!(CONNECTING.with_borrow(Option::is_none));
            assert_eq!(NOTE.take().contains("wifi"), reason != 0);
        }
    }

    #[test]
    fn wifi_late_callback_and_cancellation_before_retry_start_are_ignored() {
        let old = attempt();
        event(&old.listener, wlan_notification_acm_connection_start, "saved", 0);
        let new = attempt();
        let l = new.listener.clone();
        CONNECTING.set(Some(new));
        event(&old.listener, wlan_notification_acm_connection_complete, "saved", 1);
        event(&l, wlan_notification_acm_connection_complete, "saved", 1);
        assert!(!poll_connection(102));
        event(&l, wlan_notification_acm_connection_start, "saved", 0);
        event(&l, wlan_notification_acm_connection_start, "another", 0);
        assert!(poll_connection(103));
        assert!(NOTE.take().is_empty());
    }

    #[test]
    fn wifi_ignores_incomplete_data_and_events_on_other_adapters() {
        let a = attempt();
        let mut info = WLAN_CONNECTION_NOTIFICATION_DATA::default();
        info.strProfileName[..6].copy_from_slice(&wide("saved"));
        let mut data = L2_NOTIFICATION_DATA {
            NotificationSource: WLAN_NOTIFICATION_SOURCE_ACM, NotificationCode: wlan_notification_acm_connection_start as u32,
            InterfaceGuid: GUID::from_u128(2), dwDataSize: size_of_val(&info) as u32, pData: std::ptr::from_mut(&mut info).cast(),
        };
        let context = Arc::as_ptr(&a.listener).cast_mut().cast();
        unsafe { notification(&mut data, context); }
        data.InterfaceGuid = a.listener.g;
        data.dwDataSize = 0;
        unsafe { notification(&mut data, context); }
        assert_eq!(a.listener.phase.load(Relaxed), WAITING);
    }

    #[test]
    fn wifi_merged_row_tracks_the_chosen_adapter_not_the_strongest_signal() {
        let row = |id, q, connected| Net {
            ssid: "wifi".into(), raw: b"wifi".to_vec(), q, secure: true,
            connected, profile: Some("saved".into()), auth: 7, g: GUID::from_u128(id),
            adapter: String::new(), ways: vec![], conn: None,
        };
        let scan = |first, second| adapters::merge(vec![
            ("one".into(), vec![row(1, 40, first)]),
            ("two".into(), vec![row(2, 80, second)]),
        ]);
        let a = attempt();
        let both_idle = scan(false, false);
        assert_eq!(both_idle.len(), 1);
        assert!(same_adapter(&both_idle[0].g, &GUID::from_u128(2)));
        assert!(a.matches(&both_idle[0]));

        let other_connected = scan(false, true);
        assert!(!a.matches(&other_connected[0]));
        CONNECTING.set(Some(a));
        reconcile(&other_connected);
        assert!(CONNECTING.with_borrow(Option::is_some));
        let two_connected = adapters::merge(vec![
            ("one".into(), vec![row(1, 40, false)]),
            ("two".into(), vec![row(2, 80, true)]),
            ("three".into(), vec![row(3, 60, true)]),
        ]);
        assert_eq!(two_connected.len(), 2);
        CONNECTING.with_borrow(|slot| {
            let pending = slot.as_ref().unwrap();
            assert!(two_connected.iter().all(|n| !pending.matches(n)));
        });
        reconcile(&two_connected);
        assert!(CONNECTING.with_borrow(Option::is_some));
        reconcile(&scan(true, true));
        assert!(CONNECTING.with_borrow(Option::is_none));
    }

    #[test]
    fn wifi_deadline_without_scan_and_late_success_on_the_right_adapter() {
        CONNECTING.set(Some(attempt()));
        assert!(!poll_connection(25_099));
        assert!(poll_connection(25_100));
        let mut n = Net { ssid: "wifi".into(), raw: b"wifi".to_vec(), q: 80, secure: true,
            connected: true, profile: None, auth: 7, g: GUID::from_u128(2), adapter: String::new(), ways: vec![], conn: None };
        reconcile(std::slice::from_ref(&n));
        assert!(NOTE.with_borrow(|note| note.contains("wifi")));
        n.g = GUID::from_u128(1);
        reconcile(std::slice::from_ref(&n));
        assert!(NOTE.take().is_empty());
        CONNECTING.set(Some(attempt()));
        reconcile(&[n]);
        assert!(CONNECTING.with_borrow(Option::is_none));
    }
}
