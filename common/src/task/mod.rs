//! Scheduled task access shared by the installer and Settings.
use crate::apartment::Apartment;
use windows::Win32::Foundation::VARIANT_TRUE;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::BSTR;

mod account;
pub use account::{session_sid, sid_text};
mod elevated;
pub use elevated::{ElevatedErr, run_elevated_hidden};
pub mod topbar;

// Release the folder before leaving COM, including on short-lived Settings workers.
pub struct Folder {
    folder: ITaskFolder,
    _com: Apartment,
}

impl std::ops::Deref for Folder {
    type Target = ITaskFolder;
    fn deref(&self) -> &ITaskFolder { &self.folder }
}

pub fn root() -> Result<Folder, String> {
    let com = Apartment::new(COINIT_MULTITHREADED);
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let v = VARIANT::default();
        s.Connect(&v, &v, &v, &v).map_err(|e| e.to_string())?;
        let folder = s.GetFolder(&BSTR::from("\\")).map_err(|e| e.to_string())?;
        Ok(Folder { folder, _com: com })
    }
}

/// Starts a registered task now.
pub fn run(name: &str) -> Result<(), String> {
    // Topbar launches require the verified, session-specific paths below or in restart_stale.
    if name.eq_ignore_ascii_case("topbar") { return Err(name.into()); }
    let folder = root()?;
    unsafe { folder.GetTask(&BSTR::from(name)).and_then(|t| t.Run(&VARIANT::default())) }
        .map(|_| ())
        .map_err(|e| format!("task {name}: {e}"))
}

/// True only if the verified task started and can also replace a Run entry at sign-in.
pub fn run_installed_bar(sid: &str, session: u32) -> Result<bool, String> {
    use windows::Win32::System::TaskScheduler::TASK_RUN_USE_SESSION_ID;
    let folder = root()?;
    unsafe {
        folder.GetTask(&BSTR::from("topbar")).and_then(|t| {
            let automatic = topbar::check_before_run(&t, sid)?;
            t.RunEx(&VARIANT::default(), TASK_RUN_USE_SESSION_ID.0, session as i32, &BSTR::new()).map(|_| automatic)
        })
    }
    .map_err(|e| format!("task topbar: {e}"))
}

/// Starts every enabled root-folder task whose name starts with `prefix`. Returns how many started.
pub fn run_prefix(prefix: &str) -> usize {
    let Ok(folder) = root() else { return 0 };
    let Ok(tasks) = (unsafe { folder.GetTasks(0) }) else { return 0 };
    let count = unsafe { tasks.Count() }.unwrap_or(0);
    let mut started = 0;
    for i in 1..=count {
        let Ok(t) = (unsafe { tasks.get_Item(&VARIANT::from(i)) }) else { continue };
        let Ok(name) = (unsafe { t.Name() }) else { continue };
        if !name.to_string().starts_with(prefix) {
            continue;
        }
        if unsafe { t.Enabled() }.ok() == Some(VARIANT_TRUE) && unsafe { t.Run(&VARIANT::default()) }.is_ok() {
            started += 1;
        }
    }
    started
}
