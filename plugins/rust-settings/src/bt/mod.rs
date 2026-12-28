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
        Enumeration::DeviceInformation,
        Radios::{Radio, RadioKind, RadioState},
    },
    Foundation::IPropertyValue,
    core::{HSTRING, Interface},
};
use winrust_common::{
    bt::{active_audio_endpoints, bt_dev_connected, format_mac, parse_mac},
    radios::switch,
};

mod device;
pub use device::{connect, disconnect, pair, unpair};

#[derive(Clone, Debug, PartialEq)]
pub struct Dev {
    pub id: String,
    pub name: String,
    pub mac: String,
    pub container_id: Option<u128>,
    pub connected: bool,
}

impl Dev {
    pub fn same_device(&self, other: &Self) -> bool {
        self.id == other.id || (!self.mac.is_empty() && self.mac == other.mac)
    }
}

#[derive(Default, Clone)]
pub struct State {
    pub bt: Option<bool>,        // a Bluetooth radio: on or off; None without one
    pub air: Option<bool>,       // every radio is off
    pub paired: Vec<Dev>,
    pub nearby: Vec<Dev>,
    pub scanning: bool,
    pub note: String,            // the outcome of the last pairing / removal
}

static STATE: Mutex<State> = Mutex::new(State { bt: None, air: None, paired: vec![], nearby: vec![], scanning: false, note: String::new() });
pub(super) static BUSY: AtomicBool = AtomicBool::new(false);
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

/// Radio and device lists, read again in a thread (one at a time); `done` runs afterwards (to repaint).
pub fn refresh(done: impl FnOnce() + Send + 'static) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let rs = radios();
        let bt: Vec<_> = rs.iter().filter(|r| r.Kind().is_ok_and(|k| k == RadioKind::Bluetooth)).collect();
        let bt_on = (!bt.is_empty()).then(|| bt.iter().any(|r| r.State().is_ok_and(|s| s == RadioState::On)));
        let air = (!rs.is_empty()).then(|| rs.iter().all(|r| r.State().is_ok_and(|s| s != RadioState::On)));
        let paired = if bt_on == Some(true) { list(true) } else { vec![] };
        with(|s| (s.bt, s.air, s.paired) = (bt_on, air, paired));
        BUSY.store(false, Relaxed);
        done();
    });
}

fn property(dev: &DeviceInformation, key: &str) -> Option<IPropertyValue> {
    dev.Properties().ok()?.Lookup(&HSTRING::from(key)).ok()?.cast().ok()
}

fn read_container_id(dev: &DeviceInformation) -> Option<u128> {
    let guid = property(dev, "System.Devices.ContainerId")?.GetGuid().ok()?;
    let raw = guid.to_u128();
    (raw != 0).then_some(raw)
}

fn list(paired: bool) -> Vec<Dev> {
    const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
    const CONNECTED: &str = "System.Devices.Aep.IsConnected";
    let props = windows_collections::IIterable::<HSTRING>::from(vec![
        ADDRESS.into(), CONNECTED.into(), "System.Devices.ContainerId".into(),
    ]);
    // Start both inquiries before waiting. A failed transport must not hide the other one.
    let find = |sel| DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&sel, &props);
    let classic = BluetoothDevice::GetDeviceSelectorFromPairingState(paired).and_then(find);
    let le = BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired).and_then(find);
    let active_audio = if paired { active_audio_endpoints() } else { vec![] };
    let mut out = vec![];
    for (classic, query) in [(true, classic), (false, le)] {
        let Ok(all) = query.and_then(|a| a.join()) else { continue };
        out.extend(all.into_iter().filter_map(|d| {
            let (id, name) = (d.Id().ok()?.to_string(), d.Name().ok()?.to_string());
            if name.trim().is_empty() {
                return None;
            }
            let (driver_connected, mac, container_id) = if paired && classic {
                let bt = BluetoothDevice::FromIdAsync(&HSTRING::from(&id)).and_then(|a| a.join()).ok();
                let conn = bt.as_ref().and_then(|b| b.ConnectionStatus().ok()).is_some_and(|c| c.0 == 1);
                let mac = bt.as_ref().and_then(|b| b.BluetoothAddress().ok()).filter(|&m| m != 0);
                let cid = read_container_id(&d)
                    .or_else(|| bt.as_ref()?.DeviceInformation().ok().and_then(|di| read_container_id(&di)));
                (conn, mac, cid)
            } else {
                // Read the endpoint without opening a connection to a nearby LE device.
                let conn = paired && property(&d, CONNECTED).and_then(|v| v.GetBoolean().ok()).unwrap_or(false);
                (conn, None, read_container_id(&d))
            };
            let mac = mac.or_else(|| parse_mac(&property(&d, ADDRESS)?.GetString().ok()?.to_string()))
                .map(format_mac).unwrap_or_default();
            let connected = if paired && classic {
                bt_dev_connected(driver_connected, &mac, &name, container_id, &active_audio)
            } else {
                driver_connected
            };
            Some(Dev { id, name, mac, container_id, connected })
        }));
    }
    merge(out)
}

