//! Per-adapter IPv4 configuration backup and uninstall restore (HKLM\Software\WinRust\Ipv4Backup).

use crate::{launch, reg};
use std::{
    net::Ipv4Addr,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};

const BACKUP_KEY: &str = r"HKLM\Software\WinRust\Ipv4Backup";
const NET_CLASS_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Network\{4D36E972-E325-11CE-BFC1-08002BE10318}";
const TCPIP_IFACES_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedIpv4Mode {
    Dhcp,
    Static { addr: Ipv4Addr, prefix: u8, gateway: Option<Ipv4Addr> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedIpv4 {
    pub if_index: u32,
    pub mode: SavedIpv4Mode,
}

/// Converts a host subnet prefix length (`1..=30`) to a dotted-quad IPv4 netmask.
pub fn prefix_to_mask(prefix: u8) -> Option<Ipv4Addr> {
    (1..=30).contains(&prefix).then(|| Ipv4Addr::from(!0u32 << (32 - prefix)))
}

/// Validates a registry adapter GUID string like `{12345678-9ABC-DEF0-1234-56789ABCDEF0}`.
pub fn is_valid_guid(guid: &str) -> bool {
    let b = guid.as_bytes();
    if b.len() != 38 || b[0] != b'{' || b[37] != b'}' {
        return false;
    }
    b[1..37].iter().enumerate().all(|(i, &c)| match i {
        8 | 13 | 18 | 23 => c == b'-',
        _ => c.is_ascii_hexdigit(),
    })
}

/// Builds `netsh interface ipv4 set address ...` arguments for `target` (interface index or name).
pub fn netsh_set_address_args(target: &str, mode: SavedIpv4Mode) -> Option<Vec<String>> {
    if target.is_empty() || target.chars().any(|c| c.is_control() || matches!(c, '"' | '=')) {
        return None;
    }
    let name = format!("name={target}");
    match mode {
        SavedIpv4Mode::Dhcp => Some(vec![
            "interface".into(), "ipv4".into(), "set".into(), "address".into(), name, "source=dhcp".into(),
        ]),
        SavedIpv4Mode::Static { addr, prefix, gateway } => {
            let mask = prefix_to_mask(prefix)?;
            let gw = gateway.map_or_else(|| "gateway=none".into(), |g| format!("gateway={g}"));
            Some(vec![
                "interface".into(), "ipv4".into(), "set".into(), "address".into(), name,
                "source=static".into(), format!("address={addr}"), format!("mask={mask}"), gw,
            ])
        }
    }
}

pub fn encode(saved: SavedIpv4) -> Option<String> {
    if saved.if_index == 0 {
        return None;
    }
    match saved.mode {
        SavedIpv4Mode::Dhcp => Some(format!("{}|dhcp", saved.if_index)),
        SavedIpv4Mode::Static { addr, prefix, gateway } => {
            prefix_to_mask(prefix)?;
            match gateway {
                Some(gw) => Some(format!("{}|static|{addr}/{prefix}|{gw}", saved.if_index)),
                None => Some(format!("{}|static|{addr}/{prefix}", saved.if_index)),
            }
        }
    }
}

pub fn decode(raw: &str) -> Option<SavedIpv4> {
    let mut parts = raw.trim().split('|');
    let if_index: u32 = parts.next()?.parse().ok().filter(|&n| n > 0)?;
    match parts.next()? {
        "dhcp" if parts.next().is_none() => Some(SavedIpv4 { if_index, mode: SavedIpv4Mode::Dhcp }),
        "static" => {
            let (ip_s, pfx_s) = parts.next()?.split_once('/')?;
            let addr: Ipv4Addr = ip_s.parse().ok()?;
            let prefix: u8 = pfx_s.parse().ok()?;
            prefix_to_mask(prefix)?;
            let gateway = match parts.next() {
                None => None,
                Some(gw_s) if parts.next().is_none() => Some(gw_s.parse().ok()?),
                Some(_) => return None,
            };
            Some(SavedIpv4 { if_index, mode: SavedIpv4Mode::Static { addr, prefix, gateway } })
        }
        _ => None,
    }
}

/// Saves the original IPv4 mode of `guid` once (never overwriting an existing backup).
pub fn ensure_backup(guid: &str, saved: SavedIpv4) -> bool {
    if !is_valid_guid(guid) {
        return false;
    }
    if reg::exists(BACKUP_KEY, Some(guid)) {
        return true;
    }
    let Some(encoded) = encode(saved) else { return false };
    reg::set_text(BACKUP_KEY, guid, &encoded)
}

fn run_netsh(args: &[String]) -> bool {
    Command::new(launch::system_program("netsh.exe"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

fn restore_adapter(guid: &str, saved: SavedIpv4) -> bool {
    // Prefer the GUID-bound Connection\Name so Windows if_index reassignment cannot hit a different adapter.
    let conn_key = format!(r"{NET_CLASS_KEY}\{guid}\Connection");
    if reg::get_text(&conn_key, "Name")
        .and_then(|name| netsh_set_address_args(&name, saved.mode))
        .is_some_and(|args| run_netsh(&args))
    {
        return true;
    }
    let idx = saved.if_index.to_string();
    netsh_set_address_args(&idx, saved.mode).is_some_and(|args| run_netsh(&args))
}

/// Restores every backed-up adapter's pre-WinRust IPv4 configuration on uninstall and removes restored entries.
pub fn restore() {
    let entries = reg::values(BACKUP_KEY);
    if entries.is_empty() {
        return;
    }
    for (guid, ty, data) in entries {
        if !is_valid_guid(&guid) {
            let _ = reg::delete_value(BACKUP_KEY, &guid);
            continue;
        }
        let Some(saved) = reg::text(ty, &data).and_then(|s| decode(&s)) else {
            let _ = reg::delete_value(BACKUP_KEY, &guid);
            continue;
        };
        if !reg::exists(&format!(r"{TCPIP_IFACES_KEY}\{guid}"), None) || restore_adapter(&guid, saved) {
            let _ = reg::delete_value(BACKUP_KEY, &guid);
        }
    }
    if reg::values(BACKUP_KEY).is_empty() {
        let _ = reg::delete_tree(BACKUP_KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_to_mask_converts_valid_host_prefixes() {
        assert_eq!(prefix_to_mask(0), None);
        assert_eq!(prefix_to_mask(1), Some(Ipv4Addr::new(128, 0, 0, 0)));
        assert_eq!(prefix_to_mask(8), Some(Ipv4Addr::new(255, 0, 0, 0)));
        assert_eq!(prefix_to_mask(16), Some(Ipv4Addr::new(255, 255, 0, 0)));
        assert_eq!(prefix_to_mask(24), Some(Ipv4Addr::new(255, 255, 255, 0)));
        assert_eq!(prefix_to_mask(30), Some(Ipv4Addr::new(255, 255, 255, 252)));
        assert_eq!(prefix_to_mask(31), None);
        assert_eq!(prefix_to_mask(32), None);
    }

    #[test]
    fn encode_decode_roundtrip_and_rejects_malformed() {
        let dhcp = SavedIpv4 { if_index: 7, mode: SavedIpv4Mode::Dhcp };
        assert_eq!(decode(&encode(dhcp).unwrap()), Some(dhcp));

        let stat_gw = SavedIpv4 {
            if_index: 12,
            mode: SavedIpv4Mode::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: Some(Ipv4Addr::new(192, 168, 1, 1)) },
        };
        assert_eq!(decode(&encode(stat_gw).unwrap()), Some(stat_gw));

        let stat_no_gw = SavedIpv4 {
            if_index: 3,
            mode: SavedIpv4Mode::Static { addr: Ipv4Addr::new(10, 0, 0, 5), prefix: 16, gateway: None },
        };
        assert_eq!(decode(&encode(stat_no_gw).unwrap()), Some(stat_no_gw));

        assert_eq!(decode("0|dhcp"), None);
        assert_eq!(decode("7|dhcp|extra"), None);
        assert_eq!(decode("7|static|192.168.1.50/32"), None);
        assert_eq!(decode("7|static|192.168.1.50/24|bad|extra"), None);
    }

    #[test]
    fn guid_and_netsh_args_validate_inputs() {
        assert!(is_valid_guid("{12345678-9ABC-DEF0-1234-56789ABCDEF0}"));
        assert!(!is_valid_guid("12345678-9ABC-DEF0-1234-56789ABCDEF0"));
        assert!(!is_valid_guid("{bad}"));

        assert_eq!(
            netsh_set_address_args("7", SavedIpv4Mode::Dhcp),
            Some(vec!["interface".into(), "ipv4".into(), "set".into(), "address".into(), "name=7".into(), "source=dhcp".into()])
        );
        assert_eq!(
            netsh_set_address_args("7", SavedIpv4Mode::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: Some(Ipv4Addr::new(192, 168, 1, 1)) }),
            Some(vec![
                "interface".into(), "ipv4".into(), "set".into(), "address".into(), "name=7".into(),
                "source=static".into(), "address=192.168.1.50".into(), "mask=255.255.255.0".into(), "gateway=192.168.1.1".into()
            ])
        );
        assert_eq!(
            netsh_set_address_args("7", SavedIpv4Mode::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: None }),
            Some(vec![
                "interface".into(), "ipv4".into(), "set".into(), "address".into(), "name=7".into(),
                "source=static".into(), "address=192.168.1.50".into(), "mask=255.255.255.0".into(), "gateway=none".into()
            ])
        );
        assert_eq!(netsh_set_address_args("bad=name", SavedIpv4Mode::Dhcp), None);
    }
}
