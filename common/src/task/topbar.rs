//! The installed logon task is the sole store of Topbar's run level.
use super::{account, root};
use crate::reg::valid_sid;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::{E_INVALIDARG, VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::{TaskScheduler::*, Variant::VARIANT};
use windows::core::{BSTR, Interface, Result};

mod text;
pub use text::{heading, label, search_text, timing, warning};
mod settings;
mod process;
pub use process::{mark_ready, stop_and_wait, wait_for_bar};
mod restart;
pub(crate) use restart::restart_stale;
pub use restart::run_installed_bar;
pub use settings::*;

fn lock(name: windows_sys::core::PCWSTR) -> Option<OwnedHandle> {
    use windows_sys::Win32::{Foundation::{ERROR_ALREADY_EXISTS, GetLastError}, System::Threading::CreateMutexW};
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name) };
    if handle.is_null() { return None }
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    (!exists).then_some(handle)
}

/// Hold across the installer's read and registration so a concurrent switch cannot be lost.
pub fn writer_lock() -> std::result::Result<OwnedHandle, String> {
    lock(windows_sys::w!(r"Global\WinRust.TopbarTask")).ok_or_else(|| text::failed().into())
}

fn level(principal: &IPrincipal) -> Result<bool> {
    let mut level = TASK_RUNLEVEL_TYPE::default();
    unsafe { principal.RunLevel(&mut level)? };
    match level {
        TASK_RUNLEVEL_HIGHEST => Ok(true),
        TASK_RUNLEVEL_LUA => Ok(false),
        _ => Err(E_INVALIDARG.into()),
    }
}

/// Only GetTask can report absence. A task we cannot verify must be left alone.
fn registered(folder: &ITaskFolder, name: &str) -> Result<Option<IRegisteredTask>> {
    match unsafe { folder.GetTask(&BSTR::from(name)) } {
        Ok(task) => Ok(Some(task)),
        Err(e) if matches!(e.code().0 as u32, 0x80070002 | 0x80070003) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn existing_level(folder: &ITaskFolder, sid: &str) -> Result<Option<bool>> {
    let Some(task) = registered(folder, "topbar")? else { return Ok(None) };
    let definition = unsafe { task.Definition()? };
    let (principal, _) = installed_principal(&definition, sid)?;
    level(&principal).map(Some)
}

fn executable() -> std::path::PathBuf {
    std::path::PathBuf::from(crate::launch::program_files_dir()).join(r"topbar\topbar.exe")
}

fn matches_task(sid: &str, user: &str, logon: TASK_LOGON_TYPE, count: i32, (path, expected): (&str, &str), args: &str, cwd: &str) -> bool {
    logon == TASK_LOGON_INTERACTIVE_TOKEN && count == 1 && args.is_empty() && cwd.is_empty()
        && !path.is_empty() && path.eq_ignore_ascii_case(expected)
        && matches_user(sid, user)
}

fn matches_user(sid: &str, user: &str) -> bool {
    !user.is_empty() && !user.contains('\0')
        && !sid.is_empty() && (user == sid || (!valid_sid(user) && account::name_sid(user).as_deref() == Some(sid)))
}

fn current_sid() -> Result<String> {
    use windows_sys::Win32::System::RemoteDesktop::WTS_CURRENT_SESSION;
    account::session_sid(WTS_CURRENT_SESSION).ok_or_else(|| E_INVALIDARG.into())
}

// UserId can be a bare name that also names the computer. The definition retains the principal's SID.
fn principal_sid(xml: &str) -> Option<String> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xml);
    for tag in [b"Task".as_slice(), b"Principals", b"Principal", b"UserId"] {
        loop {
            match reader.read_event().ok()? {
                Event::Start(e) if e.name().as_ref() == tag => {
                    if tag == b"UserId" {
                        let id = reader.read_text(e.name()).ok()?.decode().ok()?.into_owned();
                        return valid_sid(&id).then_some(id);
                    }
                    break;
                }
                Event::Start(e) => { reader.read_to_end(e.name()).ok()?; }
                Event::End(_) | Event::Eof => return None,
                _ => {}
            }
        }
    }
    None
}

