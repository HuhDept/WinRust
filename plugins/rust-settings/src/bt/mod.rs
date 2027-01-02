//! Bluetooth and airplane mode through Windows.Devices.Radios / Devices.Enumeration (no admin, no Settings app): the radio switch,
//! paired devices with their connection state, pairing a nearby device and removing a paired one. The WinRT calls wait, so they
//! run in a thread and leave their result in `STATE`, which the window reads on its next refresh.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use windows::{
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::{DeviceInformation, DeviceInformationKind},
        Radios::{Radio, RadioKind, RadioState},
    },
    Foundation::IPropertyValue,
    core::{HSTRING, Interface},
};
use windows_collections::IIterable;
use winrust_common::{
    bt::{active_audio_endpoints, bt_dev_connected, format_mac, parse_mac},
    radios::switch,
};

mod device;
mod list;
mod scan;
pub use device::{connect, pair, unpair};
pub use list::{Dev, Doing, Search, unpaired};
use list::{low_energy, merge};
pub use scan::{find, fold, picker_open, stop};

#[derive(Default, Clone)]
pub struct State {
    pub bt: Option<bool>,        // a Bluetooth radio: on or off; None without one
    pub air: Option<bool>,       // airplane mode: every radio is off, and none by its own switch
    off_alone: bool,             // a radio was switched off by its own switch: not airplane mode, until one is on again (#4501)
    pub paired: Vec<Dev>,
    pub nearby: Vec<Dev>,
    pub search: Search,
    pub doing: Vec<(String, Doing)>, // the devices something runs for, by id
    pub note: String,            // the outcome of the last pairing / removal
    changes: u32,                // grows with every change made here: a read that began before one is out of date
}

impl State {
    pub fn doing(&self, id: &str) -> Option<Doing> {
        self.doing.iter().find(|(d, _)| d == id).map(|(_, what)| *what)
    }
}

static STATE: Mutex<State> = Mutex::new(State { bt: None, air: None, off_alone: false, paired: vec![], nearby: vec![], search: Search::Folded, doing: vec![], note: String::new(), changes: 0 });
static PIN_SHOWN: AtomicBool = AtomicBool::new(false);

/// A device being paired waits for the PIN in the note: it stays until the pairing ends.
pub fn pin_shown() -> bool {
    PIN_SHOWN.load(Relaxed)
}

pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn connected(id: &str) -> bool {
    with(|s| s.paired.iter().any(|d| d.id == id && d.connected)) == Some(true)
}

pub fn connected_count() -> usize {
    with(|s| s.paired.iter().filter(|d| d.connected).count()).unwrap_or_default()
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.lock().ok().map(|mut s| f(&mut s))
}

fn radios() -> Vec<Radio> {
    if !crate::com::hold_mta() { return Vec::new(); }
    let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default()
}

/// The reading thread: whether it runs, and whether to read once more after that.
static READER: Mutex<(bool, bool)> = Mutex::new((false, false));

/// Reads the radios and the paired devices again in a thread; `done` runs once they are in `STATE` (to repaint).
/// During a read another one follows it, so that a change made meanwhile is always seen.
pub fn refresh(done: fn()) {
    read_in_thread(done, true);
}

/// The same for a timer: nothing when a read runs already, and `done` only after a change.
pub fn poll(done: fn()) {
    read_in_thread(done, false);
}

fn read_in_thread(done: fn(), mut asked: bool) {
    let Ok(mut r) = READER.lock() else { return };
    if r.0 {
        r.1 |= asked;
        return;
    }
    r.0 = true;
    drop(r);
    std::thread::spawn(move || {
        loop {
            if read() || asked {
                scan::start_if_ready(crate::ping_page);
                done();
            }
            let Ok(mut r) = READER.lock() else { return };
            asked = std::mem::take(&mut r.1);
            if !asked {
                r.0 = false;
                return;
            }
        }
    });
}

/// Whether something is different now.
fn read() -> bool {
    let before = with(|s| s.changes);
    let rs = radios();
    let bt: Vec<_> = rs.iter().filter(|r| is_bluetooth(r)).collect();
    let bt_on = (!bt.is_empty()).then(|| bt.iter().any(|r| r.State().is_ok_and(|s| s == RadioState::On)));
    let all_off = (!rs.is_empty()).then(|| rs.iter().all(|r| r.State().is_ok_and(|s| s != RadioState::On)));
    let paired = if bt_on == Some(true) { paired() } else { vec![] };
    with(|s| {
        if Some(s.changes) != before { return false; }
        s.off_alone &= all_off == Some(true);
        let air = airplane(all_off, s.off_alone);
        let changed = s.bt != bt_on || s.air != air || s.paired != paired;
        if changed {
            (s.bt, s.air, s.paired) = (bt_on, air, paired);
        }
        if bt_on != Some(true) && !matches!(s.search, Search::Folded | Search::Waiting) {
            scan::wait_for_radio(s);
            return true;
        }
        changed
    }) == Some(true)
}

