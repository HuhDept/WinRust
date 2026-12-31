//! IPv4 assignment execution, UAC elevation (`--set-ip`), uninstall backup, and UI state glue.

use super::Adapter;
use super::dns_apply::{current_adapter, is_admin, run_elevated_args, run_netsh};
use super::ip::{
    IpMode, Ipv4Config, current_ipv4_tuple, detect_mode, encode_cli, format_ip_input,
    mode_choice_labels, mode_label, parse_cli, parse_ip_input, plan_netsh_args,
};
use crate::{APP, Prompt, netdata, note, open_prompt};
use std::{
    net::Ipv4Addr,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows_sys::Win32::Foundation::HWND;
use winrust_common::ipv4_backup::{BackupState, SavedIpv4, SavedIpv4Mode, ensure_backup, has_valid_backup, remove_backup};

static APPLYING: AtomicBool = AtomicBool::new(false);

struct ApplyGuard;
impl Drop for ApplyGuard {
    fn drop(&mut self) {
        APPLYING.store(false, Ordering::Release);
    }
}

pub(crate) fn mode_text() -> String {
    current_adapter().map_or_else(|| "—".into(), |a| mode_label(detect_mode(&a)).into())
}

pub(crate) fn mode_choices() -> Option<(Vec<String>, Option<usize>)> {
    let ad = current_adapter()?;
    let cur = IpMode::ALL.iter().position(|&m| m == detect_mode(&ad));
    Some((mode_choice_labels(), cur))
}

pub(crate) fn address_text() -> String {
    let Some(ad) = current_adapter() else { return "—".into() };
    let text = format_ip_input(&ad);
    if text.is_empty() { "—".into() } else { text }
}

pub(crate) fn manual_prefill() -> String {
    current_adapter().map_or_else(String::new, |a| format_ip_input(&a))
}

fn target_if_index(ad: &Adapter) -> Result<u32, &'static str> {
    (ad.if_index > 0).then_some(ad.if_index).ok_or_else(|| {
        tr!("rust_settings.ipv4_is_disabled_on_this_adapter")
    })
}

fn already_matches(ad: &Adapter, config: &Ipv4Config) -> bool {
    match *config {
        Ipv4Config::Dhcp => ad.dhcp,
        Ipv4Config::Static { addr, prefix, gateway } => {
            let v4_gws = ad.gateway.iter().filter(|g| g.parse::<Ipv4Addr>().is_ok()).count();
            !ad.dhcp
                && ad.ipv4.len() == 1
                && v4_gws == usize::from(gateway.is_some())
                && current_ipv4_tuple(ad) == Some((addr, prefix, gateway))
        }
    }
}

/// Applies the IP assignment mode at `i` in `IpMode::ALL` (opens Manual prompt or switches to DHCP).
pub(crate) unsafe fn choose_mode(hwnd: HWND, i: usize) {
    let Some(&mode) = IpMode::ALL.get(i) else { return };
    if mode == IpMode::Manual {
        unsafe { open_prompt(hwnd, Prompt::Ipv4(manual_prefill())) };
        return;
    }
    let Some(ad) = current_adapter() else { return };
    if already_matches(&ad, &Ipv4Config::Dhcp) {
        return;
    }
    match target_if_index(&ad) {
        Ok(idx) => {
            if dispatch_apply(idx, ad.name, Ipv4Config::Dhcp) {
                APP.with_borrow_mut(|a| a.msg = Some(applying_msg().into()));
            }
        }
        Err(e) => note(e.into()),
    }
}

/// Validates and applies the manual IPv4 prompt text.
pub(crate) fn submit_manual(input: &str) -> Result<Option<String>, String> {
    let config = parse_ip_input(input).map_err(|e| e.message().to_string())?;
    let ad = current_adapter().ok_or_else(|| {
        tr!("rust_settings.no_network_adapter_available").to_string()
    })?;
    if already_matches(&ad, &config) {
        return Ok(None);
    }
    let idx = target_if_index(&ad).map_err(str::to_string)?;
    Ok(dispatch_apply(idx, ad.name, config).then(|| applying_msg().into()))
}

fn applying_msg() -> &'static str {
    tr!("rust_settings.applying_ipv4")
}

fn dispatch_apply(if_index: u32, adapter_name: String, config: Ipv4Config) -> bool {
    if APPLYING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return false;
    }
    std::thread::spawn(move || {
        let _guard = ApplyGuard;
        let ok = if is_admin() {
            Some(apply_ip(if_index, &config))
        } else {
            run_elevated_args(&encode_cli(if_index, &config))
        };
        match ok {
            Some(true) => {
                note(trf!("rust_settings.ipv4_updated", adapter_name));
                netdata::read();
                std::thread::sleep(Duration::from_millis(1500));
                netdata::read(); // DHCP lease or new static IP settles shortly after netsh returns
            }
            Some(false) => note(tr!("rust_settings.could_not_change_ipv4").into()),
            None => note(tr!("rust_settings.cancelled").into()),
        }
    });
    true
}

/// Entry point for elevated helper calls: `rust-settings.exe --set-ip <if_index> dhcp|<ip>/<prefix> [gateway]`.
/// Returns exit code: 0 ok, 1 apply failed, 2 invalid arguments.
pub(crate) fn run_cli(args: &[String]) -> i32 {
    let Some((if_index, config)) = parse_cli(args) else { return 2 };
    if apply_ip(if_index, &config) { 0 } else { 1 }
}

