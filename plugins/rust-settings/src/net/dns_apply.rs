//! DNS execution, UAC elevation (`--set-dns`), registry static DNS reading, and UI state glue.

use super::Adapter;
use super::dns::{
    DnsConfig, DnsPreset, active_adapter, detect_preset, dns_pair, encode_cli, format_dns_input,
    is_placeholder_dns, netsh_program, parse_cli, parse_dns_input, parse_registry_nameservers,
    plan_netsh_commands, preset_choice_labels, preset_config, preset_label,
};
use crate::{APP, Prompt, netdata, note, open_prompt, sys, wide};
use std::{
    ffi::c_void,
    net::IpAddr,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    str::FromStr,
    sync::Mutex,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE, HWND},
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{
        Registry::HKEY_LOCAL_MACHINE,
        Threading::{GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject},
    },
    UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
};

const TCPIP_IFACES: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
const TCPIP6_IFACES: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static SELECTED_GUID: Mutex<Option<String>> = Mutex::new(None);

/// Reads static IPv4 and IPv6 DNS servers from HKLM `Tcpip(6)\Parameters\Interfaces\{GUID}\NameServer`.
pub(super) fn read_static_dns(guid: &str) -> Vec<IpAddr> {
    if !guid.starts_with('{') || !guid.ends_with('}') {
        return Vec::new();
    }
    let mut out = Vec::new();
    for base in [TCPIP_IFACES, TCPIP6_IFACES] {
        let key = format!(r"{base}\{guid}");
        if let Some(raw) = sys::string(HKEY_LOCAL_MACHINE, &key, "NameServer") {
            for ip in parse_registry_nameservers(&raw) {
                if !out.contains(&ip) {
                    out.push(ip);
                }
            }
        }
    }
    out
}

pub(crate) fn selected_adapter_from(adapters: &[Adapter]) -> Option<&Adapter> {
    let sel = SELECTED_GUID.lock().ok().and_then(|g| g.clone());
    active_adapter(adapters, sel.as_deref())
}

pub(super) fn current_adapter() -> Option<Adapter> {
    let data = netdata::get()?;
    selected_adapter_from(&data.adapters).cloned()
}

pub(crate) fn adapter_text() -> String {
    current_adapter().map_or_else(|| "—".into(), |a| a.name)
}

pub(crate) fn adapter_choices() -> Option<(Vec<String>, Option<usize>)> {
    let data = netdata::get()?;
    if data.adapters.len() < 2 {
        return None;
    }
    let cur_guid = selected_adapter_from(&data.adapters).map(|a| a.guid.clone());
    let cur = cur_guid.as_deref().and_then(|g| data.adapters.iter().position(|a| a.guid == g));
    let items = data.adapters.iter().map(|a| format!("{} · {}", a.name, a.status())).collect();
    Some((items, cur))
}

pub(crate) fn select_adapter(i: usize) {
    if let Some(ad) = netdata::get().and_then(|d| d.adapters.into_iter().nth(i)) {
        if let Ok(mut g) = SELECTED_GUID.lock() {
            *g = Some(ad.guid);
        }
    }
}

pub(crate) fn preset_text() -> String {
    current_adapter().map_or_else(|| "—".into(), |a| preset_label(detect_preset(&a.static_dns)).into())
}

pub(crate) fn preset_choices() -> Option<(Vec<String>, Option<usize>)> {
    let ad = current_adapter()?;
    let cur = DnsPreset::ALL.iter().position(|&p| p == detect_preset(&ad.static_dns));
    Some((preset_choice_labels(), cur))
}

pub(crate) fn addresses_text() -> String {
    let Some(ad) = current_adapter() else { return "—".into() };
    if !ad.static_dns.is_empty() {
        return ad.static_dns.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
    }
    if ad.up {
        let shown: Vec<&str> = ad.dns.iter().map(String::as_str).filter(|s| IpAddr::from_str(s).is_ok_and(|ip| !is_placeholder_dns(ip))).collect();
        if !shown.is_empty() {
            return shown.join(", ");
        }
    }
    "—".into()
}

pub(crate) fn custom_prefill() -> String {
    current_adapter().map_or_else(String::new, |a| format_dns_input(&a))
}

fn target_if_index(ad: &Adapter, config: &DnsConfig) -> Result<u32, &'static str> {
    match config {
        DnsConfig::StaticV4 { .. } => (ad.if_index > 0).then_some(ad.if_index).ok_or_else(|| tr!("rust_settings.ipv4_is_disabled_on_this_adapter")),
        DnsConfig::StaticV6 { .. } => (ad.ipv6_if_index > 0).then_some(ad.ipv6_if_index).ok_or_else(|| tr!("rust_settings.ipv6_is_disabled_on_this_adapter")),
        DnsConfig::Dhcp => {
            let idx = if ad.if_index > 0 { ad.if_index } else { ad.ipv6_if_index };
            (idx > 0).then_some(idx).ok_or_else(|| tr!("rust_settings.no_network_adapter_available"))
        }
    }
}

fn already_matches(servers: &[IpAddr], config: &DnsConfig) -> bool {
    match config {
        DnsConfig::Dhcp => servers.is_empty(),
        DnsConfig::StaticV4 { primary, secondary } => {
            let want: Vec<IpAddr> = std::iter::once(IpAddr::V4(*primary)).chain(secondary.map(IpAddr::V4)).collect();
            servers == want
        }
        DnsConfig::StaticV6 { primary, secondary } => {
            let want: Vec<IpAddr> = std::iter::once(IpAddr::V6(*primary)).chain(secondary.map(IpAddr::V6)).collect();
            servers == want
        }
    }
}

