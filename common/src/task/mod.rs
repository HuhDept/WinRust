//! Scheduled task access shared by the installer and Settings.
use crate::apartment::Apartment;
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
    run_task(name, None)
}

/// The installer already resolved the desktop user, possibly through the shell process.
pub fn run_installed_bar(sid: &str) -> Result<(), String> {
    run_task("topbar", Some(sid))
}

fn run_task(name: &str, installed_for: Option<&str>) -> Result<(), String> {
    let folder = root()?;
    unsafe {
        folder.GetTask(&BSTR::from(name)).and_then(|t| {
            if name == "topbar" {
                topbar::check_before_run(&t, installed_for)?;
            }
            t.Run(&VARIANT::default())
        })
    }
    .map(|_| ())
    .map_err(|e| format!("task {name}: {e}"))
}
