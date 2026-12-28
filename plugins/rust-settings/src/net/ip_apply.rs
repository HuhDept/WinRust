//! IPv4 assignment execution, UAC elevation (`--set-ip`), and uninstall backup.

use super::dns_apply::run_netsh;
use super::ip::{Ipv4Config, current_ipv4_tuple, parse_cli, plan_netsh_args};
use winrust_common::ipv4_backup::{SavedIpv4, SavedIpv4Mode, ensure_backup};

/// Entry point for elevated helper calls: `rust-settings.exe --set-ip <if_index> dhcp|<ip>/<prefix> [gateway]`.
/// Returns exit code: 0 ok, 1 apply failed, 2 invalid arguments.
pub(crate) fn run_cli(args: &[String]) -> i32 {
    let Some((if_index, config)) = parse_cli(args) else { return 2 };
    if apply_ip(if_index, &config) { 0 } else { 1 }
}

fn backup_before_apply(if_index: u32) {
    let Some(ad) = super::adapters().into_iter().find(|a| a.if_index == if_index) else { return };
    let mode = if ad.dhcp {
        SavedIpv4Mode::Dhcp
    } else {
        let Some((addr, prefix, gateway)) = current_ipv4_tuple(&ad) else { return };
        SavedIpv4Mode::Static { addr, prefix, gateway }
    };
    let _ = ensure_backup(&ad.guid, SavedIpv4 { if_index, mode });
}

pub(super) fn apply_ip(if_index: u32, config: &Ipv4Config) -> bool {
    let Some(args) = plan_netsh_args(if_index, config) else { return false };
    backup_before_apply(if_index);
    run_netsh(&args)
}