/// Applies the preset at `i` in `DnsPreset::ALL` (or opens the Custom DNS prompt).
pub(crate) unsafe fn choose_preset(hwnd: HWND, i: usize) {
    let Some(&preset) = DnsPreset::ALL.get(i) else { return };
    let Some(config) = preset_config(preset) else {
        unsafe { open_prompt(hwnd, Prompt::Dns(custom_prefill())) };
        return;
    };
    let Some(ad) = current_adapter() else { return };
    if already_matches(&ad.static_dns, &config) {
        return;
    }
    match target_if_index(&ad, &config) {
        Ok(idx) => {
            APP.with_borrow_mut(|a| a.msg = Some(applying_msg().into()));
            dispatch_apply(idx, ad.name, config);
        }
        Err(e) => note(e.into()),
    }
}

/// Validates and applies the custom DNS prompt text. Returns an optional immediate status message or a validation error.
pub(crate) fn submit_custom(input: &str) -> Result<Option<String>, String> {
    let config = parse_dns_input(input).map_err(|e| e.message().to_string())?;
    let ad = current_adapter().ok_or_else(|| tr!("rust_settings.no_network_adapter_available").to_string())?;
    // Compare just the displayed pair so Enter preserves any additional static servers.
    if already_matches(&dns_pair(ad.static_dns.iter().copied()), &config) {
        return Ok(None);
    }
    let idx = target_if_index(&ad, &config).map_err(str::to_string)?;
    dispatch_apply(idx, ad.name, config);
    Ok(Some(applying_msg().into()))
}

fn applying_msg() -> &'static str {
    tr!("rust_settings.applying_dns")
}

fn dispatch_apply(if_index: u32, adapter_name: String, config: DnsConfig) {
    let is_dhcp = config == DnsConfig::Dhcp;
    std::thread::spawn(move || {
        let ok = if is_admin() { Some(apply_dns(if_index, &config)) } else { run_elevated(if_index, &config) };
        match ok {
            Some(true) => {
                note(trf!("rust_settings.dns_updated", adapter_name));
                if is_dhcp {
                    std::thread::sleep(Duration::from_millis(900));
                    netdata::read(); // DHCP re-populates the resolved DNS list slightly after netsh returns
                }
            }
            Some(false) => note(tr!("rust_settings.could_not_change_dns").into()),
            None => note(tr!("rust_settings.cancelled").into()),
        }
    });
}

/// Entry point for elevated helper calls: `rust-settings.exe --set-dns <if_index> dhcp|<ip1> [ip2]`.
/// Returns exit code: 0 ok, 1 apply failed, 2 invalid arguments.
pub(crate) fn run_cli(args: &[String]) -> i32 {
    let Some((if_index, config)) = parse_cli(args) else { return 2 };
    if apply_dns(if_index, &config) { 0 } else { 1 }
}

pub(super) fn run_netsh(args: &[String]) -> bool {
    Command::new(netsh_program())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

fn apply_dns(if_index: u32, config: &DnsConfig) -> bool {
    let steps = plan_netsh_commands(if_index, config);
    if matches!(config, DnsConfig::Dhcp) {
        let mut any_ok = false;
        for step in &steps {
            any_ok |= run_netsh(&step.args);
        }
        return any_ok;
    }
    for step in &steps {
        if !run_netsh(&step.args) && !step.optional {
            return false;
        }
    }
    true
}

pub(super) fn is_admin() -> bool {
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return false;
        }
        let (mut elev, mut len) = (TOKEN_ELEVATION { TokenIsElevated: 0 }, 0u32);
        let ok = GetTokenInformation(tok, TokenElevation, &mut elev as *mut _ as *mut c_void, size_of::<TOKEN_ELEVATION>() as u32, &mut len) != 0;
        CloseHandle(tok);
        ok && elev.TokenIsElevated != 0
    }
}

/// Launches `rust-settings.exe --set-dns ...` elevated via UAC. Returns None if cancelled by user.
fn run_elevated(if_index: u32, config: &DnsConfig) -> Option<bool> {
    run_elevated_args(&encode_cli(if_index, config))
}

/// Launches `rust-settings.exe <args>` elevated via UAC. Returns None if cancelled by user.
/// Callers must pass only validated ASCII tokens without spaces or quotes.
pub(super) fn run_elevated_args(cli_args: &[String]) -> Option<bool> {
    let me = std::env::current_exe().ok()?;
    let args = cli_args.join(" ");
    let (verb, exe, params) = (wide("runas"), wide(&me.to_string_lossy()), wide(&args));
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    (info.lpVerb, info.lpFile, info.lpParameters) = (verb.as_ptr(), exe.as_ptr(), params.as_ptr());
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return (GetLastError() != ERROR_CANCELLED).then_some(false);
        }
        if info.hProcess.is_null() {
            return Some(false);
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Some(code == 0)
    }
}

#[test]
fn unchanged_custom_pair_preserves_hidden_servers() {
    let servers = ["127.0.0.1", "::1", "127.0.0.2", "127.0.0.3"].map(|ip| ip.parse().unwrap());
    let pair = dns_pair(servers.into_iter());
    assert!(already_matches(&pair, &parse_dns_input("127.0.0.1;127.0.0.2").unwrap()));
    assert!(!already_matches(&pair, &parse_dns_input("127.0.0.1").unwrap()));
}
