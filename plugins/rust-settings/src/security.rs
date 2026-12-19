//! The Security page: live state via Security Center, Defender WMI (`root\Microsoft\Windows\Defender`), and registry.
//! Documented Win32/COM/WMI/registry calls only (no shell, no `reg.exe`, no PowerShell).
//! Settings locked by Windows Tamper Protection (or without a direct API) open the matching `windowsdefender://` page.
use super::*;
use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
};

static BUSY: AtomicBool = AtomicBool::new(false);
/// The threat history; None until it is read (again).
static THREATS: Mutex<Option<Vec<Threat>>> = Mutex::new(None);
static READING: AtomicBool = AtomicBool::new(false);
/// Cached Defender status & preferences; None until read on a background thread.
static DEF: Mutex<Option<DefState>> = Mutex::new(None);
static DEF_READING: AtomicBool = AtomicBool::new(false);
const NO_WINDOW: u32 = 0x0800_0000;

const DEFENDER: &str = r"SOFTWARE\Microsoft\Windows Defender";
const FW_BASE: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy";
const EXPLORER_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer";
const SYSTEM_POL: &str = r"SOFTWARE\Policies\Microsoft\Windows\System";
const EDGE_KEY: &str = r"Software\Microsoft\Edge";
const EDGE_POL: &str = r"SOFTWARE\Policies\Microsoft\Edge";
const HVCI_KEY: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";
const LSA_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Lsa";
const DEFENDER_NS: &str = r"root\Microsoft\Windows\Defender";

#[derive(Debug, Clone, Default)]
struct DefState {
    available: bool,
    tamper: bool,
    realtime: Option<bool>,
    behavior: Option<bool>,
    ioav: Option<bool>,
    script: Option<bool>,
    maps: Option<u8>,    // 0 off, 1 basic, 2 advanced
    samples: Option<u8>, // 0 prompt, 1 safe, 2 never, 3 all
    pua: Option<u8>,     // 0 off, 1 on, 2 audit
    cfa: Option<u8>,     // 0 off, 1 on, 2 audit
    version: Option<String>,
    exclusions: Option<Vec<String>>,
}

#[derive(Debug, PartialEq)]
struct Threat {
    name: String,
    date: String,
    action: String,
    quarantined: bool,
    path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SecOp {
    Firewall { profile: u8, on: bool }, // 1 domain, 2 private, 4 public
    SmartScreen(bool),
    MemoryIntegrity(bool),
    MpBool { prop: &'static str, value: bool },
    MpU8 { prop: &'static str, value: u8 },
    AddExclusion(String),
    RemoveExclusion(String),
}

fn mp_bool_prop(key: &str) -> Option<&'static str> {
    match key {
        "realtime" => Some("DisableRealtimeMonitoring"),
        "behavior" => Some("DisableBehaviorMonitoring"),
        "ioav" => Some("DisableIOAVProtection"),
        "script" => Some("DisableScriptScanning"),
        _ => None,
    }
}

fn mp_bool_key(prop: &str) -> Option<&'static str> {
    match prop {
        "DisableRealtimeMonitoring" => Some("realtime"),
        "DisableBehaviorMonitoring" => Some("behavior"),
        "DisableIOAVProtection" => Some("ioav"),
        "DisableScriptScanning" => Some("script"),
        _ => None,
    }
}

fn mp_u8_spec(key: &str) -> Option<(&'static str, u8)> {
    match key {
        "pua" => Some(("PUAProtection", 2)),
        "cfa" => Some(("EnableControlledFolderAccess", 2)),
        "maps" => Some(("MAPSReporting", 2)),
        "samples" => Some(("SubmitSamplesConsent", 3)),
        _ => None,
    }
}

fn mp_u8_key(prop: &str) -> Option<&'static str> {
    match prop {
        "PUAProtection" => Some("pua"),
        "EnableControlledFolderAccess" => Some("cfa"),
        "MAPSReporting" => Some("maps"),
        "SubmitSamplesConsent" => Some("samples"),
        _ => None,
    }
}

fn valid_exclusion(p: &str) -> bool {
    let t = p.trim();
    !t.is_empty() && t.len() <= 512 && !t.chars().any(|c| c.is_control())
}

fn parse_op(args: &[String]) -> Option<SecOp> {
    let bit = |s: &str| match s { "0" => Some(false), "1" => Some(true), _ => None };
    match args {
        [cmd, prof, val] if cmd == "fw" => {
            let profile: u8 = prof.parse().ok().filter(|p| matches!(p, 1 | 2 | 4))?;
            Some(SecOp::Firewall { profile, on: bit(val)? })
        }
        [cmd, val] if cmd == "smartscreen" => Some(SecOp::SmartScreen(bit(val)?)),
        [cmd, val] if cmd == "hvci" => Some(SecOp::MemoryIntegrity(bit(val)?)),
        [cmd, key, val] if cmd == "mp-bool" => Some(SecOp::MpBool { prop: mp_bool_prop(key)?, value: bit(val)? }),
        [cmd, key, val] if cmd == "mp-u8" => {
            let (prop, max) = mp_u8_spec(key)?;
            let value: u8 = val.parse().ok().filter(|&v| v <= max)?;
            Some(SecOp::MpU8 { prop, value })
        }
        [cmd, path] if cmd == "excl-add" && valid_exclusion(path) => Some(SecOp::AddExclusion(path.trim().to_string())),
        [cmd, path] if cmd == "excl-rm" && valid_exclusion(path) => Some(SecOp::RemoveExclusion(path.trim().to_string())),
        _ => None,
    }
}

fn encode_op(op: &SecOp) -> Vec<String> {
    let b = |x: bool| if x { "1" } else { "0" }.to_string();
    match op {
        SecOp::Firewall { profile, on } => vec!["--sec".into(), "fw".into(), profile.to_string(), b(*on)],
        SecOp::SmartScreen(on) => vec!["--sec".into(), "smartscreen".into(), b(*on)],
        SecOp::MemoryIntegrity(on) => vec!["--sec".into(), "hvci".into(), b(*on)],
        SecOp::MpBool { prop, value } => vec!["--sec".into(), "mp-bool".into(), mp_bool_key(prop).unwrap_or("").into(), b(*value)],
        SecOp::MpU8 { prop, value } => vec!["--sec".into(), "mp-u8".into(), mp_u8_key(prop).unwrap_or("").into(), value.to_string()],
        SecOp::AddExclusion(p) => vec!["--sec".into(), "excl-add".into(), p.clone()],
        SecOp::RemoveExclusion(p) => vec!["--sec".into(), "excl-rm".into(), p.clone()],
    }
}

/// Quotes one argument for Windows `CommandLineToArgvW` (escapes backslashes before quotes and before the closing quote).
fn quote_win_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| matches!(c, ' ' | '\t' | '"' | '\n' | '\r')) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut bs = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => bs += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', bs * 2 + 1));
                out.push('"');
                bs = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', bs));
                out.push(ch);
                bs = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', bs * 2));
    out.push('"');
    out
}

fn is_defender_uri(uri: &str) -> bool {
    uri.starts_with("windowsdefender://")
}

/// Entry point for elevated helper calls: `rust-settings.exe --sec ...`.
/// Returns process exit code: 0 ok, 1 refused/failed, 2 invalid arguments.
pub(super) fn run_cli(args: &[String]) -> i32 {
    let Some(op) = parse_op(args) else { return 2 };
    if apply_op(&op) { 0 } else { 1 }
}

/// True when this process runs with an elevated administrator token.
fn is_admin() -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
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

