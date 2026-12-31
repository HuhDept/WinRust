//! topbar flyouts: Bluetooth paired devices and connect / disconnect (#768).
//! (split out of fly.rs; shares its items through `super::*`).

use super::*;
use winrust_common::bt::{AudioEndpoint, ConnectOutcome, active_audio_endpoints, bt_dev_connected, format_mac, toggle_audio_connection};

mod le;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BtDev {
    pub id: String,
    pub name: String,
    pub mac: String,
    pub connected: bool,
    pub audio: bool,
}

/// One discovered device before the list is deduplicated and ordered.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct BtFound {
    pub name: String,
    pub mac: String,
    pub connected: bool, // driver / PnP connection flag, before audio endpoint matching
    pub container_id: Option<u128>,
    pub root: bool, // paired device node, not a short-named child service
}

/// Only classic BR/EDR audio rows can use the audio connect / disconnect action; LE HID connects itself.
pub(super) fn bt_toggleable(d: &BtDev) -> bool {
    d.audio
}

/// The "Connect" hint must match [`bt_toggleable`] and the action in `fly/actions.rs`.
pub(super) fn bt_connect_hint(d: &BtDev, open: bool, busy: bool) -> bool {
    bt_toggleable(d) && !d.connected && open && !busy
}

pub(super) struct BtSnapshot {
    pub on: Option<bool>,
    pub devs: Vec<BtDev>,
}

/// Bluetooth panel rows in logical px: (top, bottom) per paired device (connected ones get taller cards),
/// y of the "Paired devices" label when disconnected ones are present, and the panel height.
pub(super) fn bt_rows_for(devs: &[BtDev]) -> (Vec<(i32, i32)>, Option<i32>, i32) {
    let (mut y, mut rows, mut label) = (64, Vec::with_capacity(devs.len()), None);
    for dev in devs {
        if dev.connected {
            rows.push((y, y + 60));
            y += 70;
        } else {
            if label.is_none() {
                label = Some(y);
                y += 26;
            }
            rows.push((y, y + 46));
            y += 46;
        }
    }
    (rows, label, y + if devs.is_empty() { 70 } else { 10 } + 44)
}

pub(super) fn bt_rows() -> (Vec<(i32, i32)>, Option<i32>, i32) {
    BT_DEVS.with_borrow(|d| bt_rows_for(d))
}

fn bt_api_available() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| unsafe {
        let h = windows_sys::Win32::System::LibraryLoader::LoadLibraryExW(wide("bluetoothapis.dll").as_ptr(), null_mut(), 0x800 /* System32 only */);
        if !h.is_null() {
            windows_sys::Win32::Foundation::FreeLibrary(h);
            true
        } else {
            false
        }
    })
}

unsafe fn win32_bt_radio_on() -> bool {
    use windows_sys::Win32::Devices::Bluetooth::*;
    let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
    let mut radio = null_mut();
    let find = unsafe { BluetoothFindFirstRadio(&params, &mut radio) };
    if find.is_null() {
        return false;
    }
    if !radio.is_null() {
        unsafe { CloseHandle(radio); }
    }
    unsafe { BluetoothFindRadioClose(find); }
    true
}

/// Reads the Bluetooth radio state and paired devices using synchronous Win32 Bluetooth APIs
/// plus active Core Audio Bluetooth endpoints (avoids WinRT broker stalls when elevated).
/// Always called on a worker thread.
pub(super) fn read_bt() -> BtSnapshot {
    use windows_sys::Win32::Devices::Bluetooth::*;
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    if !bt_api_available() {
        return BtSnapshot { on: crate::quick::bluetooth(), devs: Vec::new() };
    }
    let radio_on = unsafe { win32_bt_radio_on() };
    if !radio_on {
        return BtSnapshot { on: crate::quick::bluetooth().map(|_| false), devs: Vec::new() };
    }
    let active_audio = active_audio_endpoints();
    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1,
        fReturnRemembered: 1,
        fReturnUnknown: 0,
        fReturnConnected: 1,
        fIssueInquiry: 0,
        cTimeoutMultiplier: 0,
        hRadio: null_mut(),
    };
    let mut info = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    let mut classic = Vec::new();
    unsafe {
        let find = BluetoothFindFirstDevice(&params, &mut info);
        if !find.is_null() {
            loop {
                classic.push(BtFound {
                    name: wstr(&info.szName),
                    mac: format_mac(info.Address.Anonymous.ullLong),
                    connected: info.fConnected != 0,
                    container_id: None,
                    root: true,
                });
                if BluetoothFindNextDevice(find, &mut info) == 0 {
                    break;
                }
            }
            BluetoothFindDeviceClose(find);
        }
    }
    BtSnapshot { on: Some(true), devs: bt_dev_list(classic, le::pnp_devices(), &active_audio) }
}