/// Airplane mode as the page shows it, from "every radio is off" (None without radios).
fn airplane(all_off: Option<bool>, off_alone: bool) -> Option<bool> {
    all_off.map(|off| off && !off_alone)
}

fn is_bluetooth(r: &Radio) -> bool {
    r.Kind().is_ok_and(|k| k == RadioKind::Bluetooth)
}

/// Asks the device itself: slow, only for what the lists do not say.
fn open(id: &str) -> windows::core::Result<BluetoothDevice> {
    BluetoothDevice::FromIdAsync(&HSTRING::from(id))?.join()
}

fn linked(dev: &BluetoothDevice) -> bool {
    dev.ConnectionStatus().is_ok_and(|c| c == BluetoothConnectionStatus::Connected)
}

const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CAN_PAIR: &str = "System.Devices.Aep.CanPair";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";

/// Asked for together with the list: opening every device to read them takes far longer.
fn props() -> IIterable<HSTRING> {
    [ADDRESS, CONNECTED, CAN_PAIR, CONTAINER].map(HSTRING::from).to_vec().into()
}

fn prop(dev: &DeviceInformation, name: &str) -> Option<IPropertyValue> {
    dev.Properties().ok()?.Lookup(&HSTRING::from(name)).ok()?.cast().ok()
}

fn read_container_id(dev: &DeviceInformation) -> Option<u128> {
    let guid = [CONTAINER, "System.Devices.ContainerId"].iter().find_map(|n| prop(dev, n)?.GetGuid().ok())?;
    // all zeros is none; 0-0-0-FFFF-FFFFFFFFFFFF is the computer itself
    Some(guid.to_u128()).filter(|&c| c != 0 && c != 0xFFFF_FFFF_FFFF_FFFF)
}

fn low_energy_filter(paired: bool) -> windows::core::Result<HSTRING> {
    BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired)
}

/// A controller can advertise its address before Windows resolves its name. Never list anonymous LE beacons.
fn read_dev(d: &DeviceInformation, paired: bool) -> Option<Dev> {
    let (id, mut name) = (d.Id().ok()?.to_string(), d.Name().ok()?.to_string());
    if !paired && low_energy(&id) && prop(d, CAN_PAIR).and_then(|v| v.GetBoolean().ok()) == Some(false) {
        return None;
    }
    let mac = prop(d, ADDRESS).and_then(|v| v.GetString().ok()).and_then(|m| parse_mac(&m.to_string())).map(format_mac).unwrap_or_default();
    if name.trim().is_empty() {
        if paired || low_energy(&id) || mac.is_empty() { return None; }
        name.clone_from(&mac);
    }
    let mut dev = Dev { id, name, mac, container_id: read_container_id(d), ..Dev::default() };
    if paired {
        let connected = prop(d, CONNECTED).and_then(|v| v.GetBoolean().ok());
        dev.connected = connected == Some(true);
        // Windows left the properties out: ask the device itself
        if (dev.mac.is_empty() || connected.is_none()) && let Ok(b) = open(&dev.id) {
            dev.connected |= linked(&b);
            if let Some(m) = b.BluetoothAddress().ok().filter(|&m| m != 0) {
                dev.mac = format_mac(m);
            }
            dev.container_id = dev.container_id.or_else(|| read_container_id(&b.DeviceInformation().ok()?));
        }
    }
    Some(dev)
}