/// The principal of a definition, only when it is the plain logon task the installer registers for `sid`.
fn installed_principal(definition: &ITaskDefinition, sid: &str) -> Result<(IPrincipal, TASK_LOGON_TYPE)> {
    plain_principal(definition, sid, &executable())
}

fn plain_principal(definition: &ITaskDefinition, sid: &str, exe: &std::path::Path) -> Result<(IPrincipal, TASK_LOGON_TYPE)> {
    unsafe {
        let principal = definition.Principal()?;
        let mut user = BSTR::new();
        let mut logon = TASK_LOGON_TYPE::default();
        principal.UserId(&mut user)?;
        principal.LogonType(&mut logon)?;
        let actions = definition.Actions()?;
        let mut count = 0;
        actions.Count(&mut count)?;
        let action: IExecAction = actions.get_Item(1)?.cast()?;
        let (mut path, mut args, mut cwd) = (BSTR::new(), BSTR::new(), BSTR::new());
        action.Path(&mut path)?;
        action.Arguments(&mut args)?;
        action.WorkingDirectory(&mut cwd)?;
        let mut user = user.to_string();
        if user.is_empty() || user.contains('\0') { return Err(E_INVALIDARG.into()); }
        if !valid_sid(&user) && !user.contains('\\') {
            let mut xml = BSTR::new();
            definition.XmlText(&mut xml)?;
            if let Some(id) = principal_sid(&xml.to_string()) { user = id; }
        }
        let principal_id = if valid_sid(&user) { user } else { account::name_sid(&user).ok_or(E_INVALIDARG)? };
        if !matches_task(sid, &principal_id, logon, count, (&path.to_string(), &exe.to_string_lossy()), &args.to_string(), &cwd.to_string()) {
            return Err(E_INVALIDARG.into());
        }
        let triggers = definition.Triggers()?;
        triggers.Count(&mut count)?;
        if count != 1 { return Err(E_INVALIDARG.into()); }
        let trigger: ILogonTrigger = triggers.get_Item(1)?.cast()?;
        let mut target = BSTR::new();
        trigger.UserId(&mut target)?;
        // Even in session zero the trigger must belong to the task principal.
        if !matches_user(&principal_id, &target.to_string()) { return Err(E_INVALIDARG.into()); }
        Ok((principal, logon))
    }
}

// A bounded trigger can be expired or not yet active. Keep any working Run fallback.
fn logon_enabled(definition: &ITaskDefinition, enabled: bool) -> Result<bool> {
    let (mut active, mut start, mut end) = (VARIANT_FALSE, BSTR::new(), BSTR::new());
    unsafe {
        let trigger = definition.Triggers()?.get_Item(1)?;
        trigger.Enabled(&mut active)?;
        trigger.StartBoundary(&mut start)?;
        trigger.EndBoundary(&mut end)?;
    }
    Ok(enabled && active == VARIANT_TRUE && start.is_empty() && end.is_empty())
}

// A manual start on AC cannot prove that the task will start at sign-in on battery.
fn replaces_run(definition: &ITaskDefinition, enabled: bool) -> Result<bool> {
    if !logon_enabled(definition, enabled)? { return Ok(false); }
    unrestricted(definition)
}

fn unrestricted(definition: &ITaskDefinition) -> Result<bool> {
    let mut restricted = [VARIANT_FALSE; 4];
    unsafe {
        let settings = definition.Settings()?;
        settings.DisallowStartIfOnBatteries(&mut restricted[0])?;
        settings.StopIfGoingOnBatteries(&mut restricted[1])?;
        settings.RunOnlyIfIdle(&mut restricted[2])?;
        settings.RunOnlyIfNetworkAvailable(&mut restricted[3])?;
    }
    Ok(restricted == [VARIANT_FALSE; 4])
}

/// A restart runs the task only if it starts the bar.
pub(super) fn check_before_run(task: &IRegisteredTask, sid: &str) -> Result<bool> {
    let definition = unsafe { task.Definition()? };
    installed_principal(&definition, sid)?;
    replaces_run(&definition, unsafe { task.Enabled()? } == VARIANT_TRUE)
}

fn set_level(principal: &IPrincipal, on: bool) -> Result<()> {
    unsafe { principal.SetRunLevel(if on { TASK_RUNLEVEL_HIGHEST } else { TASK_RUNLEVEL_LUA }) }
}