fn lookup_adapter(if_index: u32) -> Option<(String, Option<SavedIpv4>)> {
    let ad = super::adapters_without_internet().into_iter().find(|a| a.if_index == if_index)?;
    let mode = if ad.dhcp {
        Some(SavedIpv4Mode::Dhcp)
    } else {
        current_ipv4_tuple(&ad).map(|(addr, prefix, gateway)| SavedIpv4Mode::Static { addr, prefix, gateway })
    };
    Some((ad.guid, mode.map(|mode| SavedIpv4 { if_index, mode })))
}

fn apply_ip_with(
    if_index: u32,
    config: &Ipv4Config,
    lookup: impl Fn(u32) -> Option<(String, Option<SavedIpv4>)>,
    has_backup: impl Fn(&str) -> bool,
    mut persist_backup: impl FnMut(&str, SavedIpv4) -> BackupState,
    mut delete_backup: impl FnMut(&str),
    mut exec_netsh: impl FnMut(&[String]) -> bool,
) -> bool {
    let Some(args) = plan_netsh_args(if_index, config) else { return false };
    let Some((guid, snapshot)) = lookup(if_index) else { return false };

    let backup_state = if has_backup(&guid) {
        BackupState::Existing
    } else {
        let Some(saved) = snapshot else { return false };
        match persist_backup(&guid, saved) {
            BackupState::Failed => return false,
            state => state,
        }
    };

    if !exec_netsh(&args) {
        if backup_state == BackupState::Created {
            delete_backup(&guid);
        }
        return false;
    }
    true
}

fn apply_ip(if_index: u32, config: &Ipv4Config) -> bool {
    apply_ip_with(if_index, config, lookup_adapter, has_valid_backup, ensure_backup, remove_backup, run_netsh)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "{11111111-2222-3333-4444-555555555555}";

    fn sample_static() -> Ipv4Config {
        Ipv4Config::Static { addr: Ipv4Addr::new(192, 168, 1, 50), prefix: 24, gateway: Some(Ipv4Addr::new(192, 168, 1, 1)) }
    }

    #[test]
    fn apply_aborts_without_netsh_when_snapshot_missing_and_no_prior_backup() {
        let mut netsh_calls = 0usize;
        let ok_missing_adapter = apply_ip_with(
            4,
            &sample_static(),
            |_| None,
            |_| false,
            |_, _| BackupState::Created,
            |_| {},
            |_| { netsh_calls += 1; true },
        );
        assert!(!ok_missing_adapter);
        assert_eq!(netsh_calls, 0);

        let ok_unusable_snapshot = apply_ip_with(
            4,
            &sample_static(),
            |_| Some((GUID.into(), None)),
            |_| false,
            |_, _| BackupState::Created,
            |_| {},
            |_| { netsh_calls += 1; true },
        );
        assert!(!ok_unusable_snapshot);
        assert_eq!(netsh_calls, 0);
    }

    #[test]
    fn apply_aborts_without_netsh_when_backup_persist_fails() {
        let mut netsh_calls = 0usize;
        let saved = SavedIpv4 { if_index: 5, mode: SavedIpv4Mode::Dhcp };
        let ok = apply_ip_with(
            5,
            &sample_static(),
            |_| Some((GUID.into(), Some(saved))),
            |_| false,
            |_, _| BackupState::Failed,
            |_| {},
            |_| { netsh_calls += 1; true },
        );
        assert!(!ok);
        assert_eq!(netsh_calls, 0);
    }

    #[test]
    fn apply_rolls_back_newly_created_backup_when_netsh_fails() {
        let saved = SavedIpv4 { if_index: 5, mode: SavedIpv4Mode::Dhcp };
        let mut removed = Vec::<String>::new();
        let mut netsh_calls = 0usize;
        let ok = apply_ip_with(
            5,
            &sample_static(),
            |_| Some((GUID.into(), Some(saved))),
            |_| false,
            |_, _| BackupState::Created,
            |g| removed.push(g.to_string()),
            |_| { netsh_calls += 1; false },
        );
        assert!(!ok);
        assert_eq!(netsh_calls, 1);
        assert_eq!(removed, vec![GUID.to_string()]);
    }

    #[test]
    fn apply_proceeds_with_prior_valid_backup_and_preserves_it_on_netsh_failure() {
        let mut persist_calls = 0usize;
        let mut netsh_calls = 0usize;
        let ok = apply_ip_with(
            5,
            &sample_static(),
            |_| Some((GUID.into(), None)),
            |g| g == GUID,
            |_, _| { persist_calls += 1; BackupState::Created },
            |_| panic!("must not remove existing backup"),
            |_| { netsh_calls += 1; true },
        );
        assert!(ok);
        assert_eq!(persist_calls, 0);
        assert_eq!(netsh_calls, 1);

        let mut removed = Vec::<String>::new();
        let ok_fail = apply_ip_with(
            5,
            &sample_static(),
            |_| Some((GUID.into(), None)),
            |g| g == GUID,
            |_, _| { persist_calls += 1; BackupState::Created },
            |g| removed.push(g.to_string()),
            |_| false,
        );
        assert!(!ok_fail);
        assert_eq!(persist_calls, 0);
        assert!(removed.is_empty());
    }
}
