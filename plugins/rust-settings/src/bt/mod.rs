//! Bluetooth and airplane mode through Windows.Devices.Radios / Devices.Enumeration (no admin, no Settings app): the radio switch,
//! paired devices with their connection state, pairing a nearby device and removing a paired one. The WinRT calls wait, so they
//! run in a thread and leave their result in `STATE`, which the window reads on its next refresh.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use windows::{
    Devices::{
        Bluetooth::{BluetoothDevice, BluetoothLEDevice},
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
pub use device::{connect, disconnect, pair, unpair};
pub use list::{Dev, Doing, unpaired};
use list::merge;
pub use scan::{fold, stop, unfold};

#[derive(Default, Clone)]
pub struct State {
    pub bt: Option<bool>,        // a Bluetooth radio: on or off; None without one
    pub air: Option<bool>,       // every radio is off
    pub paired: Vec<Dev>,
    pub nearby: Vec<Dev>,
    pub open: bool,              // the list of nearby devices is unfolded
    pub scanning: bool,
    pub scanned: bool,           // a search has ended since the start
    pub doing: Vec<(String, Doing)>, // the devices something runs for, by id
    pub note: String,            // the outcome of the last pairing / removal
    changes: u32,                // grows with every change made here: a read that began before one is out of date
}

impl State {
    pub fn doing(&self, id: &str) -> Option<Doing> {
        self.doing.iter().find(|(d, _)| d == id).map(|(_, what)| *what)
    }
}

static STATE: Mutex<State> = Mutex::new(State { bt: None, air: None, paired: vec![], nearby: vec![], open: false, scanning: false, scanned: false, doing: vec![], note: String::new(), changes: 0 });
static PIN_SHOWN: AtomicBool = AtomicBool::new(false);

/// A device being paired waits for the PIN in the note: it stays until the pairing ends.
pub fn pin_shown() -> bool {
    PIN_SHOWN.load(Relaxed)
}

pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

pub(super) fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.lock().ok().map(|mut s| f(&mut s))
}

fn radios() -> Vec<Radio> {
    let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default()
}

/// The reading thread: whether it runs, and whom to tell after one more read.
static READER: Mutex<(bool, Option<fn()>)> = Mutex::new((false, None));

/// Reads the radios and the paired devices again in a thread; `done` runs once they are in `STATE` (to repaint).
/// During a read another one follows it, so that a change made meanwhile is always seen.
pub fn refresh(done: fn()) {
    let Ok(mut r) = READER.lock() else { return };
    if r.0 {
        r.1 = Some(done);
        return;
    }
    r.0 = true;
    drop(r);
    std::thread::spawn(move || {
        let mut done = done;
        loop {
            read();
            done();
            let Ok(mut r) = READER.lock() else { return };
            match r.1.take() {
                Some(next) => done = next,
                None => {
                    r.0 = false;
                    return;
                }
            }
        }
    });
}

/// The same for a timer: nothing when a read runs already.
pub fn poll(done: fn()) {
    if READER.lock().is_ok_and(|r| !r.0) {
        refresh(done);
    }
}