// Read and change the same definition. Never register a task supplied by the calling process.
fn checked(folder: &ITaskFolder, change: Option<bool>) -> Result<bool> {
    let sid = current_sid()?;
    if !executable().is_file() || crate::policy::taskbar_locked(&format!(r"HKU\{sid}")) {
        return Err(E_INVALIDARG.into());
    }
    unsafe {
        let name = BSTR::from("topbar");
        let task = folder.GetTask(&name)?;
        let definition = task.Definition()?;
        let (principal, logon) = installed_principal(&definition, &sid)?;
        if !logon_enabled(&definition, task.Enabled()? == VARIANT_TRUE)? { return Err(E_INVALIDARG.into()); }
        let current = level(&principal)?;
        let Some(on) = change.filter(|&on| on != current) else { return Ok(current) };
        set_level(&principal, on)?;
        let flags = TASK_UPDATE.0 | TASK_IGNORE_REGISTRATION_TRIGGERS.0 | TASK_DONT_ADD_PRINCIPAL_ACE.0;
        let empty = VARIANT::default();
        let updated = folder.RegisterTaskDefinition(&name, &definition, flags, &empty, &empty, logon, &empty)?;
        level(&updated.Definition()?.Principal()?)
    }
}

fn requested(args: &[String]) -> Option<bool> {
    let [cmd, value] = args else { return None };
    match (cmd.as_str(), value.as_str()) {
        ("topbar-admin", "on") => Some(true),
        ("topbar-admin", "off") => Some(false),
        _ => None,
    }
}

