//! Paired Bluetooth LE HID devices from SetupAPI PnP (#4428): `BluetoothFindFirstDevice` only lists classic
//! BR/EDR devices, and WinRT `DeviceInformation` can stall when the elevated bar talks to the broker.
//! One pass over present devnodes of the Bluetooth class on the reader worker thread.

use super::*;
use std::{mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::{
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::*,
            Properties::{
                DEVPKEY_Device_ContainerId, DEVPKEY_Device_FriendlyName, DEVPROPTYPE, DEVPROP_TYPE_BOOLEAN,
                DEVPROP_TYPE_GUID, DEVPROP_TYPE_STRING, DEVPROP_TYPE_UINT64,
            },
        },
        Foundation::{DEVPROPKEY, ERROR_INSUFFICIENT_BUFFER, GetLastError, INVALID_HANDLE_VALUE},
    },
    core::GUID,
};

const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29), pid: 15 };
const BT_ADDR: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a), pid: 1 }; // DEVPKEY_Bluetooth_DeviceAddress

unsafe fn prop(set: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<(DEVPROPTYPE, Vec<u8>)> {
    let (mut ty, mut n, mut buf) = (0, 0, [0u8; 512]);
    if unsafe { SetupDiGetDevicePropertyW(set, info, key, &mut ty, buf.as_mut_ptr(), buf.len() as u32, &mut n, 0) } != 0 {
        return Some((ty, buf[..(n as usize).min(buf.len())].to_vec()));
    }
    if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || n == 0 {
        return None;
    }
    let mut big = vec![0u8; n as usize];
    let ok = unsafe { SetupDiGetDevicePropertyW(set, info, key, &mut ty, big.as_mut_ptr(), big.len() as u32, &mut n, 0) } != 0;
    ok.then(|| (ty, big[..(n as usize).min(big.len())].to_vec()))
}

unsafe fn instance_id(set: HDEVINFO, info: &SP_DEVINFO_DATA) -> Option<String> {
    let mut n = 0;
    if unsafe { SetupDiGetDeviceInstanceIdW(set, info, null_mut(), 0, &mut n) } != 0
        || unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || n == 0
    {
        return None;
    }
    let mut buf = vec![0u16; n as usize];
    if unsafe { SetupDiGetDeviceInstanceIdW(set, info, buf.as_mut_ptr(), buf.len() as u32, &mut n) } == 0 {
        return None;
    }
    let len = (n as usize).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn utf16(b: &[u8]) -> String {
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&w)
}

fn mac((ty, b): (DEVPROPTYPE, Vec<u8>)) -> String {
    if ty & 0xFF == DEVPROP_TYPE_STRING {
        return winrust_common::bt::parse_mac(&utf16(&b)).map(winrust_common::bt::format_mac).unwrap_or_default();
    }
    if ty & 0xFF == DEVPROP_TYPE_UINT64 {
        return b
            .get(..8)
            .and_then(|v| v.try_into().ok())
            .map(u64::from_le_bytes)
            .filter(|&v| v != 0)
            .map(winrust_common::bt::format_mac)
            .unwrap_or_default();
    }
    String::new()
}

fn container(raw: Option<(DEVPROPTYPE, Vec<u8>)>) -> Option<u128> {
    let (ty, b) = raw?;
    if ty & 0xFF != DEVPROP_TYPE_GUID {
        return None;
    }
    let b = crate::devbat::valid_container(Some(b))?;
    let g = windows::core::GUID::from_values(
        u32::from_le_bytes(b[..4].try_into().ok()?),
        u16::from_le_bytes(b[4..6].try_into().ok()?),
        u16::from_le_bytes(b[6..8].try_into().ok()?),
        b[8..16].try_into().ok()?,
    );
    Some(g.to_u128())
}

/// Only Bluetooth remote-device enumerators: local USB/ACPI radios and HID\ children have other prefixes.
fn is_remote_bt(id: &str) -> bool {
    id.split_once('\\').is_some_and(|(enumerator, _)| {
        ["BTHLEENUM", "BTHLEDEVICE", "BTHLE", "BTHENUM"].iter().any(|e| enumerator.eq_ignore_ascii_case(e))
    })
}

/// Validated 48-bit address from a paired root's `DEV_`/`BOND_` object segment (never from an instance/service suffix).
/// Real roots carry an instance suffix, e.g. `BTHLE\Dev_aabbccddeeff\7&151f8c91&0&aabbccddeeff`
/// and `BTHENUM\DEV_F44EFD00C255\8&495D9F9&0&BLUETOOTHDEVICE_...`.
fn root_mac(id: &str) -> Option<String> {
    let mut parts = id.split('\\');
    if !is_remote_bt(id) {
        return None;
    }
    let obj = parts.nth(1)?;
    if parts.next().is_some_and(|_| parts.next().is_some()) {
        return None; // deeper than enumerator\object\instance: a child devnode
    }
    let hex = if obj.len() == 16 && obj.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("DEV_")) {
        &obj[4..]
    } else if obj.len() == 17 && obj.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("BOND_")) {
        &obj[5..]
    } else {
        return None; // GUID service children are not paired-device roots
    };
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let addr = u64::from_str_radix(hex, 16).ok().filter(|&v| v != 0)?;
    Some(winrust_common::bt::format_mac(addr))
}