fn read() {
    let before = with(|s| s.changes);
    let rs = radios();
    let bt: Vec<_> = rs.iter().filter(|r| r.Kind().is_ok_and(|k| k == RadioKind::Bluetooth)).collect();
    let bt_on = (!bt.is_empty()).then(|| bt.iter().any(|r| r.State().is_ok_and(|s| s == RadioState::On)));
    let air = (!rs.is_empty()).then(|| rs.iter().all(|r| r.State().is_ok_and(|s| s != RadioState::On)));
    let paired = if bt_on == Some(true) { paired() } else { vec![] };
    if bt_on != Some(true) {
        fold(); // switched off: a list left open would come back empty, without a search
    }
    with(|s| {
        if Some(s.changes) == before {
            (s.bt, s.air, s.paired) = (bt_on, air, paired);
        }
    });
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

/// A listed device; None for one without a name, or a beacon in range that cannot be paired.
fn read_dev(d: &DeviceInformation, paired: bool) -> Option<Dev> {
    let (id, name) = (d.Id().ok()?.to_string(), d.Name().ok()?.to_string());
    let beacon = || id.starts_with("BluetoothLE#") && prop(d, CAN_PAIR).and_then(|v| v.GetBoolean().ok()) == Some(false);
    if name.trim().is_empty() || !paired && beacon() {
        return None;
    }
    let mac = prop(d, ADDRESS).and_then(|v| v.GetString().ok()).and_then(|m| parse_mac(&m.to_string())).map(format_mac).unwrap_or_default();
    let mut dev = Dev { id, name, mac, ..Dev::default() };
    if paired {
        dev.container_id = read_container_id(d);
        let connected = prop(d, CONNECTED).and_then(|v| v.GetBoolean().ok());
        dev.connected = connected == Some(true);
        // Windows left the properties out: ask the device itself
        if (dev.mac.is_empty() || connected.is_none()) && let Ok(b) = BluetoothDevice::FromIdAsync(&HSTRING::from(&dev.id)).and_then(|a| a.join()) {
            dev.connected |= b.ConnectionStatus().is_ok_and(|c| c.0 == 1);
            dev.mac = b.BluetoothAddress().map(format_mac).unwrap_or_default();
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
    let active_audio = active_audio_endpoints();
    for d in &mut out {
        d.connected = bt_dev_connected(d.connected, &d.mac, &d.name, d.container_id, &active_audio);
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// Windows answers `Ok(DeniedByUser)` and leaves the radio alone when its "let apps control device radios" privacy setting is
/// off; the switch then has to say so, or the row just stays where it was with nothing explaining it (#933).
pub(crate) fn denied_note() -> String {
    t!("Windows не разрешает приложениям управлять радио: Параметры → Конфиденциальность → Радиомодули", "Windows does not let apps control radios: Settings → Privacy → Radios", ar: "لا يسمح Windows للتطبيقات بالتحكم في أجهزة الراديو: الإعدادات → الخصوصية → أجهزة الراديو", ja: "Windows がアプリによる無線の操作を許可していません: 設定 → プライバシー → 無線", pt: "O Windows não permite que aplicativos controlem os rádios: Configurações → Privacidade → Rádios", zh: "Windows 不允许应用控制无线电：设置 → 隐私 → 无线电收发器", es: "Windows no permite que las aplicaciones controlen las radios: Configuración → Privacidad → Radios", de: "Windows lässt Apps die Funkgeräte nicht steuern: Einstellungen → Datenschutz → Funkgeräte", fr: "Windows n’autorise pas les applications à contrôler les radios : Paramètres → Confidentialité → Radios", tr: "Windows uygulamaların telsizleri denetlemesine izin vermiyor: Ayarlar → Gizlilik → Telsizler", tw: "Windows 不允許應用程式控制無線電：設定 → 隱私權 → 無線電", uk: "Windows не дозволяє програмам керувати радіомодулями: Параметри → Конфіденційність → Радіомодулі", pl: "Windows nie pozwala aplikacjom sterować modułami radiowymi: Ustawienia → Prywatność → Radia").into()
}

/// Switches every radio of that kind (`None`: all radios, which is airplane mode) and re-reads the state.
pub fn set(kind: Option<RadioKind>, on: bool, done: fn()) {
    std::thread::spawn(move || {
        let state = if on { RadioState::On } else { RadioState::Off };
        let rs = radios();
        if switch(rs.iter().filter(|r| kind.is_none_or(|k| r.Kind().is_ok_and(|rk| rk == k))), state) == Some(false) {
            with(|s| s.note = denied_note());
        }
        with(|s| s.changes += 1);
        refresh(done);
    });
}

pub fn set_bluetooth(on: bool, done: fn()) {
    // the switch moves at once; the read after it puts it back if Windows refused
    with(|s| (s.bt, s.changes) = (Some(on), s.changes + 1));
    set(Some(RadioKind::Bluetooth), on, done);
}

pub fn set_airplane(on: bool, done: fn()) {
    // airplane mode: everything off; back from it: Wi-Fi and Bluetooth on (the radios that have a switch of their own)
    std::thread::spawn(move || {
        let state = if on { RadioState::Off } else { RadioState::On };
        let rs = radios();
        if switch(rs.iter().filter(|r| on || r.Kind().is_ok_and(|k| matches!(k, RadioKind::WiFi | RadioKind::Bluetooth))), state) == Some(false) {
            with(|s| s.note = denied_note());
        }
        with(|s| s.changes += 1);
        refresh(done);
    });
}

pub fn take_note() -> Option<String> {
    with(|s| std::mem::take(&mut s.note)).filter(|n| !n.is_empty())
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
        scan::scan(|| println!("{:?}: {} listed", T0.get().map(|t| t.elapsed()), state().nearby.len()));
        while !state().scanned {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        println!("ended after {:?}", t0.elapsed());
        for d in state().nearby {
            println!("{d:x?}");
            scan::found(&d.id).iter().for_each(print);
        }
    }
}