#[derive(Default)]
struct Group {
    name: String,
    macs: Vec<String>,
    cids: Vec<u128>,
    connected: bool,
    audio: bool,
    root: bool,
}

/// Merges classic and PnP nodes of the same MAC or valid container (connected OR, device name preferred),
/// resolves connected state and orders the rows (connected first, then by name), max 8.
fn bt_dev_list(classic: Vec<BtFound>, pnp: Vec<BtFound>, active_audio: &[AudioEndpoint]) -> Vec<BtDev> {
    // BluetoothFindFirstDevice has no container; the PnP node with the same address does.
    let classic: Vec<BtFound> = classic.into_iter().map(|mut f| {
        f.container_id = pnp.iter().filter(|p| p.mac == f.mac).find_map(|p| p.container_id);
        f
    }).collect();
    let mut groups: Vec<Group> = Vec::new();
    for (src, audio) in [(classic, true), (pnp, false)] {
        for f in src {
            if f.name.trim().is_empty() || f.mac.is_empty() {
                continue;
            }
            let hit = groups.iter().position(|g| {
                g.macs.contains(&f.mac) || f.container_id.is_some_and(|c| g.cids.contains(&c))
            });
            if let Some(i) = hit {
                let g = &mut groups[i];
                // Root and classic names win over child service names ("HID", "... Hands-Free AG").
                if !g.audio && f.root && (!g.root || f.name.len() < g.name.len()) { g.name = f.name; }
                if !g.macs.contains(&f.mac) { g.macs.push(f.mac); }
                if let Some(c) = f.container_id && !g.cids.contains(&c) { g.cids.push(c); }
                g.connected |= f.connected;
                g.audio |= audio;
            } else {
                groups.push(Group {
                    name: f.name,
                    macs: vec![f.mac],
                    cids: f.container_id.into_iter().collect(),
                    connected: f.connected,
                    audio,
                    root: f.root,
                });
            }
        }
    }
    // A later node can bridge two groups through MAC and container; coalesce until stable.
    loop {
        let pair = (0..groups.len()).flat_map(|a| ((a + 1)..groups.len()).map(move |b| (a, b)))
            .find(|&(a, b)| groups[a].macs.iter().any(|m| groups[b].macs.contains(m))
                || groups[a].cids.iter().any(|c| groups[b].cids.contains(c)));
        let Some((a, b)) = pair else { break };
        let g = std::mem::take(&mut groups[b]);
        if !groups[a].audio && g.root && (!groups[a].root || g.name.len() < groups[a].name.len()) { groups[a].name = g.name; }
        for mac in g.macs { if !groups[a].macs.contains(&mac) { groups[a].macs.push(mac); } }
        for cid in g.cids { if !groups[a].cids.contains(&cid) { groups[a].cids.push(cid); } }
        groups[a].connected |= g.connected;
        groups[a].audio |= g.audio;
        groups[a].root |= g.root;
        groups.remove(b);
    }
    let mut devs: Vec<BtDev> = groups.into_iter().filter_map(|g| {
        let mac = g.macs.into_iter().next()?;
        let connected = bt_dev_connected(g.connected, &mac, &g.name, g.cids.first().copied(), active_audio);
        Some(BtDev { id: mac.clone(), name: g.name, mac, connected, audio: g.audio })
    }).collect();
    devs.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    devs.truncate(8);
    devs
}

