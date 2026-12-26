//! Verify the session and keep the same registered task alive across a stale-bar restart.
use super::*;
use crate::proc::session_id;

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

fn verified_task(folder: &ITaskFolder, sid: &str) -> Result<Option<IRegisteredTask>> {
    let Some(task) = registered(folder)? else { return Ok(None) };
    let definition = unsafe { task.Definition()? };
    installed_principal(&definition, sid)?;
    Ok(runnable(&definition, unsafe { task.Enabled()? } == VARIANT_TRUE)?.then_some(task))
}

pub(crate) fn restart_stale(caller: Option<u32>, pids: &[u32]) -> std::result::Result<(), String> {
    let _writer = writer_lock()?;
    let failed = || text::failed().to_string();
    let target = target_session(caller, pids.iter().map(|&pid| session_id(pid))).ok_or_else(failed)?;
    let sid = account::session_sid(target).ok_or_else(failed)?;
    let exe = executable();
    if !exe.is_file() { return Err(exe.display().to_string()); }
    let folder = root()?;
    let task = verified_task(&folder, &sid).map_err(|e| format!("topbar: {e}"))?;
    // A deployment has no desktop token for the Run-only fallback.
    let interactive = caller == Some(target);
    if task.is_none() && !interactive { return Err(failed()); }
    for &pid in pids { stop_and_wait(pid, &exe, Some(target))?; }
    if let Some(task) = task {
        // Scheduler can still be processing the exit of an IgnoreNew task.
        for _ in 0..2 {
            let run = unsafe { task.RunEx(&VARIANT::default(), TASK_RUN_USE_SESSION_ID.0, target as i32, &BSTR::new()) };
            if run.is_ok() && wait_for_bar(target) { return Ok(()); }
        }
    }
    if interactive && crate::launch::program(&exe.to_string_lossy()) && wait_for_bar(target) { Ok(()) } else { Err(failed()) }
}

#[cfg(test)]
mod tests {
    use super::*;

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
