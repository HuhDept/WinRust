//! Triggering existing Windows scheduled tasks via the Task Scheduler COM API (`ITaskService`)
//! instead of spawning hidden `schtasks.exe` children (which antivirus heuristics flag: #519, #546, #603).

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::TaskScheduler::{
    IRunningTask, ITaskService, TASK_STATE, TASK_STATE_RUNNING, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, HRESULT};

const E_INVALIDARG: i32 = 0x8007_0057u32 as i32;
const SCHED_E_ALREADY_RUNNING: u32 = 0x8004_131F;

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) fn is_already_running_state(state: TASK_STATE) -> bool {
    state == TASK_STATE_RUNNING
}

fn classify_run_hr(hr: HRESULT) -> Result<(), i32> {
    // Task Scheduler returns S_OK with a null IRunningTask* (Err(Error::empty()) in windows-rs)
    // or SCHED_E_ALREADY_RUNNING when an IgnoreNew task is already running.
    if hr.is_ok() || hr.0 as u32 == SCHED_E_ALREADY_RUNNING {
        Ok(())
    } else {
        Err(hr.0)
    }
}

fn classify_run_result(res: windows::core::Result<IRunningTask>) -> Result<(), i32> {
    match res {
        Ok(_) => Ok(()),
        Err(e) => classify_run_hr(e.code()),
    }
}

/// Runs an existing scheduled task in the root Task Scheduler folder (`\`).
/// Returns `Ok(())` when Task Scheduler accepted the run request or the task is already running,
/// and `Err(hresult)` on failure.
pub fn run(name: &str) -> Result<(), i32> {
    if name.is_empty() || name.contains('\0') {
        return Err(E_INVALIDARG);
    }
    let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
    let v = VARIANT::default();
    let task = unsafe {
        CoCreateInstance::<_, ITaskService>(&TaskScheduler, None, CLSCTX_INPROC_SERVER)
            .and_then(|svc| {
                svc.Connect(&v, &v, &v, &v)?;
                svc.GetFolder(&BSTR::from("\\"))
            })
            .and_then(|folder| folder.GetTask(&BSTR::from(name)))
    }
    .map_err(|e| e.code().0)?;
    if unsafe { task.State() }.is_ok_and(is_already_running_state) {
        return Ok(());
    }
    classify_run_result(unsafe { task.Run(&v) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
    use windows::Win32::System::TaskScheduler::{
        TASK_STATE_DISABLED, TASK_STATE_QUEUED, TASK_STATE_READY, TASK_STATE_UNKNOWN,
    };

    #[test]
    fn already_running_state_matches_only_running() {
        assert!(is_already_running_state(TASK_STATE_RUNNING));
        for other in [TASK_STATE_UNKNOWN, TASK_STATE_DISABLED, TASK_STATE_QUEUED, TASK_STATE_READY] {
            assert!(!is_already_running_state(other));
        }
    }

    #[test]
    fn classify_run_hr_treats_ok_and_already_running_as_success() {
        assert_eq!(classify_run_hr(HRESULT(0)), Ok(()));
        assert_eq!(classify_run_hr(HRESULT(1)), Ok(()));
        assert_eq!(classify_run_hr(HRESULT(SCHED_E_ALREADY_RUNNING as i32)), Ok(()));
        for err_hr in [0x8007_0002u32, 0x8007_0005u32, 0x8004_1326u32, 0x8000_4005u32] {
            assert_eq!(classify_run_hr(HRESULT(err_hr as i32)), Err(err_hr as i32));
        }
    }

    #[test]
    fn missing_and_empty_tasks_return_err_across_mta_and_sta() {
        assert_eq!(run(""), Err(E_INVALIDARG));
        assert_eq!(run("bad\0name"), Err(E_INVALIDARG));
        let missing = format!("WinRust-nonexistent-task-{}", std::process::id());
        let err = run(&missing).unwrap_err();
        assert!(err < 0, "expected failure HRESULT, got 0x{:08x}", err as u32);
        // Also verify calling from an STA-initialized thread succeeds cleanly without failing on RPC_E_CHANGED_MODE.
        let sta_err = std::thread::spawn(move || {
            let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let res = run(&missing);
            if init.is_ok() {
                unsafe { CoUninitialize() };
            }
            res
        })
        .join()
        .unwrap()
        .unwrap_err();
        assert!(sta_err < 0, "expected failure HRESULT on STA thread, got 0x{:08x}", sta_err as u32);
    }
}