pub(super) fn bt_toggle_conn(dev: BtDev, connect: bool) {
    let started = unsafe { now_ms() };
    BT_BUSY.set(Some((dev.id.clone(), connect, started)));
    NOTE.set(String::new());
    crate::shared::spawn(move || {
        match toggle_audio_connection(&dev.mac, &dev.name, None, connect) {
            ConnectOutcome::Initiated => {
                thread::sleep(std::time::Duration::from_secs(2));
            }
            ConnectOutcome::NotAudio => {
                let msg = if connect {
                    tf!(
                        "«{}» подключается сам, когда включён",
                        "\"{}\" connects by itself when it is on", id: "\"{}\" terhubung sendiri saat menyala", ar: "يتصل \"{}\" تلقائيًا عند تشغيله",
                        ja: "「{}」は電源が入っていると自動で接続されます",
                        pt: "\"{}\" conecta sozinho quando está ligado",
                        zh: "“{}”开启后会自行连接",
                        es: "«{}» se conecta solo cuando está encendido",
                        de: "„{}“ verbindet sich selbst, wenn eingeschaltet",
                        fr: "« {} » se connecte seul lorsqu’il est allumé",
                        tr: "\"{}\" açıkken kendisi bağlanır",
                        tw: "「{}」開啟後會自行連線", uk: "«{}» підключається автоматично, коли увімкнено", pl: "„{}” łączy się samo, gdy jest włączone",
                        dev.name
                    )
                } else {
                    tf!(
                        "Не удалось отключить «{}»",
                        "Could not disconnect \"{}\"", id: "Tidak dapat memutus \"{}\"", ar: "تعذر قطع اتصال \"{}\"",
                        ja: "「{}」を切断できませんでした",
                        pt: "Não foi possível desconectar \"{}\"",
                        zh: "无法断开“{}”",
                        es: "No se pudo desconectar «{}»",
                        de: "„{}“ konnte nicht getrennt werden",
                        fr: "Impossible de déconnecter « {} »",
                        tr: "\"{}\" bağlantısı kesilemedi",
                        tw: "無法中斷「{}」的連線", uk: "Не вдалося від'єднати «{}»", pl: "Nie udało się rozłączyć „{}”",
                        dev.name
                    )
                };
                if let Ok(mut slot) = BT_NOTE.lock() {
                    *slot = Some(msg);
                }
            }
            ConnectOutcome::Failed => {
                let msg = if connect {
                    tf!(
                        "Не удалось подключить «{}»",
                        "Could not connect \"{}\"", id: "Tidak dapat menghubungkan \"{}\"", ar: "تعذر الاتصال بـ\"{}\"",
                        ja: "「{}」に接続できませんでした",
                        pt: "Não foi possível conectar \"{}\"",
                        zh: "无法连接“{}”",
                        es: "No se pudo conectar «{}»",
                        de: "„{}“ konnte nicht verbunden werden",
                        fr: "Impossible de connecter « {} »",
                        tr: "\"{}\" bağlanamadı",
                        tw: "無法連線至「{}」", uk: "Не вдалося підключити «{}»", pl: "Nie udało się połączyć z „{}”",
                        dev.name
                    )
                } else {
                    tf!(
                        "Не удалось отключить «{}»",
                        "Could not disconnect \"{}\"", id: "Tidak dapat memutus \"{}\"", ar: "تعذر قطع اتصال \"{}\"",
                        ja: "「{}」を切断できませんでした",
                        pt: "Não foi possível desconectar \"{}\"",
                        zh: "无法断开“{}”",
                        es: "No se pudo desconectar «{}»",
                        de: "„{}“ konnte nicht getrennt werden",
                        fr: "Impossible de déconnecter « {} »",
                        tr: "\"{}\" bağlantısı kesilemedi",
                        tw: "無法中斷「{}」的連線", uk: "Не вдалося від'єднати «{}»", pl: "Nie udało się rozłączyć „{}”",
                        dev.name
                    )
                };
                if let Ok(mut slot) = BT_NOTE.lock() {
                    *slot = Some(msg);
                }
            }
        }
        bt_changed();
    });
}