pub fn command(args: &[String]) -> i32 {
    let Some(on) = requested(args) else { return 2 };
    let Ok(_writer) = writer_lock() else { return 1 };
    if root().ok().and_then(|f| checked(&f, Some(on)).ok()) == Some(on) { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_writers_cannot_lose_a_change() {
        let name = windows::core::HSTRING::from(format!(r"Local\WinRust.test.{}", std::process::id()));
        let first = lock(name.as_ptr()).unwrap();
        assert!(lock(name.as_ptr()).is_none());
        drop(first);
        assert!(lock(name.as_ptr()).is_some());
    }

    #[test]
    fn topbar_admin_accepts_only_the_two_exact_commands() {
        let parse = |line: &str| requested(&line.split(' ').map(String::from).collect::<Vec<_>>());
        assert_eq!(parse("topbar-admin on"), Some(true));
        assert_eq!(parse("topbar-admin off"), Some(false));
        for line in ["topbar-admin", "topbar-admin ON", "topbar-admin on --yes", "topbar-admin --lang en off", "--yes topbar-admin on", "other off"] {
            assert_eq!(parse(line), None);
        }
    }

    #[test]
    fn installation_and_restart_require_the_expected_owner_and_plain_action() {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
        let _folder = root().unwrap(); // keeps COM initialized
        let sid = "S-1-5-21-1-2-3-1000";
        unsafe {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).unwrap();
            let empty = VARIANT::default();
            service.Connect(&empty, &empty, &empty, &empty).unwrap();
            let definition = service.NewTask(0).unwrap(); // in memory only, never registered
            let principal = definition.Principal().unwrap();
            principal.SetUserId(&BSTR::from(sid)).unwrap();
            principal.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN).unwrap();
            let action: IExecAction = definition.Actions().unwrap().Create(TASK_ACTION_EXEC).unwrap().cast().unwrap();
            action.SetPath(&BSTR::from(executable().to_str().unwrap())).unwrap();
            assert!(installed_principal(&definition, sid).is_err()); // on demand only
            let trigger: ILogonTrigger = definition.Triggers().unwrap().Create(TASK_TRIGGER_LOGON).unwrap().cast().unwrap();
            trigger.SetUserId(&BSTR::from("S-1-5-18")).unwrap();
            assert!(installed_principal(&definition, sid).is_err());
            assert!(installed_principal(&definition, "").is_err());
            trigger.SetUserId(&BSTR::from(sid)).unwrap();
            trigger.SetEnabled(VARIANT_FALSE).unwrap();
            assert!(!logon_enabled(&definition, true).unwrap());
            trigger.SetEnabled(VARIANT_TRUE).unwrap();
            assert!(!logon_enabled(&definition, false).unwrap());
            assert!(logon_enabled(&definition, true).unwrap());
            let settings = definition.Settings().unwrap();
            settings.SetDisallowStartIfOnBatteries(VARIANT_TRUE).unwrap();
            assert!(!unrestricted(&definition).unwrap());
            assert!(!replaces_run(&definition, true).unwrap());
            settings.SetDisallowStartIfOnBatteries(VARIANT_FALSE).unwrap();
            settings.SetStopIfGoingOnBatteries(VARIANT_FALSE).unwrap();
            assert!(replaces_run(&definition, true).unwrap());
            for on in [true, false] {
                set_level(&principal, on).unwrap();
                let (read_back, _) = installed_principal(&definition, sid).unwrap();
                assert_eq!(level(&read_back).unwrap(), on);
            }
            assert!(installed_principal(&definition, sid).is_ok());
            definition.Settings().unwrap().SetAllowDemandStart(VARIANT_FALSE).unwrap();
            assert!(!restart::runnable(&definition, true).unwrap());
            definition.Settings().unwrap().SetAllowDemandStart(VARIANT_TRUE).unwrap();
            assert!(restart::runnable(&definition, true).unwrap());
            assert!(!restart::runnable(&definition, false).unwrap());
            trigger.SetEndBoundary(&BSTR::from("2001-01-01T00:00:00")).unwrap();
            assert!(!logon_enabled(&definition, true).unwrap());
            trigger.SetStartBoundary(&BSTR::from("2000-01-01T00:00:00")).unwrap();
            trigger.SetEndBoundary(&BSTR::new()).unwrap();
            assert!(!logon_enabled(&definition, true).unwrap());
            assert!(installed_principal(&definition, "S-1-5-18").is_err());
            action.SetPath(&BSTR::from(r"C:\other\topbar.exe")).unwrap();
            assert!(installed_principal(&definition, sid).is_err());
            action.SetPath(&BSTR::from(executable().to_str().unwrap())).unwrap();
            action.SetArguments(&BSTR::from("--restore")).unwrap();
            assert!(installed_principal(&definition, sid).is_err());
        }
    }

    #[test]
    fn bare_task_owner_uses_the_principal_sid_only() {
        let trigger = "<Triggers><LogonTrigger><UserId>S-1-5-18</UserId></LogonTrigger></Triggers>";
        let xml = format!("<Task>{trigger}<Principals><Principal id=\"Author\"><UserId>S-1-5-21-123</UserId></Principal></Principals></Task>");
        assert_eq!(principal_sid(&xml).as_deref(), Some("S-1-5-21-123"));
        for name in ["xpc", "S-Jane", r"S-PC\Jane"] {
            assert_eq!(principal_sid(&xml.replace("S-1-5-21-123", name)), None);
        }
        assert_eq!(principal_sid(&format!("<Task>{trigger}</Task>")), None);
    }

    #[test]
    fn only_the_users_single_plain_topbar_action_matches() {
        let sid = "S-1-5-21-1-2-3-1000";
        let token = TASK_LOGON_INTERACTIVE_TOKEN;
        let exe = executable();
        let path = exe.to_str().unwrap();
        assert!(matches_task(sid, sid, token, 1, (&path.to_uppercase(), path), "", ""));
        assert!(!matches_task(sid, "S-1-5-18", token, 1, (path, path), "", ""));
        assert!(!matches_task("", "S-1-5-18", token, 1, (path, path), "", ""));
        assert!(!matches_task(sid, "", token, 1, (path, path), "", ""));
        assert!(!matches_task(sid, sid, TASK_LOGON_PASSWORD, 1, (path, path), "", ""));
        assert!(!matches_task(sid, sid, token, 2, (path, path), "", ""));
        assert!(!matches_task(sid, sid, token, 1, (r"C:\temp\topbar.exe", path), "", ""));
        assert!(!matches_task(sid, sid, token, 1, (path, path), "--restore", ""));
        assert!(!matches_task(sid, sid, token, 1, (path, path), "", r"C:\temp"));
    }
}
