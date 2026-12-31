//! Defender state/threat polling, toggle actions, exclusions, and restore commands.

use super::ops::{
    dispatch_op, hvci_needs_restart, is_defender_uri, is_hvci_running_services, quote_win_arg,
    valid_exclusion,
};
use super::status::{
    cfa_on, edge_pua_on, edge_smartscreen_on, fw_domain, fw_private, fw_public, hvci_on,
    hvci_running, pua_on, smartscreen_on,
};
use super::wmi::{wmi_bool, wmi_connect_ns, wmi_first, wmi_i32_list, wmi_str, wmi_str_list, wmi_u8};
use super::*;
use std::sync::atomic::Ordering::SeqCst;

pub(super) fn read_defender() {
    if DEF_READING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut st = DefState::default();
        if let Some(svc) = wmi_connect_ns(DEFENDER_NS) {
            if let Some(cs) = wmi_first(&svc, "SELECT IsTamperProtected, RealTimeProtectionEnabled, BehaviorMonitorEnabled, IoavProtectionEnabled, AntivirusSignatureVersion FROM MSFT_MpComputerStatus") {
                st.available = true;
                st.tamper = wmi_bool(&cs, "IsTamperProtected").unwrap_or(false);
                st.realtime = wmi_bool(&cs, "RealTimeProtectionEnabled");
                st.behavior = wmi_bool(&cs, "BehaviorMonitorEnabled");
                st.ioav = wmi_bool(&cs, "IoavProtectionEnabled");
                st.version = wmi_str(&cs, "AntivirusSignatureVersion");
            }
            if let Some(pr) = wmi_first(&svc, "SELECT DisableRealtimeMonitoring, DisableBehaviorMonitoring, DisableIOAVProtection, DisableScriptScanning, MAPSReporting, SubmitSamplesConsent, PUAProtection, EnableControlledFolderAccess, ExclusionPath FROM MSFT_MpPreference") {
                st.available = true;
                if st.realtime.is_none() { st.realtime = wmi_bool(&pr, "DisableRealtimeMonitoring").map(|off| !off); }
                if st.behavior.is_none() { st.behavior = wmi_bool(&pr, "DisableBehaviorMonitoring").map(|off| !off); }
                if st.ioav.is_none() { st.ioav = wmi_bool(&pr, "DisableIOAVProtection").map(|off| !off); }
                st.script = wmi_bool(&pr, "DisableScriptScanning").map(|off| !off);
                st.maps = wmi_u8(&pr, "MAPSReporting");
                st.samples = wmi_u8(&pr, "SubmitSamplesConsent");
                st.pua = wmi_u8(&pr, "PUAProtection");
                st.cfa = wmi_u8(&pr, "EnableControlledFolderAccess");
                st.exclusions = wmi_str_list(&pr, "ExclusionPath");
            }
        }
        // Read live running HVCI state once (does not change until reboot).
        let _ = HVCI_RUNNING.get_or_init(|| {
            let dg = wmi_connect_ns(DEVICE_GUARD_NS)?;
            let obj = wmi_first(&dg, "SELECT SecurityServicesRunning FROM Win32_DeviceGuard")?;
            wmi_i32_list(&obj, "SecurityServicesRunning").map(|list| is_hvci_running_services(&list))
        });
        *DEF.lock().unwrap() = Some(st);
        DEF_READING.store(false, SeqCst);
        ping();
    });
}

pub(super) fn def_snapshot() -> Option<DefState> {
    DEF.lock().unwrap().clone()
}

/// The newest detections out of `wevtutil ... /f:xml` (newest event first; one detection logs several events).
pub(super) fn parse(xml: &str) -> Vec<Threat> {
    let (mut seen, mut out) = (vec![], vec![]);
    for event in xml.split("<Event ").skip(1) {
        let data = |name: &str| {
            let start = format!("<Data Name='{name}'>");
            let v = event.split_once(&start).and_then(|x| x.1.split_once("</Data>")).map_or("", |x| x.0);
            v.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
        };
        let id = data("Detection ID");
        if id.is_empty() || seen.contains(&id) || out.len() == 8 {
            continue;
        }
        seen.push(id);
        let date: String = data("Detection Time").chars().take(10).collect();
        let path = data("Path");
        // one detection may list several things ("file:_a; process:_..."): the first is the file
        let first = path.split("; ").next().unwrap_or("");
        out.push(Threat { name: data("Threat Name"), date, action: data("Action Name"), quarantined: data("Action ID") == "2", path: first.split_once(":_").map_or(first, |x| x.1).to_string() });
    }
    out
}