#[cfg(test)]
mod tests {
    use super::{AudioEndpoint, BtDev, BtFound, bt_connect_hint, bt_dev_list, bt_rows_for, bt_toggleable, read_bt};

    fn dev(id: &str, name: &str, connected: bool, audio: bool) -> BtDev {
        BtDev { id: id.into(), name: name.into(), mac: "00112233AABB".into(), connected, audio }
    }

    fn found(name: impl Into<String>, mac: impl Into<String>, connected: bool, container_id: Option<u128>) -> BtFound {
        BtFound { name: name.into(), mac: mac.into(), connected, container_id, root: true }
    }

    fn child(name: impl Into<String>, mac: impl Into<String>, connected: bool, container_id: Option<u128>) -> BtFound {
        BtFound { name: name.into(), mac: mac.into(), connected, container_id, root: false }
    }

    /// #4428: the flyout must list paired LE HID peripherals alongside classic audio devices,
    /// even though BluetoothFindFirstDevice only sees classic BR/EDR devices.
    #[test]
    fn le_keyboard_and_mouse_are_listed_alongside_classic_headphones() {
        // Classic rows start without a container; the PnP node with the same MAC supplies it.
        let classic = vec![found("Soundcore Space One", "00112233AABB", true, None)];
        let pnp = vec![
            found("Soundcore Space One", "00112233AABB", true, Some(33)),
            found("Ajazz 820 MAZ", "AABBCCDDEE01", true, Some(11)),
            found("IGNIX V1 R2", "AABBCCDDEE02", true, Some(22)),
        ];
        let audio = [AudioEndpoint {
            dev_id: "BTHENUM\\{0000110b-0000-1000-8000-00805f9b34fb}_VID&0001039B_PID&0000\\00112233AABB".into(),
            friendly_name: "Soundcore Space One".into(),
            interface_name: "Soundcore Space One Hands-Free AG Audio".into(),
            container_id: Some(33),
        }];
        let devs = bt_dev_list(classic, pnp, &audio);
        assert_eq!(
            devs.iter().map(|d| (d.name.as_str(), d.connected, d.audio)).collect::<Vec<_>>(),
            vec![
                ("Ajazz 820 MAZ", true, false),
                ("IGNIX V1 R2", true, false),
                ("Soundcore Space One", true, true),
            ]
        );
    }

    #[test]
    fn child_nodes_merge_with_parent_and_keep_classic_audio_control() {
        let classic = vec![found("Soundcore Space One", "00112233AABB", false, None)];
        // Child service nodes appear before their parent in PnP enumeration.
        let pnp = vec![
            child("Soundcore Space One Hands-Free AG", "00112233AABB", true, Some(33)),
            child("Soundcore Space One LE", "00112233AACC", true, Some(33)),
            child("HID", "AABBCCDDEE01", false, Some(11)),
            found("Ajazz 820 MAZ", "AABBCCDDEE01", true, Some(11)),
        ];
        let devs = bt_dev_list(classic, pnp, &[]);
        assert_eq!(
            devs.iter().map(|d| (d.name.as_str(), d.connected, d.audio)).collect::<Vec<_>>(),
            vec![
                ("Ajazz 820 MAZ", true, false),
                ("Soundcore Space One", true, true),
            ]
        );
    }