#[cfg(test)]
fn is_root_node(id: &str) -> bool {
    root_mac(id).is_some()
}

#[derive(Clone)]
struct RawProps {
    addr: Option<(DEVPROPTYPE, Vec<u8>)>,
    container: Option<(DEVPROPTYPE, Vec<u8>)>,
    name: Option<(DEVPROPTYPE, Vec<u8>)>,
    connected: Option<(DEVPROPTYPE, Vec<u8>)>,
}

/// Turns one PnP node's properties into a candidate; `BT_ADDR` is a device-interface key and may be absent,
/// so a recognized root may supply its own `DEV_` address, while children need a property address or container.
fn read_node(id: &str, raw: RawProps) -> Option<BtFound> {
    if !is_remote_bt(id) {
        return None;
    }
    let root = root_mac(id);
    let mac = raw.addr.map(mac).filter(|m| !m.is_empty()).or_else(|| root.clone())?;
    let cid = container(raw.container);
    // A child GATT/HID service node without a container cannot be tied to a device.
    if root.is_none() && cid.is_none() {
        return None;
    }
    let name = raw.name.map(|(_, b)| utf16(&b)).unwrap_or_default();
    if name.trim().is_empty() {
        return None;
    }
    // Same property as devbat: a paired node stays "present" while it is off; missing means not connected.
    let connected = raw.connected.is_some_and(|(ty, b)| ty & 0xFF == DEVPROP_TYPE_BOOLEAN && b.first().copied().unwrap_or(0) != 0);
    Some(BtFound { name, mac, connected, container_id: cid, root: root.is_some() })
}