/// Sets a Windows Firewall profile through the documented `INetFwPolicy2` COM interface.
fn set_firewall_profile(profile: u8, on: bool) -> bool {
    use windows::{
        Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        core::{GUID, Interface},
    };
    // CLSID_NetFwPolicy2 and IID_INetFwPolicy2 from Windows SDK netfw.h (frozen since Vista).
    const CLSID_NET_FW_POLICY2: GUID = GUID::from_u128(0xE2B3_C97F_6AE1_41AC_817A_F6F9_2166_D7DD);
    const IID_INET_FW_POLICY2: GUID = GUID::from_u128(0x9832_5047_C671_4174_8D81_DEFC_D3F0_3186);
    if !matches!(profile, 1 | 2 | 4) {
        return false;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let raw: *mut c_void = match CoCreateInstance::<_, windows::core::IUnknown>(&CLSID_NET_FW_POLICY2, None, CLSCTX_INPROC_SERVER) {
            Ok(unk) => {
                let mut ppv: *mut c_void = std::ptr::null_mut();
                if unk.query(&IID_INET_FW_POLICY2, &mut ppv).is_err() || ppv.is_null() {
                    return false;
                }
                ppv
            }
            Err(_) => return false,
        };
        // Vtable: [0..2] IUnknown, [3..6] IDispatch, [7] get_CurrentProfileTypes, [8] get_FirewallEnabled, [9] put_FirewallEnabled.
        let vtbl = *(raw as *const *const *const c_void);
        let put_enabled: unsafe extern "system" fn(*mut c_void, i32, i16) -> i32 = std::mem::transmute(*vtbl.add(9));
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
        let hr = put_enabled(raw, profile as i32, if on { -1 } else { 0 });
        release(raw);
        hr >= 0
    }
}

fn wmi_connect() -> Option<windows::Win32::System::Wmi::IWbemServices> {
    use windows::{
        Win32::System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE},
            Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
            Wmi::{IWbemLocator, WbemLocator},
        },
        core::BSTR,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc.ConnectServer(&BSTR::from(DEFENDER_NS), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?;
        Some(svc)
    }
}

fn wmi_first(svc: &windows::Win32::System::Wmi::IWbemServices, wql: &str) -> Option<windows::Win32::System::Wmi::IWbemClassObject> {
    use windows::{
        Win32::System::Wmi::{IEnumWbemClassObject, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE},
        core::BSTR,
    };
    unsafe {
        let e: IEnumWbemClassObject = svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(wql), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let mut objs = [None];
        let mut n = 0;
        let _ = e.Next(WBEM_INFINITE, &mut objs, &mut n);
        objs[0].take()
    }
}

fn wmi_get(o: &windows::Win32::System::Wmi::IWbemClassObject, prop: &str) -> Option<windows::Win32::System::Variant::VARIANT> {
    use windows::Win32::System::Variant::VARIANT;
    let mut v = VARIANT::default();
    unsafe { o.Get(&windows::core::HSTRING::from(prop), 0, &mut v, None, None).ok().map(|_| v) }
}

fn wmi_bool(o: &windows::Win32::System::Wmi::IWbemClassObject, prop: &str) -> Option<bool> {
    use windows::Win32::System::Variant::{VARIANT_NOVALUEPROP, VT_BOOL, VT_EMPTY, VT_NULL, VariantChangeType};
    let v = wmi_get(o, prop)?;
    if matches!(v.vt(), VT_EMPTY | VT_NULL) {
        return None;
    }
    let mut out = windows::Win32::System::Variant::VARIANT::default();
    unsafe {
        VariantChangeType(&mut out, &v, VARIANT_NOVALUEPROP, VT_BOOL).ok()?;
        Some(out.Anonymous.Anonymous.Anonymous.boolVal.as_bool())
    }
}

fn wmi_u8(o: &windows::Win32::System::Wmi::IWbemClassObject, prop: &str) -> Option<u8> {
    use windows::Win32::System::Variant::{VARIANT_NOVALUEPROP, VT_EMPTY, VT_I8, VT_NULL, VariantChangeType};
    let v = wmi_get(o, prop)?;
    if matches!(v.vt(), VT_EMPTY | VT_NULL) {
        return None;
    }
    let mut out = windows::Win32::System::Variant::VARIANT::default();
    unsafe {
        VariantChangeType(&mut out, &v, VARIANT_NOVALUEPROP, VT_I8).ok()?;
        u8::try_from(out.Anonymous.Anonymous.Anonymous.llVal).ok()
    }
}

fn wmi_str(o: &windows::Win32::System::Wmi::IWbemClassObject, prop: &str) -> Option<String> {
    use windows::Win32::System::Variant::{VARIANT_NOVALUEPROP, VT_BSTR, VT_EMPTY, VT_NULL, VariantChangeType};
    let v = wmi_get(o, prop)?;
    if matches!(v.vt(), VT_EMPTY | VT_NULL) {
        return None;
    }
    let mut out = windows::Win32::System::Variant::VARIANT::default();
    unsafe {
        VariantChangeType(&mut out, &v, VARIANT_NOVALUEPROP, VT_BSTR).ok()?;
        let s = String::from_utf16(&out.Anonymous.Anonymous.Anonymous.bstrVal).ok()?;
        (!s.is_empty()).then_some(s)
    }
}

fn wmi_str_list(o: &windows::Win32::System::Wmi::IWbemClassObject, prop: &str) -> Option<Vec<String>> {
    use windows::{
        Win32::System::{
            Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::{VT_ARRAY, VT_BSTR},
        },
        core::BSTR,
    };
    let v = wmi_get(o, prop)?;
    if v.vt() != (VT_ARRAY | VT_BSTR) {
        return None;
    }
    unsafe {
        let sa = v.Anonymous.Anonymous.Anonymous.parray;
        if sa.is_null() {
            return Some(vec![]);
        }
        let lo = SafeArrayGetLBound(sa, 1).ok()?;
        let hi = SafeArrayGetUBound(sa, 1).ok()?;
        let mut out = Vec::new();
        for i in lo..=hi {
            let mut raw = BSTR::new();
            if SafeArrayGetElement(sa, &i, &mut raw as *mut _ as *mut c_void).is_ok() {
                let s = raw.to_string();
                if !s.is_empty() && !s.starts_with("N/A:") {
                    out.push(s);
                }
            }
        }
        Some(out)
    }
}

fn wmi_exec_mp(method: &str, prop: &str, val: windows::Win32::System::Variant::VARIANT) -> bool {
    use windows::{
        Win32::System::Wmi::IWbemClassObject,
        core::{BSTR, HSTRING},
    };
    let Some(svc) = wmi_connect() else { return false };
    unsafe {
        let mut cls: Option<IWbemClassObject> = None;
        if svc.GetObject(&BSTR::from("MSFT_MpPreference"), Default::default(), None, Some(&mut cls), None).is_err() {
            return false;
        }
        let Some(cls) = cls else { return false };
        let mut in_sig: Option<IWbemClassObject> = None;
        if cls.GetMethod(&HSTRING::from(method), 0, &mut in_sig, std::ptr::null_mut()).is_err() {
            return false;
        }
        let Some(in_sig) = in_sig else { return false };
        let Ok(in_inst) = in_sig.SpawnInstance(0) else { return false };
        if in_inst.Put(&HSTRING::from(prop), 0, &val, 0).is_err() {
            return false;
        }
        let mut out: Option<IWbemClassObject> = None;
        if svc.ExecMethod(&BSTR::from("MSFT_MpPreference"), &BSTR::from(method), Default::default(), None, &in_inst, Some(&mut out), None).is_err() {
            return false;
        }
        // Defender returns S_OK on COM even when Tamper Protection or policy refuses the change: check ReturnValue.
        out.is_some_and(|o| wmi_u8(&o, "ReturnValue") == Some(0))
    }
}

fn wmi_set_mp_bool(prop: &str, value: bool) -> bool {
    use windows::Win32::System::Variant::{VARIANT, VT_BOOL};
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal = value.into();
    }
    wmi_exec_mp("Set", prop, v)
}

fn wmi_set_mp_u8(prop: &str, value: u8) -> bool {
    use windows::Win32::System::Variant::{VARIANT, VT_UI1};
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_UI1;
        inner.Anonymous.bVal = value;
    }
    wmi_exec_mp("Set", prop, v)
}

