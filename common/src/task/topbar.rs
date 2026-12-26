//! The installed logon task is the sole store of Topbar's run level.
use super::{account, root};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::{TaskScheduler::*, Variant::VARIANT};
use windows::core::{BSTR, Interface, Result};

mod text;
pub use text::{heading, label, timing, warning};
mod settings;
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

// Only GetTask may report absence. A failure reading a found definition is always an error.
fn install_choice(task: Result<Option<bool>>) -> Result<bool> {
    task.map(|v| v.unwrap_or(true))
}

pub fn install_level() -> std::result::Result<bool, String> {
    let folder = root()?;
    let task = unsafe {
        match folder.GetTask(&BSTR::from("topbar")) {
            Ok(task) => task.Definition().and_then(|d| d.Principal()).and_then(|p| level(&p)).map(Some),
            Err(e) if matches!(e.code().0 as u32, 0x80070002 | 0x80070003) => Ok(None),
            Err(e) => Err(e),
        }
    };
    install_choice(task).map_err(|e| e.to_string())
}

fn executable() -> std::path::PathBuf {
    std::path::PathBuf::from(crate::launch::program_files_dir()).join(r"topbar\topbar.exe")
}

fn matches_task(sid: &str, user: &str, logon: TASK_LOGON_TYPE, count: i32, path: &str, args: &str, cwd: &str) -> bool {
    logon == TASK_LOGON_INTERACTIVE_TOKEN && count == 1 && args.is_empty() && cwd.is_empty()
        && executable().to_str().is_some_and(|p| path.eq_ignore_ascii_case(p))
        && !sid.is_empty() && !user.is_empty() && !user.contains('\0')
        && (user == sid || (!user.starts_with("S-") && account::name_sid(user).as_deref() == Some(sid)))
}

// Read and change the same definition. Never register a task supplied by the calling process.
fn checked(folder: &ITaskFolder, change: Option<bool>) -> Result<bool> {
    use windows_sys::Win32::System::RemoteDesktop::WTS_CURRENT_SESSION;
    let sid = account::session_sid(WTS_CURRENT_SESSION).ok_or(E_INVALIDARG)?;
    if !executable().is_file() || crate::policy::taskbar_locked(&format!(r"HKU\{sid}")) {
        return Err(E_INVALIDARG.into());
    }
    unsafe {
        let name = BSTR::from("topbar");
        let definition = folder.GetTask(&name)?.Definition()?;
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
        if !matches_task(&sid, &user.to_string(), logon, count, &path.to_string(), &args.to_string(), &cwd.to_string()) {
            return Err(E_INVALIDARG.into());
        }
        let current = level(&principal)?;
        let Some(on) = change.filter(|&on| on != current) else { return Ok(current) };
        principal.SetRunLevel(if on { TASK_RUNLEVEL_HIGHEST } else { TASK_RUNLEVEL_LUA })?;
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
    fn only_a_missing_task_defaults_to_highest() {
        assert!(install_choice(Ok(None)).unwrap());
        for on in [false, true] {
            assert_eq!(install_choice(Ok(Some(on))).unwrap(), on);
        }
        assert!(install_choice(Err(E_INVALIDARG.into())).is_err());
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
    fn only_the_users_single_plain_topbar_action_matches() {
        let sid = "S-1-5-21-1-2-3-1000";
        let token = TASK_LOGON_INTERACTIVE_TOKEN;
        let exe = executable();
        let path = exe.to_str().unwrap();
        assert!(matches_task(sid, sid, token, 1, &path.to_uppercase(), "", ""));
        assert!(!matches_task(sid, "S-1-5-18", token, 1, path, "", ""));
        assert!(!matches_task(sid, sid, TASK_LOGON_PASSWORD, 1, path, "", ""));
        assert!(!matches_task(sid, sid, token, 2, path, "", ""));
        assert!(!matches_task(sid, sid, token, 1, r"C:\temp\topbar.exe", "", ""));
        assert!(!matches_task(sid, sid, token, 1, path, "--restore", ""));
        assert!(!matches_task(sid, sid, token, 1, path, "", r"C:\temp"));
    }
}
