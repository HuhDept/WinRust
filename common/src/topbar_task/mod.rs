//! COM Task Scheduler query and launch for `\topbar` with RAII COM cleanup and single-session check/run.

mod policy;

pub use policy::{
    DisabledPolicy, LaunchAction, SCHED_E_ALREADY_RUNNING, SCHED_E_TASK_DISABLED, SkipReason,
    TOPBAR_PAUSE_KEY, TopbarTaskState, classify_task_hresult, classify_task_state, disabled_policy,
    launch_action, parse_task_level_enabled, precheck_blocks_direct_shell, run_error_action,
};
use windows::Win32::Foundation::VARIANT_TRUE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::TaskScheduler::{IRegisteredTask, ITaskFolder, ITaskService, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::BSTR;

pub fn is_paused() -> bool {
    crate::reg::get_dword(TOPBAR_PAUSE_KEY, "Paused") == Some(1)
}

/// Maps `CoInitializeEx` HRESULT: `Ok(true)` requires `CoUninitialize`, `Ok(false)` is `RPC_E_CHANGED_MODE` (usable without uninit).
pub fn com_init_outcome(hr: i32) -> Result<bool, u32> {
    const S_OK_RAW: i32 = 0;
    const S_FALSE_RAW: i32 = 1;
    const RPC_E_CHANGED_MODE_RAW: i32 = 0x8001_0106u32 as i32;
    match hr {
        S_OK_RAW | S_FALSE_RAW => Ok(true),
        RPC_E_CHANGED_MODE_RAW => Ok(false),
        other => Err(other as u32),
    }
}

struct ComGuard(bool, std::marker::PhantomData<*const ()>);

impl ComGuard {
    fn init() -> Result<Self, u32> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        com_init_outcome(hr.0).map(|uninit| Self(uninit, std::marker::PhantomData))
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskStartOutcome {
    pub task_state: Option<TopbarTaskState>,
    pub query_hr: Option<u32>,
    pub action: LaunchAction,
    pub run_hr: Option<u32>,
}

fn inaccessible(hr: u32) -> TaskStartOutcome {
    TaskStartOutcome {
        task_state: Some(TopbarTaskState::Inaccessible),
        query_hr: Some(hr),
        action: LaunchAction::Skip(SkipReason::Inaccessible),
        run_hr: None,
    }
}

fn connect_task_root() -> Result<(ITaskService, ITaskFolder), u32> {
    unsafe {
        let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(|e| e.code().0 as u32)?;
        let empty = VARIANT::default();
        svc.Connect(&empty, &empty, &empty, &empty).map_err(|e| e.code().0 as u32)?;
        let folder = svc.GetFolder(&BSTR::from("\\")).map_err(|e| e.code().0 as u32)?;
        Ok((svc, folder))
    }
}

fn evaluate_task_reads(
    enabled_res: Result<bool, u32>,
    xml_res: Result<String, u32>,
) -> (TopbarTaskState, Option<u32>) {
    let query_hr = enabled_res.as_ref().err().copied().or_else(|| xml_res.as_ref().err().copied());
    let state = classify_task_state(enabled_res.ok(), xml_res.as_deref().ok());
    (state, query_hr)
}

fn evaluate_and_maybe_run(paused: bool, run_if_enabled: bool) -> TaskStartOutcome {
    if paused {
        return TaskStartOutcome {
            task_state: None,
            query_hr: None,
            action: LaunchAction::Skip(SkipReason::Paused),
            run_hr: None,
        };
    }
    let _com = match ComGuard::init() {
        Ok(g) => g,
        Err(hr) => return inaccessible(hr),
    };
    // Inner closure ensures `svc`, `folder`, and `task` drop before `_com` calls `CoUninitialize`.
    (|| {
        let (_svc, folder) = match connect_task_root() {
            Ok(pair) => pair,
            Err(hr) => return inaccessible(hr),
        };
        let task: IRegisteredTask = match unsafe { folder.GetTask(&BSTR::from("topbar")) } {
            Ok(t) => t,
            Err(e) => {
                let hr = e.code().0 as u32;
                let state = classify_task_hresult(hr);
                return TaskStartOutcome {
                    task_state: Some(state),
                    query_hr: Some(hr),
                    action: launch_action(false, state),
                    run_hr: None,
                };
            }
        };
        let enabled_res = unsafe { task.Enabled() }
            .map(|v| v == VARIANT_TRUE)
            .map_err(|e| e.code().0 as u32);
        let xml_res = unsafe { task.Xml() }
            .map(|b| b.to_string())
            .map_err(|e| e.code().0 as u32);
        let (state, query_hr) = evaluate_task_reads(enabled_res, xml_res);
        let mut action = launch_action(false, state);
        let mut run_hr = None;
        if run_if_enabled && action == LaunchAction::RunTask
            && !unsafe { task.State() }.is_ok_and(crate::task::is_already_running_state)
            && let Err(e) = unsafe { task.Run(&VARIANT::default()) }
        {
            let hr = e.code().0 as u32;
            let next = run_error_action(hr);
            if next != LaunchAction::RunTask {
                run_hr = Some(hr);
            }
            action = next;
        }
        TaskStartOutcome { task_state: Some(state), query_hr, action, run_hr }
    })()
}

pub fn probe_topbar_policy(paused: bool) -> TaskStartOutcome {
    evaluate_and_maybe_run(paused, false)
}

/// Checks and launches `\topbar` in a single COM session so the checked `IRegisteredTask` is the handle invoked.
pub fn try_start_topbar_task(paused: bool) -> TaskStartOutcome {
    evaluate_and_maybe_run(paused, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn com_init_outcome_only_uninitializes_when_this_call_initialized() {
        assert_eq!(com_init_outcome(0), Ok(true)); // S_OK
        assert_eq!(com_init_outcome(1), Ok(true)); // S_FALSE
        assert_eq!(com_init_outcome(0x8001_0106u32 as i32), Ok(false)); // RPC_E_CHANGED_MODE
        assert_eq!(com_init_outcome(0x8007_000Eu32 as i32), Err(0x8007_000E)); // E_OUTOFMEMORY
    }

    #[test]
    fn paused_evaluation_short_circuits_without_touching_com() {
        let out = evaluate_and_maybe_run(true, true);
        assert_eq!(out.task_state, None);
        assert_eq!(out.query_hr, None);
        assert_eq!(out.run_hr, None);
        assert_eq!(out.action, LaunchAction::Skip(SkipReason::Paused));
    }

    #[test]
    fn evaluate_task_reads_preserves_access_denied_hresult() {
        let en_xml = Ok("<Task><Settings><Enabled>true</Enabled></Settings></Task>".to_string());
        assert_eq!(
            evaluate_task_reads(Err(0x8007_0005), en_xml),
            (TopbarTaskState::Inaccessible, Some(0x8007_0005))
        );
        assert_eq!(
            evaluate_task_reads(Ok(true), Err(0x8007_0005)),
            (TopbarTaskState::Inaccessible, Some(0x8007_0005))
        );
        assert_eq!(
            evaluate_task_reads(Ok(false), Err(0x8007_0005)),
            (TopbarTaskState::Disabled, Some(0x8007_0005))
        );
    }
}