fn wmi_mp_exclusion(add: bool, path: &str) -> bool {
    use windows::{
        Win32::System::{
            Ole::{SafeArrayCreateVector, SafeArrayPutElement},
            Variant::{VARIANT, VT_ARRAY, VT_BSTR},
        },
        core::BSTR,
    };
    unsafe {
        let sa = SafeArrayCreateVector(VT_BSTR, 0, 1);
        if sa.is_null() {
            return false;
        }
        let b = BSTR::from(path);
        let raw = b.into_raw();
        let idx = 0i32;
        let put = SafeArrayPutElement(sa, &idx, raw as *const c_void);
        drop(BSTR::from_raw(raw));
        if put.is_err() {
            let _ = windows::Win32::System::Ole::SafeArrayDestroy(sa);
            return false;
        }
        let mut v = VARIANT::default();
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_ARRAY | VT_BSTR;
        inner.Anonymous.parray = sa; // VARIANT::drop calls VariantClear, freeing the SAFEARRAY
        wmi_exec_mp(if add { "Add" } else { "Remove" }, "ExclusionPath", v)
    }
}

fn apply_op(op: &SecOp) -> bool {
    match op {
        SecOp::Firewall { profile, on } => set_firewall_profile(*profile, *on),
        SecOp::SmartScreen(on) => sys::set_hklm_string(EXPLORER_KEY, "SmartScreenEnabled", if *on { "Warn" } else { "Off" }),
        SecOp::MemoryIntegrity(on) => sys::set_hklm_dword(HVCI_KEY, "Enabled", u32::from(*on)),
        SecOp::MpBool { prop, value } => wmi_set_mp_bool(prop, *value),
        SecOp::MpU8 { prop, value } => wmi_set_mp_u8(prop, *value),
        SecOp::AddExclusion(path) => wmi_mp_exclusion(true, path),
        SecOp::RemoveExclusion(path) => wmi_mp_exclusion(false, path),
    }
}

fn dispatch_op(op: SecOp, ok_msg: String, blocked_msg: String) {
    std::thread::spawn(move || {
        let ok = if is_admin() {
            Some(apply_op(&op))
        } else {
            run_elevated(&op)
        };
        forget();
        match ok {
            Some(true) => note(ok_msg),
            Some(false) => note(blocked_msg),
            None => note(t!("Отменено", "Cancelled", ja: "キャンセルされました", pt: "Cancelado", zh: "已取消", es: "Cancelado", de: "Abgebrochen", fr: "Annulé", tr: "İptal edildi", tw: "已取消", ko: "취소됨").into()),
        }
    });
}

/// Runs `rust-settings.exe --sec ...` elevated via UAC. Returns None if cancelled by user, Some(success) otherwise.
fn run_elevated(op: &SecOp) -> Option<bool> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
    };
    let me = std::env::current_exe().ok()?;
    let args = encode_op(op).into_iter().map(|a| quote_win_arg(&a)).collect::<Vec<_>>().join(" ");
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

fn read_defender() {
    if DEF_READING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut st = DefState::default();
        if let Some(svc) = wmi_connect() {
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
        *DEF.lock().unwrap() = Some(st);
        DEF_READING.store(false, SeqCst);
        ping();
    });
}

fn def_snapshot() -> Option<DefState> {
    DEF.lock().unwrap().clone()
}