/// Paired classic and LE PnP nodes with their PnP connection state, root device names first.
/// HID peripherals get no audio connect/disconnect action.
pub(super) fn pnp_devices() -> Vec<BtFound> {
    let mut out: Vec<BtFound> = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(&GUID_DEVCLASS_BLUETOOTH, null(), null_mut(), DIGCF_PRESENT);
        if set == INVALID_HANDLE_VALUE as HDEVINFO {
            return Vec::new();
        }
        let mut info: SP_DEVINFO_DATA = zeroed();
        info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        let mut i = 0;
        while SetupDiEnumDeviceInfo(set, i, &mut info) != 0 {
            i += 1;
            let Some(id) = instance_id(set, &info) else { continue };
            if !is_remote_bt(&id) {
                continue;
            }
            let raw = RawProps {
                addr: prop(set, &info, &BT_ADDR),
                container: prop(set, &info, &DEVPKEY_Device_ContainerId),
                name: prop(set, &info, &DEVPKEY_Device_FriendlyName),
                connected: prop(set, &info, &CONNECTED),
            };
            if let Some(node) = read_node(&id, raw) {
                out.push(node);
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out.sort_by_key(|d| !d.root);
    out
}

#[cfg(test)]
mod tests {
    use super::{
        RawProps, container, is_remote_bt, is_root_node, mac, read_node, root_mac, utf16, DEVPROPTYPE, DEVPROP_TYPE_BOOLEAN,
        DEVPROP_TYPE_GUID, DEVPROP_TYPE_STRING, DEVPROP_TYPE_UINT64,
    };

    const LE_ROOT: &str = r"BTHLE\Dev_aabbccddeeff\7&151f8c91&0&aabbccddeeff";
    const CLASSIC_ROOT: &str = r"BTHENUM\DEV_F44EFD00C255\8&495D9F9&0&BLUETOOTHDEVICE_F44EFD00C255";
    const AUDIO_CHILD: &str = r"BTHENUM\{0000110b-0000-1000-8000-00805f9b34fb}_VID&0001039B_PID&0000\00112233AABB";
    const CID: u128 = 0x01020304_0506_0708_090a_0b0c0d0e0f10;

    fn none() -> RawProps {
        RawProps { addr: None, container: None, name: None, connected: None }
    }
    fn wstr(s: &str) -> (DEVPROPTYPE, Vec<u8>) {
        (DEVPROP_TYPE_STRING, s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect())
    }
    fn guid() -> (DEVPROPTYPE, Vec<u8>) {
        (DEVPROP_TYPE_GUID, [4, 3, 2, 1, 6, 5, 8, 7, 9, 10, 11, 12, 13, 14, 15, 16].to_vec())
    }
    fn boolean(v: bool) -> (DEVPROPTYPE, Vec<u8>) {
        (DEVPROP_TYPE_BOOLEAN, vec![v as u8])
    }
    fn u64_addr(v: u64) -> (DEVPROPTYPE, Vec<u8>) {
        (DEVPROP_TYPE_UINT64, v.to_le_bytes().to_vec())
    }

    #[test]
    fn le_address_decodes_string_and_uint64() {
        let s = "aabbccddeeff\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(mac((DEVPROP_TYPE_STRING, s)), "AABBCCDDEEFF");
        assert_eq!(mac((DEVPROP_TYPE_UINT64, 0x1122_3344_5566u64.to_le_bytes().to_vec())), "112233445566");
        assert_eq!(mac((DEVPROP_TYPE_UINT64, 0u64.to_le_bytes().to_vec())), "");
        assert_eq!(mac((DEVPROP_TYPE_STRING, Vec::new())), "");
    }

    #[test]
    fn le_container_decodes_guid_and_rejects_local_zero_short() {
        let b = guid().1;
        assert_eq!(container(Some((DEVPROP_TYPE_GUID, b.clone()))), Some(CID));
        assert_eq!(container(Some((DEVPROP_TYPE_STRING, b))), None);
        assert_eq!(container(Some((DEVPROP_TYPE_GUID, [0u8; 16].to_vec()))), None);
        // {00000000-0000-0000-FFFF-FFFFFFFFFFFF}
        let local = [0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        assert_eq!(container(Some((DEVPROP_TYPE_GUID, local.to_vec()))), None);
        for n in 0..16 {
            assert_eq!(container(Some((DEVPROP_TYPE_GUID, vec![1u8; n]))), None);
        }
        assert_eq!(utf16(&[b'A', 0, b'B', 0, 0, 0]), "AB");
    }

    #[test]
    fn le_instance_ids_select_remote_device_roots() {
        assert!(is_remote_bt(LE_ROOT));
        assert!(is_remote_bt(CLASSIC_ROOT));
        assert!(is_remote_bt(AUDIO_CHILD));
        assert!(is_root_node(LE_ROOT));
        assert!(is_root_node(CLASSIC_ROOT));
        assert!(is_root_node(r"BTHLEENUM\BOND_AABBCCDDEE01\7&1&AABBCCDDEE01"));
        assert!(!is_root_node(AUDIO_CHILD));
        assert!(!is_root_node(r"BTHLEENUM\{0000180f-0000-1000-8000-00805f9b34fb}\7&1&AABBCCDDEE01"));
        assert!(!is_root_node(r"BTHLE\Dev_aabbccddeeff\7&151f8c91&0&aabbccddeeff\HID"));
        assert!(!is_remote_bt(r"USB\VID_0BDA&PID_8771\7&1"));
        assert!(!is_remote_bt(r"HID\VID_04F2&PID_0001\7&1"));
        assert!(!is_remote_bt("BTHLEENUM"));
    }

    /// Actual Windows paired-device instance IDs carry an instance suffix after their `DEV_` object segment.
    #[test]
    fn real_paired_roots_with_instance_suffix_are_recognized() {
        assert_eq!(root_mac(LE_ROOT).as_deref(), Some("AABBCCDDEEFF"));
        assert_eq!(root_mac(CLASSIC_ROOT).as_deref(), Some("F44EFD00C255"));
        assert!(is_remote_bt(LE_ROOT), "LE root with an instance suffix must be recognized");
        assert!(is_remote_bt(CLASSIC_ROOT), "classic root with an instance suffix must be recognized");
        assert!(is_root_node(LE_ROOT), "LE root with an instance suffix must be recognized");
        assert!(is_root_node(CLASSIC_ROOT), "classic root with an instance suffix must be recognized");
        assert!(!is_root_node(AUDIO_CHILD));
    }

    #[test]
    fn pnp_roots_recover_validated_address_when_interface_property_is_absent() {
        let raw = RawProps { name: Some(wstr("Ajazz 820 MAZ")), connected: Some(boolean(true)), ..none() };
        // No BT_ADDR, no container: an actual paired LE root still stands on its own.
        assert_eq!(
            read_node(LE_ROOT, raw),
            Some(super::BtFound {
                name: "Ajazz 820 MAZ".into(),
                mac: "AABBCCDDEEFF".into(),
                connected: true,
                container_id: None,
                root: true,
            })
        );
        let raw = RawProps { name: Some(wstr("Soundcore")), container: Some(guid()), ..none() };
        assert_eq!(
            read_node(CLASSIC_ROOT, raw).map(|d| (d.mac, d.container_id, d.root)),
            Some(("F44EFD00C255".into(), Some(CID), true))
        );
        // Zero or fragmentary interface properties fall back to the root's own address.
        for addr in [u64_addr(0), (DEVPROP_TYPE_UINT64, vec![1, 2, 3, 4])] {
            let raw = RawProps { addr: Some(addr), name: Some(wstr("Mouse")), connected: Some(boolean(false)), ..none() };
            assert_eq!(read_node(LE_ROOT, raw).map(|d| (d.mac, d.connected)), Some(("AABBCCDDEEFF".into(), false)));
        }
    }

    #[test]
    fn pnp_children_need_property_address_and_container_not_instance_suffix() {
        let raw = RawProps { name: Some(wstr("Ajazz HID")), container: Some(guid()), ..none() };
        assert_eq!(read_node(AUDIO_CHILD, raw.clone()), None, "child without BT_ADDR is not a device");
        assert_eq!(read_node(r"BTHLE\Dev_aabbccddeeff\7&151f8c91&0&aabbccddeeff\HID", raw), None);
        let raw = RawProps { addr: Some(u64_addr(0x1122_3344_5566)), name: Some(wstr("Ajazz HID")), container: Some(guid()), ..none() };
        let child = read_node(AUDIO_CHILD, raw.clone()).expect("child with address and container");
        assert_eq!((child.mac.as_str(), child.container_id, child.root), ("112233445566", Some(CID), false));
        let deep = r"BTHLE\Dev_aabbccddeeff\7&151f8c91&0&aabbccddeeff\HID";
        assert_eq!(read_node(deep, raw).map(|d| (d.mac, d.root)), Some(("112233445566".into(), false)));
        // A zero address or missing/wrong-typed connection flag never invents a connection.
        let raw = RawProps { addr: Some(u64_addr(0)), name: Some(wstr("Ajazz HID")), container: Some(guid()), connected: Some((DEVPROP_TYPE_STRING, vec![])) };
        assert_eq!(read_node(AUDIO_CHILD, raw), None);
    }

    #[test]
    fn pnp_malformed_and_non_remote_ids_are_rejected() {
        for id in [
            r"BTHLE\Dev_000000000000\7&1&000000000000",
            r"BTHLE\Dev_ZZZZZZZZZZZZ\7&1&aabbccddeeff",
            r"BTHLE\Dev_12345\7&1&aabbccddeeff",
            r"BTHENUM\DEV_AABBCCDDEEFF\7&1\HID",
            r"USB\VID_0BDA&PID_8771\7&1",
            "BTHLEENUM",
        ] {
            assert_eq!(root_mac(id), None, "{id}");
            let raw = RawProps { name: Some(wstr("Name")), container: Some(guid()), ..none() };
            assert_eq!(read_node(id, raw), None, "{id}");
        }
        let raw = RawProps { name: Some(wstr("  ")), container: Some(guid()), ..none() };
        assert_eq!(read_node(LE_ROOT, raw), None, "blank name is not a device");
    }

    /// Deterministic end-to-end regression on real instance IDs with no interface property or container on the LE root.
    #[test]
    fn paired_le_root_survives_next_to_classic_headphones_and_child_services() {
        let classic = vec![super::BtFound {
            name: "Soundcore Space One".into(),
            mac: "00112233AABB".into(),
            connected: true,
            container_id: None,
            root: true,
        }];
        let pnp = vec![
            read_node(
                AUDIO_CHILD,
                RawProps { addr: Some(u64_addr(0x0011_2233_AABB)), name: Some(wstr("Hands-Free AG")), container: Some(guid()), ..none() },
            )
            .unwrap(),
            read_node(
                LE_ROOT,
                RawProps { name: Some(wstr("Ajazz 820 MAZ")), connected: Some(boolean(true)), ..none() },
            )
            .unwrap(),
        ];
        let devs = super::bt_dev_list(classic, pnp, &[]);
        assert_eq!(
            devs.iter().map(|d| (d.name.as_str(), d.mac.as_str(), d.connected, d.audio)).collect::<Vec<_>>(),
            vec![
                ("Ajazz 820 MAZ", "AABBCCDDEEFF", true, false),
                ("Soundcore Space One", "00112233AABB", true, true),
            ]
        );
    }
}