    #[test]
    fn invalid_containers_are_preserved_without_blocking_dedup() {
        let local = 0x0000_0000_0000_0000_FFFF_FFFF_FFFF_FFFF;
        let classic = vec![found("Soundcore Space One", "00112233AABB", false, None)];
        let pnp = vec![
            found("Soundcore Space One", "00112233AABB", true, Some(33)),
            found("Local Node", "AABBCCDDEE01", false, Some(local)),
            found("Zero Node", "AABBCCDDEE02", false, Some(0)),
            found("Unknown", "AABBCCDDEE03", true, None),
        ];
        let devs = bt_dev_list(classic, pnp, &[]);
        assert_eq!(devs.len(), 4);
        assert!(devs.iter().any(|d| d.name == "Soundcore Space One" && d.connected && d.audio));
        assert!(devs.iter().any(|d| d.name == "Unknown" && d.connected && !d.audio));
        assert!(devs.iter().any(|d| d.name == "Local Node" && !d.audio));
        assert!(devs.iter().any(|d| d.name == "Zero Node" && !d.audio));
    }

    #[test]
    fn bt_rows_layout_matches_connected_and_paired_sections() {
        let (empty, lbl, h) = bt_rows_for(&[]);
        assert!(empty.is_empty());
        assert_eq!(lbl, None);
        assert_eq!(h, 64 + 70 + 44);

        let (rows, lbl, h) = bt_rows_for(&[dev("1", "Buds", true, true), dev("2", "Speaker", false, true), dev("3", "Mouse", false, false)]);
        assert_eq!(rows, vec![(64, 124), (160, 206), (206, 252)]);
        assert_eq!(lbl, Some(134));
        assert_eq!(h, 252 + 10 + 44);
    }

    #[test]
    fn bt_list_dedups_classic_and_le_and_keeps_row_limit() {
        let classic = vec![
            found("Soundcore Space One", "00112233AABB", true, None),
            found("Dual", "112233445566", true, None),
        ];
        let mut pnp = vec![
            found("Soundcore Space One", "00112233AABB", true, Some(33)), // same MAC
            found("Dual PnP", "112233445566", true, Some(44)), // same MAC, supplies classic container
            found("Dual GATT", "AABBCCDDEE01", true, Some(44)), // same container, different MAC
            found("Ignored radio", "", true, None),
            found("  ", "AABBCCDDEE03", true, None),
        ];
        for i in 0..8 {
            pnp.push(found(format!("LE {}", i), format!("AABBCCDDEE{:02X}", i + 16), false, Some(100 + i)));
        }
        let devs = bt_dev_list(classic, pnp, &[]);
        assert_eq!(devs.len(), 8);
        assert_eq!(devs.iter().filter(|d| d.name == "Dual").count(), 1);
        assert_eq!(devs.iter().filter(|d| d.name == "Soundcore Space One").count(), 1);
        assert_eq!((devs[0].name.as_str(), devs[0].audio), ("Dual", true));
        assert!(devs.iter().all(|d| !d.name.trim().is_empty() && !d.mac.is_empty()));
    }

    #[test]
    fn short_child_service_name_does_not_replace_root_name() {
        let pnp = vec![
            child("HID", "AABBCCDDEE01", false, Some(11)),
            found("Ajazz 820 MAZ", "AABBCCDDEE01", true, Some(11)),
        ];
        let devs = bt_dev_list(Vec::new(), pnp, &[]);
        assert_eq!(devs.len(), 1);
        assert_eq!(devs[0].name, "Ajazz 820 MAZ");
        assert!(devs[0].connected);
    }

    #[test]
    fn connect_hint_and_action_gate_match() {
        let le = dev("1", "Ajazz 820 MAZ", false, false);
        assert!(!bt_toggleable(&le));
        assert!(!bt_connect_hint(&le, true, false));
        let audio = dev("2", "Soundcore Space One", false, true);
        assert!(bt_toggleable(&audio));
        assert!(bt_connect_hint(&audio, true, false));
        assert!(!bt_connect_hint(&audio, false, false));
        assert!(!bt_connect_hint(&audio, true, true));
        let connected = dev("3", "Buds", true, true);
        assert!(!bt_connect_hint(&connected, true, false));
    }

    #[test]
    #[ignore = "reads live Bluetooth hardware"]
    fn live_read_bt_lists_paired_devices() {
        let snap = read_bt();
        println!("on={:?} devs={:?}", snap.on, snap.devs);
    }
}