/// The newest detections out of `wevtutil ... /f:xml` (newest event first; one detection logs several events).
fn parse(xml: &str) -> Vec<Threat> {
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

fn read_threats() {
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

/// The next look at the page reads Defender state and threat history again.
pub(super) fn forget() {
    *THREATS.lock().unwrap() = None;
    *DEF.lock().unwrap() = None;
}

#[repr(C)]
#[derive(Default)]
struct TpmInfo {
    struct_version: u32,
    tpm_version: u32,
    interface: u32,
    revision: u32,
}

#[link(name = "tbs")]
unsafe extern "system" {
    fn Tbsi_GetDeviceInfo(size: u32, info: *mut TpmInfo) -> u32;
}

fn tpm() -> Option<&'static str> {
    let mut i = TpmInfo::default();
    (unsafe { Tbsi_GetDeviceInfo(size_of::<TpmInfo>() as u32, &mut i) } == 0).then_some(if i.tpm_version == 2 { "2.0" } else { "1.2" })
}

#[link(name = "wscapi")]
unsafe extern "system" {
    fn WscGetSecurityProviderHealth(providers: u32, health: *mut i32) -> i32;
}

/// wscapi.dll exists (Windows Server has none). It is delay-loaded, so calling into a missing one would end the process.
fn security_center() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| !unsafe { LoadLibraryExW(windows_sys::w!("wscapi.dll"), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_null())
}

/// 1 = firewall, 4 = antivirus; the Security Center counts third-party products too.
fn health(provider: u32) -> String {
    let mut h = -1;
    let result = if security_center() { unsafe { WscGetSecurityProviderHealth(provider, &mut h) } } else { -1 };
    match (result, h) {
        (0, 0) => t!("в порядке", "OK", ja: "正常", pt: "OK", zh: "正常", es: "correcto", de: "in Ordnung", fr: "OK", tr: "sorun yok", tw: "正常", ko: "정상").into(),
        (0, _) => t!("требует внимания", "needs attention", ja: "要確認", pt: "requer atenção", zh: "需要注意", es: "requiere atención", de: "Aufmerksamkeit erforderlich", fr: "attention requise", tr: "dikkat gerekiyor", tw: "需要注意", ko: "확인 필요").into(),
        _ => t!("неизвестно", "unknown", ja: "不明", pt: "desconhecido", zh: "未知", es: "desconocido", de: "unbekannt", fr: "inconnu", tr: "bilinmiyor", tw: "未知", ko: "알 수 없음").into(),
    }
}

fn fw_state(subkey: &str) -> Option<bool> {
    sys::dword(HKEY_LOCAL_MACHINE, &format!(r"{FW_BASE}\{subkey}"), "EnableFirewall").map(|v| v != 0)
}

pub(super) fn fw_domain() -> Option<bool> { fw_state("DomainProfile") }
pub(super) fn fw_private() -> Option<bool> { fw_state("StandardProfile") }
pub(super) fn fw_public() -> Option<bool> { fw_state("PublicProfile") }

pub(super) fn smartscreen_on() -> Option<bool> {
    if sys::dword(HKEY_LOCAL_MACHINE, SYSTEM_POL, "EnableSmartScreen") == Some(0) {
        return Some(false);
    }
    Some(sys::string(HKEY_LOCAL_MACHINE, EXPLORER_KEY, "SmartScreenEnabled").is_none_or(|v| v != "Off"))
}

pub(super) fn edge_smartscreen_on() -> Option<bool> {
    if sys::dword(HKEY_LOCAL_MACHINE, EDGE_POL, "SmartScreenEnabled") == Some(0) {
        return Some(false);
    }
    Some(sys::dword(HKEY_CURRENT_USER, EDGE_KEY, "SmartScreenEnabled") != Some(0))
}

pub(super) fn edge_pua_on() -> Option<bool> {
    if sys::dword(HKEY_LOCAL_MACHINE, EDGE_POL, "SmartScreenPuaEnabled") == Some(0) {
        return Some(false);
    }
    Some(sys::dword(HKEY_CURRENT_USER, EDGE_KEY, "SmartScreenPuaEnabled") != Some(0))
}

pub(super) fn pua_on() -> Option<bool> {
    def_snapshot().filter(|d| d.available).and_then(|d| d.pua).map(|v| v != 0)
}

pub(super) fn cfa_on() -> Option<bool> {
    def_snapshot().filter(|d| d.available).and_then(|d| d.cfa).map(|v| v == 1)
}

pub(super) fn hvci_on() -> Option<bool> {
    sys::dword(HKEY_LOCAL_MACHINE, HVCI_KEY, "Enabled").map(|v| v == 1)
}

pub(super) fn open_uri(hwnd: HWND, uri: &str) {
    if !is_defender_uri(uri) {
        return;
    }
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    unsafe { ShellExecuteW(hwnd, wide("open").as_ptr(), wide(uri).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

fn blocked_text() -> String {
    t!("Заблокировано политикой или защитой от подделки", "Blocked by policy or Tamper Protection", ja: "ポリシーまたは改ざん防止でブロックされました", pt: "Bloqueado por política ou proteção contra violação", zh: "被策略或篡改防护阻止", es: "Bloqueado por directiva o protección contra alteraciones", de: "Durch Richtlinie oder Manipulationsschutz blockiert", fr: "Bloqué par une stratégie ou la protection contre les falsifications", tr: "İlke veya kurcalama koruması tarafından engellendi", tw: "已遭原則或竄改防護封鎖", ko: "정책 또는 변조 방지로 차단됨").into()
}

pub(super) fn toggle(op: Op) {
    let applied = t!("Применено", "Applied", ja: "適用しました", pt: "Aplicado", zh: "已应用", es: "Aplicado", de: "Übernommen", fr: "Appliqué", tr: "Uygulandı", tw: "已套用", ko: "적용됨").to_string();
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
                let restart = t!("Применено: требуется перезагрузка", "Applied: restart required", ja: "適用しました: 再起動が必要です", pt: "Aplicado: reinicialização necessária", zh: "已应用：需要重启", es: "Aplicado: es necesario reiniciar", de: "Übernommen: Neustart erforderlich", fr: "Appliqué : redémarrage requis", tr: "Uygulandı: yeniden başlatma gerekiyor", tw: "已套用：需要重新啟動", ko: "적용됨: 다시 시작 필요").into();
                dispatch_op(SecOp::MemoryIntegrity(!on), restart, blocked_text());
            }
        }
        Op::EdgeSmartScreen => {
            if sys::dword(HKEY_LOCAL_MACHINE, EDGE_POL, "SmartScreenEnabled") == Some(0) {
                note(blocked_text());
            } else if let Some(on) = edge_smartscreen_on() {
                let ok = sys::set_hkcu_dword(EDGE_KEY, "SmartScreenEnabled", u32::from(!on));
                note(if ok { applied } else { blocked_text() });
            }
        }
        Op::EdgePua => {
            if sys::dword(HKEY_LOCAL_MACHINE, EDGE_POL, "SmartScreenPuaEnabled") == Some(0) {
                note(blocked_text());
            } else if let Some(on) = edge_pua_on() {
                let ok = sys::set_hkcu_dword(EDGE_KEY, "SmartScreenPuaEnabled", u32::from(!on));
                note(if ok { applied } else { blocked_text() });
            }
        }
        _ => {}
    }
}

pub(super) fn toggle_defender(hwnd: HWND, kind: &str) {
    let Some(def) = def_snapshot().filter(|d| d.available) else {
        return open_uri(hwnd, "windowsdefender://threatsettings/");
    };
    if def.tamper {
        note(t!("Защита от подделки включена: откройте Безопасность Windows", "Tamper Protection is on: change it in Windows Security", ja: "改ざん防止がオンです: Windows セキュリティで変更してください", pt: "Proteção contra violação ativa: altere no Segurança do Windows", zh: "篡改防护已开启：请在 Windows 安全中心中更改", es: "Protección contra alteraciones activada: cámbialo en Seguridad de Windows", de: "Manipulationsschutz ist aktiv: in Windows-Sicherheit ändern", fr: "Protection contre les falsifications active : modifiez-la dans Sécurité Windows", tr: "Kurcalama koruması açık: Windows Güvenliği'nde değiştir", tw: "竄改防護已開啟：請在 Windows 安全性中變更", ko: "변조 방지가 켜져 있음: Windows 보안에서 변경하세요").into());
        return open_uri(hwnd, "windowsdefender://threatsettings/");
    }
    let applied = t!("Применено", "Applied", ja: "適用しました", pt: "Aplicado", zh: "已应用", es: "Aplicado", de: "Übernommen", fr: "Appliqué", tr: "Uygulandı", tw: "已套用", ko: "적용됨").to_string();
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

pub(super) fn add_exclusion(path: String) {
    if !valid_exclusion(&path) {
        return;
    }
    dispatch_op(
        SecOp::AddExclusion(path),
        t!("Исключение добавлено", "Exclusion added", ja: "除外を追加しました", pt: "Exclusão adicionada", zh: "已添加排除项", es: "Exclusión añadida", de: "Ausschluss hinzugefügt", fr: "Exclusion ajoutée", tr: "Dışlama eklendi", tw: "已新增排除項目", ko: "제외 항목이 추가됨").into(),
        blocked_text(),
    );
}

pub(super) fn remove_exclusion(path: String) {
    if !valid_exclusion(&path) {
        return;
    }
    dispatch_op(
        SecOp::RemoveExclusion(path),
        t!("Исключение удалено", "Exclusion removed", ja: "除外を削除しました", pt: "Exclusão removida", zh: "已移除排除项", es: "Exclusión eliminada", de: "Ausschluss entfernt", fr: "Exclusion supprimée", tr: "Dışlama kaldırıldı", tw: "已移除排除項目", ko: "제외 항목이 제거됨").into(),
        blocked_text(),
    );
}

pub(super) fn rows() -> Vec<Row> {
    let def_opt = def_snapshot();
    if def_opt.is_none() {
        read_defender();
    }
    let def = def_opt.unwrap_or_default();
    let realtime_off = sys::dword(HKEY_LOCAL_MACHINE, &format!(r"{DEFENDER}\Real-Time Protection"), "DisableRealtimeMonitoring") == Some(1);
    let version = def.version.clone()
        .or_else(|| sys::string(HKEY_LOCAL_MACHINE, &format!(r"{DEFENDER}\Signature Updates"), "AVSignatureVersion"))
        .unwrap_or_else(|| t!("неизвестно", "unknown", ja: "不明", pt: "desconhecido", zh: "未知", es: "desconocido", de: "unbekannt", fr: "inconnu", tr: "bilinmiyor", tw: "未知", ko: "알 수 없음").into());
    let busy = |idle: &str| if BUSY.load(SeqCst) { t!("выполняется…", "working…", ja: "実行中…", pt: "em andamento…", zh: "正在进行…", es: "en curso…", de: "läuft …", fr: "en cours…", tr: "sürüyor…", tw: "進行中…", ko: "진행 중…").to_string() } else { idle.to_string() };
    let on = |x: bool| -> String { if x { t!("включена", "on", ja: "オン", pt: "ativada", zh: "已开启", es: "activada", de: "ein", fr: "activée", tr: "açık", tw: "開啟", ko: "켜짐") } else { t!("выключена", "off", ja: "オフ", pt: "desativada", zh: "已关闭", es: "desactivada", de: "aus", fr: "désactivée", tr: "kapalı", tw: "關閉", ko: "꺼짐") }.into() };
    let tamper_tag = t!("защита от подделки", "Tamper Protection", ja: "改ざん防止", pt: "proteção contra violação", zh: "篡改防护", es: "protección contra alteraciones", de: "Manipulationsschutz", fr: "protection falsification", tr: "kurcalama koruması", tw: "竄改防護", ko: "변조 방지");
    let mp_val = |v: Option<bool>| match (v, def.tamper) {
        (Some(x), true) => format!("{}  ·  {tamper_tag}", on(x)),
        (Some(x), false) => on(x),
        (None, _) => t!("неизвестно", "unknown", ja: "不明", pt: "desconhecido", zh: "未知", es: "desconocido", de: "unbekannt", fr: "inconnu", tr: "bilinmiyor", tw: "未知", ko: "알 수 없음").into(),
    };
    let maps_val = match (def.maps, def.tamper) {
        (Some(0), true) => format!("{}  ·  {tamper_tag}", on(false)),
        (Some(0), false) => on(false),
        (Some(_), true) => format!("{}  ·  {tamper_tag}", on(true)),
        (Some(1), false) => t!("базовая", "basic", ja: "基本", pt: "básica", zh: "基本", es: "básica", de: "einfach", fr: "de base", tr: "temel", tw: "基本", ko: "기본").into(),
        (Some(_), false) => t!("расширенная", "advanced", ja: "詳細", pt: "avançada", zh: "高级", es: "avanzada", de: "erweitert", fr: "avancée", tr: "gelişmiş", tw: "進階", ko: "고급").into(),
        (None, _) => t!("неизвестно", "unknown", ja: "不明", pt: "desconhecido", zh: "未知", es: "desconocido", de: "unbekannt", fr: "inconnu", tr: "bilinmiyor", tw: "未知", ko: "알 수 없음").into(),
    };
    let samples_val = match (def.samples, def.tamper) {
        (Some(2), true) => format!("{}  ·  {tamper_tag}", on(false)),
        (Some(2), false) => on(false),
        (Some(0), false) => t!("всегда спрашивать", "always prompt", ja: "常に確認", pt: "sempre perguntar", zh: "始终提示", es: "preguntar siempre", de: "immer fragen", fr: "toujours demander", tr: "her zaman sor", tw: "一律提示", ko: "항상 묻기").into(),
        (Some(_), true) => format!("{}  ·  {tamper_tag}", on(true)),
        (Some(_), false) => on(true),
        (None, _) => t!("неизвестно", "unknown", ja: "不明", pt: "desconhecido", zh: "未知", es: "desconocido", de: "unbekannt", fr: "inconnu", tr: "bilinmiyor", tw: "未知", ko: "알 수 없음").into(),
    };
    let hklm = |key: &str, name: &str| sys::dword(HKEY_LOCAL_MACHINE, key, name);
    let rt_val = if def.available { mp_val(def.realtime) } else { on(!realtime_off) };
    let lsa = hklm(LSA_KEY, "RunAsPPL").is_some_and(|v| v != 0);
    let open_win = t!("в Безопасности Windows", "in Windows Security", ja: "Windows セキュリティで", pt: "no Segurança do Windows", zh: "在 Windows 安全中心", es: "en Seguridad de Windows", de: "in Windows-Sicherheit", fr: "dans Sécurité Windows", tr: "Windows Güvenliği'nde", tw: "在 Windows 安全性中", ko: "Windows 보안에서");

    let mut rows = vec![
        Row::Header(t!("Защита от вирусов и угроз", "Virus & threat protection", ja: "ウイルスと脅威の防止", pt: "Proteção contra vírus e ameaças", zh: "病毒和威胁防护", es: "Protección contra virus y amenazas", de: "Viren- & Bedrohungsschutz", fr: "Protection contre les virus et menaces", tr: "Virüs ve tehdit koruması", tw: "病毒與威脅防護", ko: "바이러스 및 위협 방지").into()),
        Row::Info(t!("Антивирус", "Antivirus", ja: "ウイルス対策", pt: "Antivírus", zh: "防病毒", es: "Antivirus", de: "Virenschutz", fr: "Antivirus", tr: "Virüsten koruma", tw: "防毒", ko: "바이러스 백신").into(), health(4)),
        Row::Info(t!("Версия вирусных баз", "Virus definitions", ja: "ウイルス定義", pt: "Definições de vírus", zh: "病毒定义版本", es: "Definiciones de virus", de: "Virendefinitionen", fr: "Définitions de virus", tr: "Virüs tanımları", tw: "病毒定義", ko: "바이러스 정의").into(), version),
        Row::Item(t!("Защита от подделки", "Tamper Protection", ja: "改ざん防止", pt: "Proteção contra violação", zh: "篡改防护", es: "Protección contra alteraciones", de: "Manipulationsschutz", fr: "Protection contre les falsifications", tr: "Kurcalama koruması", tw: "竄改防護", ko: "변조 방지").into(), if def.available { format!("{}  ·  {open_win}", on(def.tamper)) } else { open_win.into() }, Cmd::DefenderUri("windowsdefender://threatsettings/")),
        Row::Item(t!("Защита в реальном времени", "Real-time protection", ja: "リアルタイム保護", pt: "Proteção em tempo real", zh: "实时保护", es: "Protección en tiempo real", de: "Echtzeitschutz", fr: "Protection en temps réel", tr: "Gerçek zamanlı koruma", tw: "即時保護", ko: "실시간 보호").into(), rt_val, Cmd::SecToggle("realtime")),
        Row::Item(t!("Облачная защита", "Cloud-delivered protection", ja: "クラウド提供の保護", pt: "Proteção fornecida pela nuvem", zh: "云提供的保护", es: "Protección en la nube", de: "Cloudbasierter Schutz", fr: "Protection dans le cloud", tr: "Bulut tabanlı koruma", tw: "雲端提供的保護", ko: "클라우드 전송 보호").into(), maps_val, Cmd::SecToggle("maps")),
        Row::Item(t!("Автоматическая отправка образцов", "Automatic sample submission", ja: "サンプルの自動送信", pt: "Envio automático de amostras", zh: "自动提交样本", es: "Envío automático de muestras", de: "Automatische Übermittlung von Beispielen", fr: "Envoi automatique d’échantillons", tr: "Otomatik örnek gönderimi", tw: "自動提交範例", ko: "자동 샘플 전송").into(), samples_val, Cmd::SecToggle("samples")),
        Row::Item(t!("Мониторинг поведения", "Behavior monitoring", ja: "動作監視", pt: "Monitoramento de comportamento", zh: "行为监控", es: "Supervisión de comportamiento", de: "Verhaltensüberwachung", fr: "Surveillance comportementale", tr: "Davranış izleme", tw: "行為監視", ko: "동작 모니터링").into(), mp_val(def.behavior), Cmd::SecToggle("behavior")),
        Row::Item(t!("Проверка загружаемых файлов", "Scan downloaded files (IOAV)", ja: "ダウンロード ファイルのスキャン", pt: "Verificar arquivos baixados", zh: "扫描下载的文件", es: "Examinar archivos descargados", de: "Downloads prüfen (IOAV)", fr: "Analyser les fichiers téléchargés", tr: "İndirilen dosyaları tara", tw: "掃描下載的檔案", ko: "다운로드한 파일 검사").into(), mp_val(def.ioav), Cmd::SecToggle("ioav")),
        Row::Item(t!("Проверка скриптов", "Script scanning", ja: "スクリプトのスキャン", pt: "Verificação de scripts", zh: "脚本扫描", es: "Análisis de scripts", de: "Skriptprüfung", fr: "Analyse des scripts", tr: "Betik taraması", tw: "指令碼掃描", ko: "스크립트 검사").into(), mp_val(def.script), Cmd::SecToggle("script")),

        Row::Header(t!("Действия", "Actions", ja: "操作", pt: "Ações", zh: "操作", es: "Acciones", de: "Aktionen", fr: "Actions", tr: "İşlemler", tw: "動作", ko: "작업").into()),
        Row::Item(t!("Быстрая проверка", "Quick scan", ja: "クイック スキャン", pt: "Verificação rápida", zh: "快速扫描", es: "Examen rápido", de: "Schnellüberprüfung", fr: "Analyse rapide", tr: "Hızlı tarama", tw: "快速掃描", ko: "빠른 검사").into(), busy(""), Cmd::Defender(&["-Scan", "-ScanType", "1"])),
        Row::Item(t!("Полная проверка", "Full scan", ja: "フル スキャン", pt: "Verificação completa", zh: "全面扫描", es: "Examen completo", de: "Vollständige Überprüfung", fr: "Analyse complète", tr: "Tam tarama", tw: "完整掃描", ko: "전체 검사").into(), busy(t!("может идти часами", "can take hours", ja: "数時間かかることがあります", pt: "pode levar horas", zh: "可能需要数小时", es: "puede tardar horas", de: "kann Stunden dauern", fr: "peut durer des heures", tr: "saatler sürebilir", tw: "可能需要數小時", ko: "몇 시간이 걸릴 수 있음")), Cmd::Defender(&["-Scan", "-ScanType", "2"])),
        Row::Item(t!("Проверить папку…", "Scan a folder…", ja: "フォルダーをスキャン…", pt: "Verificar uma pasta…", zh: "扫描文件夹…", es: "Examinar una carpeta…", de: "Ordner überprüfen …", fr: "Analyser un dossier…", tr: "Klasör tara…", tw: "掃描資料夾…", ko: "폴더 검사…").into(), busy(""), Cmd::ScanFolder),
        Row::Item(t!("Обновить вирусные базы", "Update virus definitions", ja: "ウイルス定義を更新", pt: "Atualizar definições de vírus", zh: "更新病毒定义", es: "Actualizar definiciones de virus", de: "Virendefinitionen aktualisieren", fr: "Mettre à jour les définitions", tr: "Virüs tanımlarını güncelle", tw: "更新病毒定義", ko: "바이러스 정의 업데이트").into(), busy(""), Cmd::Defender(&["-SignatureUpdate"])),

        Row::Header(t!("Брандмауэр и защита сети", "Firewall & network protection", ja: "ファイアウォールとネットワーク保護", pt: "Firewall e proteção de rede", zh: "防火墙和网络保护", es: "Firewall y protección de red", de: "Firewall & Netzwerkschutz", fr: "Pare-feu et protection réseau", tr: "Güvenlik duvarı ve ağ koruması", tw: "防火牆與網路防護", ko: "방화벽 및 네트워크 보호").into()),
        Row::Info(t!("Брандмауэр", "Firewall", ja: "ファイアウォール", pt: "Firewall", zh: "防火墙", es: "Firewall", de: "Firewall", fr: "Pare-feu", tr: "Güvenlik duvarı", tw: "防火牆", ko: "방화벽").into(), health(1)),
        Row::Switch(t!("Сеть домена", "Domain network", ja: "ドメイン ネットワーク", pt: "Rede de domínio", zh: "域网络", es: "Red de dominio", de: "Domänennetzwerk", fr: "Réseau de domaine", tr: "Etki alanı ağı", tw: "網域網路", ko: "도메인 네트워크").into(), fw_domain, Op::FwDomain),
        Row::Switch(t!("Частная сеть", "Private network", ja: "プライベート ネットワーク", pt: "Rede privada", zh: "专用网络", es: "Red privada", de: "Privates Netzwerk", fr: "Réseau privé", tr: "Özel ağ", tw: "私人網路", ko: "개인 네트워크").into(), fw_private, Op::FwPrivate),
        Row::Switch(t!("Общедоступная сеть", "Public network", ja: "パブリック ネットワーク", pt: "Rede pública", zh: "公用网络", es: "Red pública", de: "Öffentliches Netzwerk", fr: "Réseau public", tr: "Ortak ağ", tw: "公用網路", ko: "공용 네트워크").into(), fw_public, Op::FwPublic),
        Row::Item(t!("Параметры брандмауэра…", "Firewall settings…", ja: "ファイアウォール設定…", pt: "Configurações do firewall…", zh: "防火墙设置…", es: "Configuración del firewall…", de: "Firewalleinstellungen …", fr: "Paramètres du pare-feu…", tr: "Güvenlik duvarı ayarları…", tw: "防火牆設定…", ko: "방화벽 설정…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://network/")),

        Row::Header(t!("Управление приложениями и браузером", "App & browser control", ja: "アプリとブラウザー コントロール", pt: "Controle de aplicativos e navegador", zh: "应用和浏览器控制", es: "Control de aplicaciones y navegador", de: "App- & Browsersteuerung", fr: "Contrôle des applications et du navigateur", tr: "Uygulama ve tarayıcı denetimi", tw: "應用程式與瀏覽器控制", ko: "앱 및 브라우저 컨트롤").into()),
        Row::Switch(t!("SmartScreen (приложения и файлы)", "SmartScreen (apps and files)", ja: "SmartScreen (アプリとファイル)", pt: "SmartScreen (aplicativos e arquivos)", zh: "SmartScreen（应用和文件）", es: "SmartScreen (aplicaciones y archivos)", de: "SmartScreen (Apps & Dateien)", fr: "SmartScreen (applications et fichiers)", tr: "SmartScreen (uygulamalar ve dosyalar)", tw: "SmartScreen（應用程式與檔案）", ko: "SmartScreen(앱 및 파일)").into(), smartscreen_on, Op::SmartScreen),
        Row::Switch(t!("Блокировка нежелательных приложений (PUA)", "Block potentially unwanted apps (PUA)", ja: "望ましくない可能性のあるアプリ (PUA)", pt: "Bloquear apps potencialmente indesejados (PUA)", zh: "阻止潜在不需要的应用 (PUA)", es: "Bloquear apps no deseadas (PUA)", de: "Unerwünschte Apps blockieren (PUA)", fr: "Bloquer les applications indésirables (PUA)", tr: "İstenmeyebilecek uygulamaları engelle (PUA)", tw: "封鎖潛在不需要的應用程式 (PUA)", ko: "사용자 동의 없이 설치되는 앱 차단(PUA)").into(), pua_on, Op::Pua),
        Row::Switch("SmartScreen (Microsoft Edge)".into(), edge_smartscreen_on, Op::EdgeSmartScreen),
        Row::Switch("SmartScreen PUA (Microsoft Edge)".into(), edge_pua_on, Op::EdgePua),
        Row::Item(t!("Интеллектуальное управление приложениями…", "Smart App Control…", ja: "スマート アプリ コントロール…", pt: "Controle Inteligente de Aplicativos…", zh: "智能应用控制…", es: "Control inteligente de aplicaciones…", de: "Intelligente App-Steuerung …", fr: "Contrôle intelligent des applications…", tr: "Akıllı Uygulama Denetimi…", tw: "智慧應用程式控制…", ko: "스마트 앱 제어…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://smartapp/")),
        Row::Item(t!("Защита от эксплойтов…", "Exploit protection…", ja: "エクスプロイト保護…", pt: "Proteção contra explorações…", zh: "漏洞利用防护…", es: "Protección contra vulnerabilidades…", de: "Exploit-Schutz …", fr: "Protection contre les exploits…", tr: "Açık koruması…", tw: "弱點防護…", ko: "악용 방지…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://exploitprotection/")),
        Row::Item(t!("Репутация и браузер…", "App & browser control…", ja: "アプリとブラウザー コントロール…", pt: "Controle de apps e navegador…", zh: "应用和浏览器控制…", es: "Control de apps y navegador…", de: "App- & Browsersteuerung …", fr: "Contrôle des applications et du navigateur…", tr: "Uygulama ve tarayıcı denetimi…", tw: "應用程式與瀏覽器控制…", ko: "앱 및 브라우저 컨트롤…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://appbrowser/")),

        Row::Header(t!("Защита от программ-вымогателей и исключения", "Ransomware & exclusions", ja: "ランサムウェア対策と除外", pt: "Ransomware e exclusões", zh: "勒索软件防护和排除项", es: "Ransomware y exclusiones", de: "Ransomware & Ausschlüsse", fr: "Rançongiciels et exclusions", tr: "Fidye yazılımı ve dışlamalar", tw: "勒索軟體與排除項目", ko: "랜섬웨어 및 제외").into()),
        Row::Switch(t!("Контролируемый доступ к папкам", "Controlled folder access", ja: "コントロールされたフォルダー アクセス", pt: "Acesso controlado a pastas", zh: "受控文件夹访问", es: "Acceso controlado a carpetas", de: "Überwachter Ordnerzugriff", fr: "Accès contrôlé aux dossiers", tr: "Denetimli klasör erişimi", tw: "受控資料夾存取", ko: "제어된 폴더 액세스").into(), cfa_on, Op::Cfa),
        Row::Item(t!("Добавить папку в исключения…", "Add folder exclusion…", ja: "除外フォルダーを追加…", pt: "Adicionar pasta às exclusões…", zh: "添加文件夹排除项…", es: "Añadir carpeta a exclusiones…", de: "Ordnerausschluss hinzufügen …", fr: "Ajouter une exclusion de dossier…", tr: "Klasör dışlaması ekle…", tw: "新增資料夾排除項目…", ko: "폴더 제외 추가…").into(), String::new(), Cmd::AddExclusion),
    ];
    if let Some(list) = &def.exclusions {
        for p in list.iter().take(12) {
            rows.push(Row::Item(p.clone(), t!("удалить", "remove", ja: "削除", pt: "remover", zh: "移除", es: "quitar", de: "entfernen", fr: "supprimer", tr: "kaldır", tw: "移除", ko: "제거").into(), Cmd::RemoveExclusion(p.clone())));
        }
    }
    rows.extend([
        Row::Item(t!("Управление исключениями…", "Manage exclusions…", ja: "除外の管理…", pt: "Gerenciar exclusões…", zh: "管理排除项…", es: "Administrar exclusiones…", de: "Ausschlüsse verwalten …", fr: "Gérer les exclusions…", tr: "Dışlamaları yönet…", tw: "管理排除項目…", ko: "제외 관리…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://exclusions/")),
        Row::Item(t!("Защита от вымогателей…", "Ransomware protection…", ja: "ランサムウェアの防止…", pt: "Proteção contra ransomware…", zh: "勒索软件防护…", es: "Protección contra ransomware…", de: "Ransomware-Schutz …", fr: "Protection contre les rançongiciels…", tr: "Fidye yazılımı koruması…", tw: "勒索軟體防護…", ko: "랜섬웨어 방지…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://ransomwareprotection/")),

        Row::Header(t!("Безопасность устройства", "Device security", ja: "デバイス セキュリティ", pt: "Segurança do dispositivo", zh: "设备安全性", es: "Seguridad del dispositivo", de: "Gerätesicherheit", fr: "Sécurité de l’appareil", tr: "Cihaz güvenliği", tw: "裝置安全性", ko: "장치 보안").into()),
        Row::Switch(t!("Целостность памяти (нужна перезагрузка)", "Memory integrity (restart required)", ja: "メモリ整合性 (要再起動)", pt: "Integridade da memória (requer reinício)", zh: "内存完整性（需要重启）", es: "Integridad de memoria (requiere reinicio)", de: "Speicherintegrität (Neustart erforderlich)", fr: "Intégrité de la mémoire (redémarrage requis)", tr: "Bellek bütünlüğü (yeniden başlatma gerekir)", tw: "記憶體完整性（需要重新啟動）", ko: "메모리 무결성(다시 시작 필요)").into(), hvci_on, Op::MemoryIntegrity),
        Row::Info(t!("Защита LSA", "LSA protection", ja: "LSA 保護", pt: "Proteção LSA", zh: "LSA 保护", es: "Protección LSA", de: "LSA-Schutz", fr: "Protection LSA", tr: "LSA koruması", tw: "LSA 保護", ko: "LSA 보호").into(), on(lsa)),
        Row::Info(t!("Безопасная загрузка", "Secure Boot", ja: "セキュア ブート", pt: "Inicialização segura", zh: "安全启动", es: "Arranque seguro", de: "Sicherer Start", fr: "Démarrage sécurisé", tr: "Güvenli Önyükleme", tw: "安全開機", ko: "보안 부팅").into(), on(hklm(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled") == Some(1))),
        Row::Info("TPM".into(), tpm().map_or_else(|| t!("нет", "none", ja: "なし", pt: "ausente", zh: "无", es: "no hay", de: "keins", fr: "absent", tr: "yok", tw: "無", ko: "없음").into(), String::from)),
        Row::Item(t!("Изоляция ядра и безопасность устройства…", "Core isolation & device security…", ja: "コア分離とデバイス セキュリティ…", pt: "Isolamento de núcleo e segurança…", zh: "内核隔离与设备安全…", es: "Aislamiento del núcleo y seguridad…", de: "Kernisolierung & Gerätesicherheit …", fr: "Isolation du noyau et sécurité…", tr: "Çekirdek yalıtımı ve cihaz güvenliği…", tw: "核心隔離與裝置安全性…", ko: "코어 격리 및 장치 보안…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://coreisolation/")),

        Row::Header(t!("Ещё в Безопасности Windows", "More in Windows Security", ja: "Windows セキュリティのその他の項目", pt: "Mais no Segurança do Windows", zh: "Windows 安全中心更多选项", es: "Más en Seguridad de Windows", de: "Mehr in Windows-Sicherheit", fr: "Plus dans Sécurité Windows", tr: "Windows Güvenliği'nde diğerleri", tw: "Windows 安全性中的更多選項", ko: "Windows 보안의 추가 항목").into()),
        Row::Item(t!("Открыть Безопасность Windows…", "Open Windows Security…", ja: "Windows セキュリティを開く…", pt: "Abrir Segurança do Windows…", zh: "打开 Windows 安全中心…", es: "Abrir Seguridad de Windows…", de: "Windows-Sicherheit öffnen …", fr: "Ouvrir Sécurité Windows…", tr: "Windows Güvenliği'ni aç…", tw: "開啟 Windows 安全性…", ko: "Windows 보안 열기…").into(), String::new(), Cmd::DefenderUri("windowsdefender://")),
        Row::Item(t!("Защита учётных записей…", "Account protection…", ja: "アカウントの保護…", pt: "Proteção de conta…", zh: "帐户保护…", es: "Protección de cuentas…", de: "Kontoschutz …", fr: "Protection du compte…", tr: "Hesap koruması…", tw: "帳戶保護…", ko: "계정 보호…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://account/")),
        Row::Item(t!("Производительность и работоспособность…", "Device performance & health…", ja: "デバイスのパフォーマンスと正常性…", pt: "Desempenho e integridade…", zh: "设备性能和运行状况…", es: "Rendimiento y estado del dispositivo…", de: "Geräteleistung & -integrität …", fr: "Performances et intégrité…", tr: "Cihaz performansı ve sağlığı…", tw: "裝置效能與健康情況…", ko: "장치 성능 및 상태…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://perfhealth/")),
        Row::Item(t!("Параметры семьи…", "Family options…", ja: "ファミリーのオプション…", pt: "Opções da família…", zh: "家庭选项…", es: "Opciones de familia…", de: "Familienoptionen …", fr: "Options de famille…", tr: "Aile seçenekleri…", tw: "家庭選項…", ko: "가족 옵션…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://family/")),
        Row::Item(t!("Журнал защиты…", "Protection history…", ja: "保護の履歴…", pt: "Histórico de proteção…", zh: "保护历史记录…", es: "Historial de protección…", de: "Schutzverlauf …", fr: "Historique de protection…", tr: "Koruma geçmişi…", tw: "保護歷程記錄…", ko: "보호 기록…").into(), open_win.into(), Cmd::DefenderUri("windowsdefender://history")),

        Row::Header(t!("Журнал угроз", "Threat history", ja: "脅威の履歴", pt: "Histórico de ameaças", zh: "威胁历史记录", es: "Historial de amenazas", de: "Bedrohungsverlauf", fr: "Historique des menaces", tr: "Tehdit geçmişi", tw: "威脅記錄", ko: "위협 기록").into()),
    ]);
    match &*THREATS.lock().unwrap() {
        Some(list) if list.is_empty() => rows.push(Row::Info(t!("Угроз не было", "No threats found", ja: "脅威はありません", pt: "Nenhuma ameaça", zh: "没有发现威胁", es: "Sin amenazas", de: "Keine Bedrohungen", fr: "Aucune menace", tr: "Tehdit yok", tw: "沒有發現威脅", ko: "위협 없음").into(), String::new())),
        Some(list) => {
            for t in list {
                let value = format!("{}  ·  {}", t.date, t.action);
                rows.push(if t.quarantined {
                    // the file name in the label: the second click is armed by label
                    let file = t.path.rsplit('\\').next().unwrap_or("");
                    Row::Item(format!("{}  ·  {file}", t.name), value, Cmd::Restore(t.path.clone()))
                } else {
                    Row::Info(t.name.clone(), value)
                });
                // the end of a long path says the most
                let skip = t.path.chars().count().saturating_sub(70);
                let tail: String = t.path.chars().skip(skip).collect();
                rows.push(Row::Info(String::new(), if skip > 0 { format!("…{tail}") } else { tail }));
            }
        }
        None => {
            read_threats();
            rows.push(Row::Info(t!("Читаю журнал…", "Reading the log…", ja: "ログを読み込み中…", pt: "Lendo o registro…", zh: "正在读取日志…", es: "Leyendo el registro…", de: "Protokoll wird gelesen …", fr: "Lecture du journal…", tr: "Günlük okunuyor…", tw: "正在讀取記錄…", ko: "로그를 읽는 중…").into(), String::new()));
        }
    }
    rows
}

/// Puts a quarantined file back. Defender allows that to an administrator only, so this asks through UAC.
pub(super) fn restore(path: String) {
    std::thread::spawn(move || {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{INFINITE, WaitForSingleObject},
            UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        };
        let exe = std::path::PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join(r"Windows Defender\MpCmdRun.exe");
        // a Windows path holds no quote, so quoting is all it needs
        let (verb, exe, args) = (wide("runas"), wide(&exe.to_string_lossy()), wide(&format!("-Restore -FilePath \"{path}\"")));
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
        note(if std::path::Path::new(&path).is_file() { t!("Файл восстановлен", "File restored", ja: "ファイルを復元しました", pt: "Arquivo restaurado", zh: "文件已还原", es: "Archivo restaurado", de: "Datei wiederhergestellt", fr: "Fichier restauré", tr: "Dosya geri yüklendi", tw: "檔案已還原", ko: "파일을 복원했습니다") } else { t!("Не восстановлено: отменено или файла уже нет в карантине", "Not restored: cancelled, or the file is no longer in quarantine", ja: "復元できませんでした: キャンセルされたか、検疫にありません", pt: "Não restaurado: cancelado ou o arquivo não está mais na quarentena", zh: "未还原：已取消，或文件已不在隔离区", es: "No restaurado: cancelado o el archivo ya no está en cuarentena", de: "Nicht wiederhergestellt: abgebrochen oder nicht mehr in Quarantäne", fr: "Non restauré : annulé ou fichier absent de la quarantaine", tr: "Geri yüklenmedi: iptal edildi veya dosya artık karantinada değil", tw: "未還原：已取消，或檔案已不在隔離區", ko: "복원하지 못했습니다: 취소했거나 격리 저장소에 없습니다") }.into());
    });
}

/// Runs MpCmdRun in the background, one at a time, and says in the bottom bar how it ended.
pub(super) fn defender(args: Vec<String>) {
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
            (true, "-Scan") => t!("Готово: угроз не найдено", "Done: no threats found", ja: "完了: 脅威は見つかりませんでした", pt: "Concluído: nenhuma ameaça encontrada", zh: "完成：未发现威胁", es: "Listo: no se encontraron amenazas", de: "Fertig: keine Bedrohungen gefunden", fr: "Terminé : aucune menace détectée", tr: "Tamamlandı: tehdit bulunamadı", tw: "完成：未發現威脅", ko: "완료: 위협이 없습니다"),
            (true, _) => t!("Вирусные базы обновлены", "Virus definitions updated", ja: "ウイルス定義を更新しました", pt: "Definições de vírus atualizadas", zh: "病毒定义已更新", es: "Definiciones de virus actualizadas", de: "Virendefinitionen aktualisiert", fr: "Définitions de virus à jour", tr: "Virüs tanımları güncellendi", tw: "病毒定義已更新", ko: "바이러스 정의를 업데이트했습니다"),
            (false, _) => t!("Не получилось или найдены угрозы: откройте окно защиты", "Failed or threats found: open the protection window", ja: "失敗したか脅威が見つかりました: 保護の画面を開いてください", pt: "Falhou ou há ameaças: abra a janela de proteção", zh: "失败或发现威胁：请打开保护窗口", es: "Error o amenazas: abre la ventana de protección", de: "Fehlgeschlagen oder Bedrohungen gefunden: Schutzfenster öffnen", fr: "Échec ou menaces détectées : ouvrez la fenêtre de protection", tr: "Başarısız ya da tehdit bulundu: koruma penceresini açın", tw: "失敗或發現威脅：請開啟保護視窗", ko: "실패했거나 위협이 있습니다: 보호 창을 여세요"),
        }
        .into());
    });
    ping();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_row_per_detection_with_its_latest_action() {
        let event = |id: &str, action: &str| format!("<Event xmlns='x'><EventData><Data Name='Detection ID'>{id}</Data><Data Name='Detection Time'>2026-12-10T13:31:22Z</Data><Data Name='Threat Name'>Trojan:A&amp;B</Data><Data Name='Path'>file:_C:\\x.dll</Data><Data Name='Action Name'>{action}</Data><Data Name='Action ID'>2</Data></EventData></Event>");
        let got = parse(&(event("1", "Quarantine") + &event("1", "Not Applicable") + &event("2", "Remove")));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Threat { name: "Trojan:A&B".into(), date: "2026-12-10".into(), action: "Quarantine".into(), quarantined: true, path: r"C:\x.dll".into() });
        assert!(parse("").is_empty());
    }

    #[test]
    fn parse_op_accepts_only_allowlisted_ops_and_ranges() {
        let s = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_op(&s(&["fw", "1", "1"])), Some(SecOp::Firewall { profile: 1, on: true }));
        assert_eq!(parse_op(&s(&["fw", "2", "0"])), Some(SecOp::Firewall { profile: 2, on: false }));
        assert_eq!(parse_op(&s(&["fw", "4", "1"])), Some(SecOp::Firewall { profile: 4, on: true }));
        assert_eq!(parse_op(&s(&["fw", "3", "1"])), None);
        assert_eq!(parse_op(&s(&["smartscreen", "0"])), Some(SecOp::SmartScreen(false)));
        assert_eq!(parse_op(&s(&["hvci", "1"])), Some(SecOp::MemoryIntegrity(true)));
        assert_eq!(parse_op(&s(&["mp-bool", "realtime", "1"])), Some(SecOp::MpBool { prop: "DisableRealtimeMonitoring", value: true }));
        assert_eq!(parse_op(&s(&["mp-bool", "unknown", "1"])), None);
        assert_eq!(parse_op(&s(&["mp-u8", "pua", "2"])), Some(SecOp::MpU8 { prop: "PUAProtection", value: 2 }));
        assert_eq!(parse_op(&s(&["mp-u8", "pua", "3"])), None);
        assert_eq!(parse_op(&s(&["mp-u8", "samples", "3"])), Some(SecOp::MpU8 { prop: "SubmitSamplesConsent", value: 3 }));
        assert_eq!(parse_op(&s(&["excl-add", r"C:\Dev Folder"])), Some(SecOp::AddExclusion(r"C:\Dev Folder".into())));
        assert_eq!(parse_op(&s(&["excl-add", ""])), None);
        assert_eq!(parse_op(&s(&["excl-rm", "bad\npath"])), None);
    }

    #[test]
    fn sec_op_round_trips_through_cli_args() {
        for op in [
            SecOp::Firewall { profile: 2, on: true },
            SecOp::SmartScreen(false),
            SecOp::MemoryIntegrity(true),
            SecOp::MpBool { prop: "DisableIOAVProtection", value: false },
            SecOp::MpU8 { prop: "EnableControlledFolderAccess", value: 1 },
            SecOp::AddExclusion(r"C:\My Projects\Build\".into()),
            SecOp::RemoveExclusion(r"C:\Temp".into()),
        ] {
            let encoded = encode_op(&op);
            assert_eq!(encoded[0], "--sec");
            assert_eq!(parse_op(&encoded[1..]), Some(op));
        }
    }

    #[test]
    fn quote_win_arg_handles_spaces_quotes_and_trailing_backslashes() {
        assert_eq!(quote_win_arg("fw"), "fw");
        assert_eq!(quote_win_arg(r"C:\Program Files\"), r#""C:\Program Files\\""#);
        assert_eq!(quote_win_arg(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn only_windowsdefender_uris_are_allowed() {
        assert!(is_defender_uri("windowsdefender://threatsettings/"));
        assert!(is_defender_uri("windowsdefender://"));
        assert!(!is_defender_uri("https://example.com"));
        assert!(!is_defender_uri("cmd.exe"));
    }
}