fn paired() -> Vec<Dev> {
    let find = |f: windows::core::Result<HSTRING>| DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&f?, &props(), DeviceInformationKind::AssociationEndpoint);
    // both lists are read at the same time
    let asked = [find(BluetoothDevice::GetDeviceSelectorFromPairingState(true)), find(low_energy_filter(true))];
    let mut out: Vec<Dev> = vec![];
    for all in asked.into_iter().filter_map(|a| a.and_then(|a| a.join()).ok()) {
        all.into_iter().filter_map(|d| read_dev(&d, true)).for_each(|d| merge(&mut out, d));
    }
    // a headset can play without its link being reported; listing the audio devices is slow, so only when it matters
    let mut unsure = out.iter_mut().filter(|d| !d.connected && !low_energy(&d.id)).peekable();
    if unsure.peek().is_some() {
        let active_audio = active_audio_endpoints();
        unsure.for_each(|d| d.connected = bt_dev_connected(false, &d.mac, &d.name, d.container_id, &active_audio));
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// Windows answers `Ok(DeniedByUser)` and leaves the radio alone when its "let apps control device radios" privacy setting is
/// off; the switch then has to say so, or the row just stays where it was with nothing explaining it (#933).
pub(crate) fn denied_note() -> String {
    tr!("rust_settings.windows_does_not_let_apps_control_radios").into()
}

/// The Wi-Fi switch of the Network page turned its radio off: that is not airplane mode either.
pub(crate) fn wifi_off_alone() {
    with(|s| (s.off_alone, s.changes) = (true, s.changes + 1));
}

/// Switches the radios that `pick` takes and reads the state again. `alone`: by the radio's own switch, not airplane mode's.
fn switch_radios(on: bool, alone: bool, done: fn(), pick: impl Fn(&Radio) -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let state = if on { RadioState::On } else { RadioState::Off };
        let denied = switch(radios().iter().filter(|r| pick(r)), state) == Some(false);
        with(|s| {
            if denied {
                s.note = denied_note();
            }
            s.off_alone = alone && (s.off_alone || !on);
            s.changes += 1;
        });
        refresh(done);
    });
}

pub fn set_bluetooth(on: bool, done: fn()) {
    // the switch moves at once; the read after it puts it back if Windows refused
    with(|s| (s.bt, s.changes) = (Some(on), s.changes + 1));
    switch_radios(on, true, done, is_bluetooth);
}

pub fn set_airplane(on: bool, done: fn()) {
    // airplane mode: everything off; back from it: Wi-Fi and Bluetooth on (the radios that have a switch of their own)
    switch_radios(!on, false, done, move |r| on || is_bluetooth(r) || r.Kind().is_ok_and(|k| k == RadioKind::WiFi));
}

pub fn take_note() -> Option<String> {
    with(|s| std::mem::take(&mut s.note)).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::airplane;

    #[test]
    fn a_radio_switched_off_by_its_own_switch_is_not_airplane_mode() {
        assert_eq!(airplane(Some(true), false), Some(true)); // its own switch, a key or Windows itself
        assert_eq!(airplane(Some(true), true), Some(false)); // #4501
        assert_eq!(airplane(Some(false), false), Some(false));
        assert_eq!(airplane(None, true), None, "no radios: no switch");
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// What Windows itself filled in, without the fallbacks of `read_dev`.
    fn print(d: &DeviceInformation) {
        let flag = |n| prop(d, n).and_then(|v| v.GetBoolean().ok());
        let mac = prop(d, ADDRESS).and_then(|v| v.GetString().ok()).map(|m| m.to_string());
        let (id, name) = (d.Id().unwrap_or_default(), d.Name().unwrap_or_default());
        println!("{name:?} {id}\n    address={mac:?} connected={:?} can_pair={:?} container={:x?}", flag(CONNECTED), flag(CAN_PAIR), read_container_id(d));
    }

    #[test]
    #[ignore] // prints this machine's paired devices: cargo test -p rust-settings bt::live::print_paired -- --ignored --nocapture
    fn print_paired() {
        for f in [BluetoothDevice::GetDeviceSelectorFromPairingState(true), low_energy_filter(true)] {
            let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&f.unwrap(), &props(), DeviceInformationKind::AssociationEndpoint);
            all.and_then(|a| a.join()).unwrap().into_iter().for_each(|d| print(&d));
        }
        let t0 = std::time::Instant::now();
        let list = paired();
        println!("the list, read in {:?}:", t0.elapsed());
        list.iter().for_each(|d| println!("    {d:x?}"));
    }

    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

    #[test]
    #[ignore] // looks for devices in range, up to 30 s: cargo test -p rust-settings bt::live::print_nearby -- --ignored --nocapture
    fn print_nearby() {
        let t0 = *T0.get_or_init(std::time::Instant::now);
        println!("radios: {:?}", radios().iter().map(|r| (r.Kind(), r.State())).collect::<Vec<_>>()); // nothing is found with the radio off
        read();
        if state().bt != Some(true) { return; }
        scan::find(|| println!("{:?}: {} listed", T0.get().map(|t| t.elapsed()), state().nearby.len()));
        while state().search == Search::Running {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        println!("{:?} after {:?}", state().search, t0.elapsed());
        for d in state().nearby {
            println!("{d:x?}");
            scan::found(&d.id).iter().for_each(print);
        }
    }
}
