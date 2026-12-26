//! Verify the session and keep the same registered task alive across a stale-bar restart.
use super::*;
use crate::proc::session_id;
use std::path::{Path, PathBuf};

fn target_session(caller: Option<u32>, mut sessions: impl Iterator<Item = Option<u32>>) -> Option<u32> {
    let id = sessions.next()??;
    (id != 0 && id <= i32::MAX as u32 && (caller == Some(0) || caller == Some(id))
        && sessions.all(|s| s == Some(id))).then_some(id)
}

pub(super) fn runnable(definition: &ITaskDefinition, enabled: bool) -> Result<bool> {
    let mut demand = VARIANT_FALSE;
    unsafe { definition.Settings()?.AllowDemandStart(&mut demand)?; }
    Ok(enabled && demand == VARIANT_TRUE)
}

fn verified_task(folder: &ITaskFolder, sid: &str, name: &str, exe: &Path, interactive: bool) -> Result<Option<IRegisteredTask>> {
    let Some(task) = registered(folder, name)? else { return Ok(None) };
    let definition = unsafe { task.Definition()? };
    plain_principal(&definition, sid, exe)?;
    if !interactive && !unrestricted(&definition)? { return Err(E_INVALIDARG.into()); }
    Ok(runnable(&definition, unsafe { task.Enabled()? } == VARIANT_TRUE)?.then_some(task))
}

fn retry(mut attempt: impl FnMut() -> bool) -> bool {
    attempt() || attempt()
}

// IgnoreNew can still be draining an earlier instance after the process exited.
fn launch(task: &IRegisteredTask, sid: &str, target: u32, path: &Path) -> bool {
    retry(|| {
        if account::session_sid(target).as_deref() != Some(sid) { return false }
        let run = unsafe { task.RunEx(&VARIANT::default(), TASK_RUN_USE_SESSION_ID.0, target as i32, &BSTR::new()) };
        run.is_ok() && process::wait_for_image(path, target)
    })
}

/// Only a running bar with an unrestricted logon trigger can replace the Run entry.
pub fn run_installed_bar(sid: &str, session: u32) -> std::result::Result<bool, String> {
    let folder = root()?;
    let path = executable();
    let task = verified_task(&folder, sid, "topbar", &path, true).map_err(|e| format!("topbar: {e}"))?
        .ok_or_else(|| text::failed().to_string())?;
    let automatic = check_before_run(&task, sid).map_err(|e| format!("topbar: {e}"))?;
    if launch(&task, sid, session, &path) { Ok(automatic) } else { Err(text::failed().into()) }
}

fn run_entry(sid: &str, name: &str, path: &Path) -> bool {
    let key = format!(r"HKU\{sid}\Software\Microsoft\Windows\CurrentVersion\Run");
    crate::reg::get_text(&key, name).is_some_and(|entry| matches_run(&entry, path))
}

fn matches_run(entry: &str, path: &Path) -> bool {
    entry.eq_ignore_ascii_case(&format!("\"{}\"", path.display()))
}

pub(crate) fn restart_stale(caller: Option<u32>, groups: &[(&PathBuf, Vec<u32>)]) -> std::result::Result<(), String> {
    let _writer = writer_lock()?;
    let failed = || text::failed().to_string();
    let sessions = groups.iter().flat_map(|(_, pids)| pids.iter().map(|&pid| session_id(pid)));
    let target = target_session(caller, sessions).ok_or_else(failed)?;
    let sid = account::session_sid(target).ok_or_else(failed)?;
    let folder = root();
    let interactive = caller == Some(target);
    let mut plan = Vec::new();
    // Validate the whole group before stopping any process. Session zero has no direct-launch fallback.
    for &(path, ref pids) in groups {
        if !path.is_file() { return Err(path.display().to_string()); }
        let task = match path.file_stem().and_then(|s| s.to_str()) {
            Some(name @ ("topbar" | "reshell")) => match &folder {
                Ok(f) => verified_task(f, &sid, name, path, interactive).map_err(|e| format!("{name}: {e}"))?,
                Err(_) if interactive && run_entry(&sid, name, path) => None,
                Err(e) => return Err(e.clone()),
            },
            _ => None,
        };
        let close_only = path.ends_with("oxid-settings.exe");
        if task.is_none() && !interactive && !close_only { return Err(failed()); }
        plan.push((path, pids, task, close_only));
    }
    for (path, pids, task, close_only) in plan {
        for &pid in pids { stop_and_wait(pid, path, target)?; }
        if close_only || task.is_some_and(|t| launch(&t, &sid, target, path)) { continue; }
        if !interactive || !crate::launch::program(&path.to_string_lossy())
            || (!path.ends_with("rusty-lyrics.exe") && !process::wait_for_image(path, target)) {
            return Err(path.display().to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_scheduler_requires_the_exact_run_entry() {
        let path = Path::new(r"C:\Program Files\topbar\topbar.exe");
        assert!(matches_run(r#""C:\Program Files\topbar\TOPBAR.EXE""#, path));
        assert!(!matches_run(r#""C:\Program Files\topbar\topbar.exe" --restore"#, path));
        assert!(!matches_run(r#""C:\other\topbar.exe""#, path));
    }

    #[test]
    fn ignore_new_gets_one_retry() {
        let mut n = 0;
        assert!(retry(|| { n += 1; n == 2 }));
        assert_eq!(n, 2);
        n = 0;
        assert!(retry(|| { n += 1; true }));
        assert_eq!(n, 1);
        assert!(!retry(|| false));
    }

    #[test]
    fn a_single_relaunch_can_replace_only_one_verified_desktop() {
        let target = |caller, ids: &[Option<u32>]| target_session(caller, ids.iter().copied());
        assert_eq!(target(Some(0), &[Some(3), Some(3)]), Some(3));
        assert_eq!(target(Some(3), &[Some(3)]), Some(3));
        assert_eq!(target(Some(0), &[Some(3), Some(4)]), None);
        assert_eq!(target(Some(4), &[Some(3)]), None);
        assert_eq!(target(Some(0), &[None]), None);
        assert_eq!(target(Some(0), &[Some(0)]), None);
        assert_eq!(target(None, &[Some(3)]), None);
    }
}
