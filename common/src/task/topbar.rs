//! The installed logon task is the sole store of Topbar's run level.
use super::{account, root};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::{TaskScheduler::*, Variant::VARIANT};
use windows::core::{BSTR, Interface, Result};

mod text;
pub use text::{heading, label, search_text, timing, warning};
mod settings;
pub use settings::*;

fn level(principal: &IPrincipal) -> Result<bool> {
    let mut level = TASK_RUNLEVEL_TYPE::default();
    unsafe { principal.RunLevel(&mut level)? };
    Ok(level == TASK_RUNLEVEL_HIGHEST)
}

/// The run level of the installed task, for an update to keep; None without a readable task.
pub fn highest() -> Option<bool> {
    let folder = root().ok()?;
    unsafe { level(&folder.GetTask(&BSTR::from("topbar")).ok()?.Definition().ok()?.Principal().ok()?).ok() }
}

fn executable() -> std::path::PathBuf {
    std::path::PathBuf::from(crate::launch::program_files_dir()).join(r"topbar\topbar.exe")
}

// Raising a task's level elevates whatever it runs, and anyone may create a plain task named topbar: ours only.
fn ours(actions: i32, path: &str, args: &str, cwd: &str) -> bool {
    actions == 1 && args.is_empty() && cwd.is_empty() && executable().to_str().is_some_and(|p| path.eq_ignore_ascii_case(p))
}

// The signed-in user's hive: the elevated command may run as another administrator.
fn taskbar_locked() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::WTS_CURRENT_SESSION;
    let hive = account::session_sid(WTS_CURRENT_SESSION).map_or("HKCU".into(), |sid| format!(r"HKU\{sid}"));
    crate::reg::get_dword(&format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer"), "NoSetTaskbar").is_some_and(|v| v != 0)
}

// Read and change the same definition. Never register a task supplied by the calling process.
fn checked(folder: &ITaskFolder, change: Option<bool>) -> Result<bool> {
    if taskbar_locked() {
        return Err(E_INVALIDARG.into());
    }
    unsafe {
        let name = BSTR::from("topbar");
        let definition = folder.GetTask(&name)?.Definition()?;
        let actions = definition.Actions()?;
        let mut count = 0;
        actions.Count(&mut count)?;
        let action: IExecAction = actions.get_Item(1)?.cast()?;
        let (mut path, mut args, mut cwd) = (BSTR::new(), BSTR::new(), BSTR::new());
        action.Path(&mut path)?;
        action.Arguments(&mut args)?;
        action.WorkingDirectory(&mut cwd)?;
        if !ours(count, &path.to_string(), &args.to_string(), &cwd.to_string()) {
            return Err(E_INVALIDARG.into());
        }
        let principal = definition.Principal()?;
        let current = level(&principal)?;
        let Some(on) = change.filter(|&on| on != current) else { return Ok(current) };
        principal.SetRunLevel(if on { TASK_RUNLEVEL_HIGHEST } else { TASK_RUNLEVEL_LUA })?;
        let flags = TASK_UPDATE.0 | TASK_IGNORE_REGISTRATION_TRIGGERS.0 | TASK_DONT_ADD_PRINCIPAL_ACE.0;
        let empty = VARIANT::default();
        let updated = folder.RegisterTaskDefinition(&name, &definition, flags, &empty, &empty, TASK_LOGON_INTERACTIVE_TOKEN, &empty)?;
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
    if root().ok().and_then(|f| checked(&f, Some(on)).ok()) == Some(on) { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn only_a_single_plain_topbar_action_is_changed() {
        let exe = executable();
        let path = exe.to_str().unwrap();
        assert!(ours(1, &path.to_uppercase(), "", ""));
        assert!(!ours(2, path, "", ""));
        assert!(!ours(1, r"C:\temp\topbar.exe", "", ""));
        assert!(!ours(1, path, "--restore", ""));
        assert!(!ours(1, path, "", r"C:\temp"));
    }
}
