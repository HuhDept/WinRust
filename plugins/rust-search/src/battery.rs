//! Holds background indexing while the PC runs on battery, when "Pause indexing on battery" is on (#4667). The index
//! stays in memory and queries are answered meanwhile; once the PC is plugged in the journal is followed from where it
//! was left. Power and option changes arrive as events: nothing is polled.
use crate::*;
use std::sync::{Condvar, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};
use windows_sys::Win32::{
    System::{
        Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, PowerSettingRegisterNotification, SYSTEM_POWER_STATUS},
        Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW},
        SystemServices::GUID_ACDC_POWER_SOURCE,
        Threading::{CreateEventW, INFINITE, WaitForSingleObject},
    },
    UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK,
};
use winrust_common::search::{BATTERY_SUBKEY, pause_on_battery};

pub(crate) struct Gate {
    paused: AtomicBool,
    lock: Mutex<()>,
    resumed: Condvar,
}

impl Gate {
    pub(crate) const fn new() -> Self {
        Self { paused: AtomicBool::new(false), lock: Mutex::new(()), resumed: Condvar::new() }
    }

    /// Reads the state under the lock, so an older reading cannot overwrite a newer one.
    pub(crate) fn update(&self, read: impl FnOnce() -> bool) {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let now = read();
        if self.paused.swap(now, Relaxed) && !now {
            self.resumed.notify_all();
        }
    }

    pub(crate) fn paused(&self) -> bool {
        self.paused.load(Relaxed)
    }

    /// Blocks while paused. True when it had to wait.
    pub(crate) fn wait(&self) -> bool {
        if !self.paused() { return false; }
        let mut g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let waited = self.paused();
        while self.paused() {
            g = self.resumed.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        waited
    }
}

static GATE: OnceLock<Gate> = OnceLock::new();

/// `ACLineStatus` 0 is battery; 1 is plugged in and 255 unknown, which keeps indexing.
pub(crate) fn should_pause(option: bool, ac_line: u8) -> bool {
    option && ac_line == 0
}

fn read_state() -> bool {
    if !pause_on_battery() { return false; }
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    unsafe { GetSystemPowerStatus(&mut s) != 0 && should_pause(true, s.ACLineStatus) }
}

fn refresh() {
    if let Some(g) = GATE.get() { g.update(read_state); }
}

unsafe extern "system" fn power_changed(_: *const core::ffi::c_void, _: u32, _: *const core::ffi::c_void) -> u32 {
    refresh();
    0
}

/// Starts following the power source and the option. Only the service calls this: elsewhere [`wait`] returns at once.
pub(crate) fn start() {
    let gate = GATE.get_or_init(Gate::new);
    // kept for the life of the process, like the registration
    let sub = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(power_changed), Context: ptr::null_mut() }));
    let mut handle = ptr::null_mut();
    let err = unsafe { PowerSettingRegisterNotification(&GUID_ACDC_POWER_SOURCE, DEVICE_NOTIFY_CALLBACK, (sub as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast(), &mut handle) };
    if err != 0 {
        eprintln!("cannot follow the power source (error {err}): indexing is not paused on battery");
        return; // without the event a pause would never end
    }
    gate.update(read_state);
    thread::spawn(watch_option);
}

pub(crate) fn paused() -> bool {
    GATE.get().is_some_and(Gate::paused)
}

/// Blocks while indexing is paused. True when it had to wait.
pub(crate) fn wait() -> bool {
    GATE.get().is_some_and(Gate::wait)
}

/// [`wait`] for the thread that keeps `sh` current: meanwhile the index is not complete.
pub(crate) fn hold(sh: &Mutex<Shared>) -> bool {
    if !paused() { return false; }
    lock(sh).idx.current = false;
    wait();
    true
}

fn open(sub: &str) -> Option<HKEY> {
    let sub: Vec<u16> = sub.encode_utf16().chain([0]).collect();
    let mut key: HKEY = ptr::null_mut();
    (unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub.as_ptr(), 0, KEY_NOTIFY, &mut key) } == 0).then_some(key)
}

/// Refreshes the gate whenever the option's key changes. While the key does not exist yet, waits for it to be made.
fn watch_option() {
    let event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
    if event.is_null() { return; }
    let parent = BATTERY_SUBKEY.rsplit_once('\\').map_or("", |(p, _)| p);
    loop {
        let (key, filter, missing) = match open(BATTERY_SUBKEY) {
            Some(k) => (k, REG_NOTIFY_CHANGE_LAST_SET, false),
            None => match open(parent) {
                Some(k) => (k, REG_NOTIFY_CHANGE_NAME, true),
                None => break,
            },
        };
        let armed = unsafe { RegNotifyChangeKeyValue(key, 0, filter, event, 1) } == 0;
        if armed {
            refresh(); // after arming: a change in between is not missed
            let made = missing && open(BATTERY_SUBKEY).map(|k| unsafe { RegCloseKey(k) }).is_some();
            if !made { unsafe { WaitForSingleObject(event, INFINITE) }; }
        }
        unsafe { RegCloseKey(key) };
        if !armed { break; }
    }
    unsafe { CloseHandle(event) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_battery_power_with_the_option_on_pauses() {
        assert!(should_pause(true, 0));
        assert!(!should_pause(false, 0));
        assert!(!should_pause(true, 1));
        assert!(!should_pause(true, 255));
    }

    #[test]
    fn a_paused_gate_holds_until_it_resumes() {
        let gate = Arc::new(Gate::new());
        assert!(!gate.wait());
        gate.update(|| true);
        let (tx, rx) = std::sync::mpsc::channel();
        let g = gate.clone();
        let t = thread::spawn(move || tx.send(g.wait()).unwrap());
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        gate.update(|| false);
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        t.join().unwrap();
        assert!(!gate.wait());
    }

    #[test]
    fn without_the_service_nothing_waits() {
        assert!(!paused() && !wait());
    }

    #[test]
    fn the_stand_in_index_answers_and_is_not_saved() {
        let sh = Mutex::new(Shared { idx: Index::new(), jid: 1, usn: 100, saved: Some(i64::MAX) });
        {
            let idx = &lock(&sh).idx;
            assert!(!idx.complete());
            assert_eq!(query(idx, 'C', &["a".into()], &[]).1, 0);
            let _ = render(idx, 'C', &["a".into()], &[]);
            let _ = list_files(idx, 'C', "C:\\", &[]);
        }
        save_with(&sh, |_| panic!("the stand-in was written")).unwrap();
    }
}
