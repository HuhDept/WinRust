//! Security sub-page row builders (Threats, Firewall, App & Browser, Device, History).

use super::defender::{def_snapshot, read_defender};
use super::history::{History, State, read_threats};
use super::ops::{hvci_needs_restart, is_admin};
use super::status::{
    cfa_on, edge_pua_on, edge_smartscreen_on, fw_domain, fw_private, fw_public, health, hvci_on,
    hvci_running, pua_on, smartscreen_on, tpm,
};
use super::*;
use std::sync::atomic::Ordering::SeqCst;

// ---------- Sub-page rows ----------

pub(crate) fn on_label(x: bool) -> String {
    if x {
        tr!("rust_settings.on")
    } else {
        tr!("rust_settings.off_3")
    }.into()
}

pub(crate) fn rows() -> Vec<Row> {
    let def_opt = def_snapshot();
    if def_opt.is_none() {
        read_defender();
    }
    let def = def_opt.unwrap_or_default();
    let open_win = tr!("rust_settings.in_windows_security");
    let unknown = tr!("rust_settings.unknown_2");

    match VIEW.get() {
        SecView::Home => vec![],
        SecView::Threats => {
            let realtime_off = sys::dword(HKEY_LOCAL_MACHINE, &format!(r"{DEFENDER}\Real-Time Protection"), "DisableRealtimeMonitoring") == Some(1);
            let version = def.version.clone()
                .or_else(|| sys::string(HKEY_LOCAL_MACHINE, &format!(r"{DEFENDER}\Signature Updates"), "AVSignatureVersion"))
                .unwrap_or_else(|| unknown.into());
            let busy = |idle: &str| if BUSY.load(SeqCst) { tr!("rust_settings.working").to_string() } else { idle.to_string() };
            let tamper_tag = tr!("rust_settings.tamper_protection");
            let mp_val = |v: Option<bool>| match (v, def.tamper) {
                (Some(x), true) => format!("{}  ·  {tamper_tag}", on_label(x)),
                (Some(x), false) => on_label(x),
                (None, _) => unknown.into(),
            };
            let maps_val = match (def.maps, def.tamper) {
                (Some(0), true) => format!("{}  ·  {tamper_tag}", on_label(false)),
                (Some(0), false) => on_label(false),
                (Some(_), true) => format!("{}  ·  {tamper_tag}", on_label(true)),
                (Some(1), false) => tr!("rust_settings.basic").into(),
                (Some(_), false) => tr!("rust_settings.advanced_2").into(),
                (None, _) => unknown.into(),
            };
            let samples_val = match (def.samples, def.tamper) {
                (Some(2), true) => format!("{}  ·  {tamper_tag}", on_label(false)),
                (Some(2), false) => on_label(false),
                (Some(0), false) => tr!("rust_settings.always_prompt").into(),
                (Some(_), true) => format!("{}  ·  {tamper_tag}", on_label(true)),
                (Some(_), false) => on_label(true),
                (None, _) => unknown.into(),
            };
            let rt_val = if def.available { mp_val(def.realtime) } else { on_label(!realtime_off) };
            let mut rows = vec![
                Row::Header(tr!("rust_settings.protection").into()),
                Row::Info(tr!("rust_settings.antivirus").into(), health(4)),
                Row::Info(tr!("rust_settings.virus_definitions").into(), version),
                Row::Item(tr!("rust_settings.tamper_protection").into(), if def.available { format!("{}  ·  {open_win}", on_label(def.tamper)) } else { open_win.into() }, Cmd::DefenderUri("windowsdefender://threatsettings/")),
                Row::Item(tr!("rust_settings.real_time_protection").into(), rt_val, Cmd::SecToggle("realtime")),
                Row::Item(tr!("rust_settings.cloud_delivered_protection").into(), maps_val, Cmd::SecToggle("maps")),
                Row::Item(tr!("rust_settings.automatic_sample_submission").into(), samples_val, Cmd::SecToggle("samples")),
                Row::Item(tr!("rust_settings.behavior_monitoring").into(), mp_val(def.behavior), Cmd::SecToggle("behavior")),
                Row::Item(tr!("rust_settings.scan_downloaded_files_ioav").into(), mp_val(def.ioav), Cmd::SecToggle("ioav")),
                Row::Item(tr!("rust_settings.script_scanning").into(), mp_val(def.script), Cmd::SecToggle("script")),

                Row::Header(tr!("rust_settings.actions").into()),
                Row::Item(tr!("rust_settings.quick_scan").into(), busy(""), Cmd::Defender(&["-Scan", "-ScanType", "1"])),
                Row::Item(tr!("rust_settings.full_scan").into(), busy(tr!("rust_settings.can_take_hours")), Cmd::Defender(&["-Scan", "-ScanType", "2"])),
                Row::Item(tr!("rust_settings.scan_a_folder").into(), busy(""), Cmd::ScanFolder),
                Row::Item(tr!("rust_settings.update_virus_definitions").into(), busy(""), Cmd::Defender(&["-SignatureUpdate"])),

                Row::Header(tr!("rust_settings.ransomware_exclusions").into()),
                Row::Switch(tr!("rust_settings.controlled_folder_access").into(), cfa_on, Op::Cfa),
                Row::Item(tr!("rust_settings.add_folder_exclusion").into(), String::new(), Cmd::AddExclusion),
            ];
            match &def.exclusions {
                Some(list) if list.is_empty() => rows.push(Row::Info(tr!("rust_settings.no_folder_exclusions").into(), String::new())),
                Some(list) => {
                    for p in list.iter().take(12) {
                        rows.push(Row::Item(p.clone(), tr!("rust_settings.remove").into(), Cmd::RemoveExclusion(p.clone())));
                    }
                }
                None if def.available && !is_admin() => {
                    rows.push(Row::Info(tr!("rust_settings.saved_exclusions").into(), tr!("rust_settings.administrator_required").into()));
                }
                None => {}
            }
            rows.push(Row::Item(tr!("rust_settings.manage_exclusions").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://exclusions/")));
            rows.push(Row::Item(tr!("rust_settings.ransomware_protection").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://ransomwareprotection/")));
            rows
        }
        SecView::Firewall => vec![
            Row::Header(tr!("rust_settings.network_profiles").into()),
            Row::Info(tr!("rust_settings.status_3").into(), health(1)),
            Row::Switch(tr!("rust_settings.domain_network").into(), fw_domain, Op::FwDomain),
            Row::Switch(tr!("rust_settings.private_network").into(), fw_private, Op::FwPrivate),
            Row::Switch(tr!("rust_settings.public_network").into(), fw_public, Op::FwPublic),
            Row::Header(tr!("rust_settings.more_options").into()),
            Row::Item(tr!("rust_settings.firewall_settings").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://network/")),
        ],
        SecView::AppBrowser => vec![
            Row::Header(tr!("rust_settings.reputation_based_protection").into()),
            Row::Switch(tr!("rust_settings.smartscreen_apps_and_files").into(), smartscreen_on, Op::SmartScreen),
            Row::Switch(tr!("rust_settings.block_potentially_unwanted_apps_pua").into(), pua_on, Op::Pua),
            Row::Switch("SmartScreen (Microsoft Edge)".into(), edge_smartscreen_on, Op::EdgeSmartScreen),
            Row::Switch("SmartScreen PUA (Microsoft Edge)".into(), edge_pua_on, Op::EdgePua),
            Row::Header(tr!("rust_settings.more_options").into()),
            Row::Item(tr!("rust_settings.smart_app_control").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://smartapp/")),
            Row::Item(tr!("rust_settings.exploit_protection").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://exploitprotection/")),
            Row::Item(tr!("rust_settings.reputation_based_protection_2").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://smartscreenpua/")),
        ],
        SecView::Device => {
            let needs_restart = hvci_needs_restart(hvci_on(), hvci_running());
            let hvci_label = if needs_restart {
                tr!("rust_settings.memory_integrity_restart_required")
            } else {
                tr!("rust_settings.memory_integrity")
            };
            let lsa = sys::dword(HKEY_LOCAL_MACHINE, LSA_KEY, "RunAsPPL").is_some_and(|v| v != 0);
            let sec_boot = sys::dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled") == Some(1);
            vec![
                Row::Header(tr!("rust_settings.core_isolation").into()),
                Row::Switch(hvci_label.into(), hvci_on, Op::MemoryIntegrity),
                Row::Info(tr!("rust_settings.lsa_protection").into(), on_label(lsa)),
                Row::Header(tr!("rust_settings.hardware_security").into()),
                Row::Info(tr!("rust_settings.secure_boot").into(), on_label(sec_boot)),
                Row::Info("TPM".into(), tpm().map_or_else(|| tr!("rust_settings.none").into(), String::from)),
                Row::Header(tr!("rust_settings.more_options").into()),
                Row::Item(tr!("rust_settings.core_isolation_device_security").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://coreisolation/")),
            ]
        }
        SecView::History => {
            let mut rows = vec![
                Row::Item(tr!("rust_settings.open_full_protection_history").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://history")),
                Row::Header(tr!("rust_settings.recent_detections_2").into()),
            ];
            match &*THREATS.lock().unwrap() {
                Some(History::Unavailable) => rows.push(Row::Info(tr!("rust_settings.protection_history_unavailable").into(), String::new())),
                Some(History::List(list)) if list.is_empty() => rows.push(Row::Info(tr!("rust_settings.no_threats_found").into(), String::new())),
                Some(History::List(list)) => {
                    for th in list {
                        let value = if th.date.is_empty() { th.state.label().into() } else { format!("{}  ·  {}", th.date, th.state.label()) };
                        rows.push(if th.state == State::Quarantined && !th.path.is_empty() {
                            let file = th.path.rsplit('\\').next().unwrap_or("");
                            Row::Item(format!("{}  ·  {file}", th.name), value, Cmd::Restore(th.path.clone()))
                        } else {
                            Row::Info(th.name.clone(), value)
                        });
                        let skip = th.path.chars().count().saturating_sub(70);
                        let tail: String = th.path.chars().skip(skip).collect();
                        rows.push(Row::Info(String::new(), if skip > 0 { format!("…{tail}") } else { tail }));
                    }
                }
                None => {
                    read_threats();
                    rows.push(Row::Info(tr!("rust_settings.loading").into(), String::new()));
                }
            }
            rows
        }
    }
}