fn merge(mut out: Vec<Dev>) -> Vec<Dev> {
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let mut unique = Vec::new();
    for d in out {
        if !unique.iter().any(|other| d.same_device(other)) {
            unique.push(d);
        }
    }
    unique
}

#[test]
fn dual_mode_devices_keep_one_connected_row_without_merging_names() {
    let dev = |id: &str, mac: &str, connected| Dev {
        id: id.into(), name: "Mouse".into(), mac: mac.into(), container_id: None, connected,
    };
    let rows = merge(vec![
        dev("classic", "112233445566", false), dev("le", "112233445566", true),
        dev("a", "", false), dev("a", "", false), dev("b", "", false),
    ]);
    assert_eq!(rows.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["le", "a", "b"]);
}

/// Windows answers `Ok(DeniedByUser)` and leaves the radio alone when its "let apps control device radios" privacy setting is
/// off; the switch then has to say so, or the row just stays where it was with nothing explaining it (#933).
pub(crate) fn denied_note() -> String {
    t!("Windows не разрешает приложениям управлять радио: Параметры → Конфиденциальность → Радиомодули", "Windows does not let apps control radios: Settings → Privacy → Radios", cs: "Windows nedovolují aplikacím ovládat bezdrátová připojení. Otevřete Nastavení → Soukromí → Bezdrátová zařízení", ar: "لا يسمح Windows للتطبيقات بالتحكم في أجهزة الراديو: الإعدادات → الخصوصية → أجهزة الراديو", ja: "Windows がアプリによる無線の操作を許可していません: 設定 → プライバシー → 無線", pt: "O Windows não permite que aplicativos controlem os rádios: Configurações → Privacidade → Rádios", zh: "Windows 不允许应用控制无线电：设置 → 隐私 → 无线电收发器", es: "Windows no permite que las aplicaciones controlen las radios: Configuración → Privacidad → Radios", de: "Windows lässt Apps die Funkgeräte nicht steuern: Einstellungen → Datenschutz → Funkgeräte", fr: "Windows n’autorise pas les applications à contrôler les radios : Paramètres → Confidentialité → Radios", tr: "Windows uygulamaların telsizleri denetlemesine izin vermiyor: Ayarlar → Gizlilik → Telsizler", tw: "Windows 不允許應用程式控制無線電：設定 → 隱私權 → 無線電", uk: "Windows не дозволяє програмам керувати радіомодулями: Параметри → Конфіденційність → Радіомодулі", pl: "Windows nie pozwala aplikacjom sterować modułami radiowymi: Ustawienia → Prywatność → Radia").into()
}

/// Switches every radio of that kind (`None`: all radios, which is airplane mode) and re-reads the state.
pub fn set(kind: Option<RadioKind>, on: bool, done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let state = if on { RadioState::On } else { RadioState::Off };
        let rs = radios();
        if switch(rs.iter().filter(|r| kind.is_none_or(|k| r.Kind().is_ok_and(|rk| rk == k))), state) == Some(false) {
            with(|s| s.note = denied_note());
        }
        BUSY.store(false, Relaxed);
        refresh(done);
    });
}

pub fn set_bluetooth(on: bool, done: impl FnOnce() + Send + 'static) {
    set(Some(RadioKind::Bluetooth), on, done);
}

pub fn set_airplane(on: bool, done: impl FnOnce() + Send + 'static) {
    // airplane mode: everything off; back from it: Wi-Fi and Bluetooth on (the radios that have a switch of their own)
    std::thread::spawn(move || {
        let state = if on { RadioState::Off } else { RadioState::On };
        let rs = radios();
        if switch(rs.iter().filter(|r| on || r.Kind().is_ok_and(|k| matches!(k, RadioKind::WiFi | RadioKind::Bluetooth))), state) == Some(false) {
            with(|s| s.note = denied_note());
        }
        BUSY.store(false, Relaxed);
        refresh(done);
    });
}

/// Looks for devices in range (it takes about ten seconds).
pub fn scan(done: impl FnOnce() + Send + 'static) {
    if with(|s| std::mem::replace(&mut s.scanning, true)) != Some(false) {
        return;
    }
    std::thread::spawn(move || {
        let found = list(false);
        with(|s| (s.nearby, s.scanning) = (found, false));
        done();
    });
}


pub fn take_note() -> Option<String> {
    with(|s| std::mem::take(&mut s.note)).filter(|n| !n.is_empty())
}