pub(super) fn read_threats() {
    if READING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        use std::os::windows::process::CommandExt;
        let exe = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\wevtutil.exe");
        let args = ["qe", "Microsoft-Windows-Windows Defender/Operational", "/q:*[System[(EventID=1116 or EventID=1117)]]", "/c:100", "/rd:true", "/f:xml", "/uni:true"];
        let xml = std::process::Command::new(exe).args(args).creation_flags(NO_WINDOW).output().map_or_else(|_| vec![], |o| o.stdout);
        let wide: Vec<u16> = xml.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        *THREATS.lock().unwrap() = Some(parse(&String::from_utf16_lossy(&wide)));
        READING.store(false, SeqCst);
        ping();
    });
}


pub(crate) fn open_uri(hwnd: HWND, uri: &str) {
    if !is_defender_uri(uri) {
        return;
    }
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    unsafe { ShellExecuteW(hwnd, wide("open").as_ptr(), wide(uri).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

pub(super) fn blocked_text() -> String {
    tr!("rust_settings.blocked_by_policy_or_tamper_protection").into()
}

pub(crate) fn toggle(op: Op) {
    let applied = tr!("rust_settings.applied").to_string();
    match op {
        Op::FwDomain => if let Some(on) = fw_domain() { dispatch_op(SecOp::Firewall { profile: 1, on: !on }, applied, blocked_text()); },
        Op::FwPrivate => if let Some(on) = fw_private() { dispatch_op(SecOp::Firewall { profile: 2, on: !on }, applied, blocked_text()); },
        Op::FwPublic => if let Some(on) = fw_public() { dispatch_op(SecOp::Firewall { profile: 4, on: !on }, applied, blocked_text()); },
        Op::SmartScreen => {
            if sys::dword(HKEY_LOCAL_MACHINE, SYSTEM_POL, "EnableSmartScreen") == Some(0) {
                note(blocked_text());
            } else if let Some(on) = smartscreen_on() {
                dispatch_op(SecOp::SmartScreen(!on), applied, blocked_text());
            }
        }
        Op::Pua => if let Some(on) = pua_on() { dispatch_op(SecOp::MpU8 { prop: "PUAProtection", value: u8::from(!on) }, applied, blocked_text()); },
        Op::Cfa => if let Some(on) = cfa_on() { dispatch_op(SecOp::MpU8 { prop: "EnableControlledFolderAccess", value: u8::from(!on) }, applied, blocked_text()); },
        Op::MemoryIntegrity => {
            if let Some(on) = hvci_on() {
                let target = !on;
                let msg = if hvci_needs_restart(Some(target), hvci_running()) {
                    tr!("rust_settings.applied_restart_required").into()
                } else {
                    tr!("rust_settings.applied_no_restart_needed").into()
                };
                dispatch_op(SecOp::MemoryIntegrity(target), msg, blocked_text());
            }
        }
        Op::EdgeSmartScreen => {
            if sys::dword(HKEY_LOCAL_MACHINE, EDGE_POL, "SmartScreenEnabled").is_some() {
                note(blocked_text());
            } else if let Some(on) = edge_smartscreen_on() {
                let ok = sys::set_hkcu_dword(EDGE_SMARTSCREEN_KEY, "", u32::from(!on));
                note(if ok { applied } else { blocked_text() });
            }
        }
        Op::EdgePua => {
            if sys::dword(HKEY_LOCAL_MACHINE, EDGE_POL, "SmartScreenPuaEnabled").is_some() {
                note(blocked_text());
            } else if let Some(on) = edge_pua_on() {
                let ok = sys::set_hkcu_dword(EDGE_PUA_KEY, "", u32::from(!on));
                note(if ok { applied } else { blocked_text() });
            }
        }
        _ => {}
    }
}

pub(crate) fn toggle_defender(hwnd: HWND, kind: &str) {
    let Some(def) = def_snapshot().filter(|d| d.available) else {
        return open_uri(hwnd, "windowsdefender://threatsettings/");
    };
    if def.tamper {
        note(tr!("rust_settings.tamper_protection_is_on_change_it_in_win").into());
        return open_uri(hwnd, "windowsdefender://threatsettings/");
    }
    let applied = tr!("rust_settings.applied").to_string();
    let op = match kind {
        "realtime" => def.realtime.map(|on| SecOp::MpBool { prop: "DisableRealtimeMonitoring", value: on }),
        "behavior" => def.behavior.map(|on| SecOp::MpBool { prop: "DisableBehaviorMonitoring", value: on }),
        "ioav" => def.ioav.map(|on| SecOp::MpBool { prop: "DisableIOAVProtection", value: on }),
        "script" => def.script.map(|on| SecOp::MpBool { prop: "DisableScriptScanning", value: on }),
        "maps" => def.maps.map(|v| SecOp::MpU8 { prop: "MAPSReporting", value: match v { 0 => 2, _ => 0 } }),
        "samples" => def.samples.map(|v| SecOp::MpU8 { prop: "SubmitSamplesConsent", value: match v { 1 | 3 => 2, _ => 1 } }),
        _ => None,
    };
    if let Some(op) = op {
        dispatch_op(op, applied, blocked_text());
    } else {
        open_uri(hwnd, "windowsdefender://threatsettings/");
    }
}

pub(crate) fn add_exclusion(path: String) {
    if !valid_exclusion(&path) {
        return;
    }
    dispatch_op(
        SecOp::AddExclusion(path),
        tr!("rust_settings.exclusion_added").into(),
        blocked_text(),
    );
}

pub(crate) fn remove_exclusion(path: String) {
    if !valid_exclusion(&path) {
        return;
    }
    dispatch_op(
        SecOp::RemoveExclusion(path),
        tr!("rust_settings.exclusion_removed").into(),
        blocked_text(),
    );
}


/// Puts a quarantined file back. Defender allows that to an administrator only, so this asks through UAC.
pub(crate) fn restore(path: String) {
    std::thread::spawn(move || {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{INFINITE, WaitForSingleObject},
            UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        };
        let exe = std::path::PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join(r"Windows Defender\MpCmdRun.exe");
        let (verb, exe, args) = (wide("runas"), wide(&exe.to_string_lossy()), wide(&format!("-Restore -FilePath {}", quote_win_arg(&path))));
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        (info.lpVerb, info.lpFile, info.lpParameters) = (verb.as_ptr(), exe.as_ptr(), args.as_ptr());
        unsafe {
            if ShellExecuteExW(&mut info) != 0 && !info.hProcess.is_null() {
                WaitForSingleObject(info.hProcess, INFINITE);
                CloseHandle(info.hProcess);
            }
        }
        forget();
        note(if std::path::Path::new(&path).is_file() { tr!("rust_settings.file_restored") } else { tr!("rust_settings.not_restored_cancelled_or_the_file_is_no") }.into());
    });
}

/// Runs MpCmdRun in the background, one at a time, and says in the bottom bar how it ended.
pub(crate) fn defender(args: Vec<String>) {
    if BUSY.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        let exe = std::path::PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join(r"Windows Defender\MpCmdRun.exe");
        let ok = std::process::Command::new(exe).args(&args).creation_flags(NO_WINDOW).status().is_ok_and(|s| s.success());
        BUSY.store(false, SeqCst);
        forget();
        note(match (ok, args[0].as_str()) {
            (true, "-Scan") => tr!("rust_settings.done_no_threats_found"),
            (true, _) => tr!("rust_settings.virus_definitions_updated"),
            (false, _) => tr!("rust_settings.failed_or_threats_found_open_the_protect"),
        }
        .into());
    });
    ping();
}

