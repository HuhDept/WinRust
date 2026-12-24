//! `[bar] desktop = "winrust"`: WinRust's desktop (`rust-explorer --desktop`) instead of Windows'. Its window sits at
//! the bottom of the z-order over Explorer's desktop, which keeps running underneath, so ending it shows Windows'
//! desktop again.
//!
//! Veloce ends only the desktop it started itself: one that was already running (WinRust installed with its desktop)
//! is left alone. Ours runs in a job object that ends it with veloce, so a crash or a kill of veloce gives Windows'
//! desktop back too; a normal stop asks it to quit first and ends it only if it does not within two seconds.
use crate::dock;
use std::sync::Mutex;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostThreadMessageW, WM_QUIT};
use windows::core::{PWSTR, w};

/// The desktop veloce started: its process and the job that ends it with veloce (raw handles), and its id.
struct Ours {
    process: isize,
    job: isize,
    pid: u32,
}

static OURS: Mutex<Option<Ours>> = Mutex::new(None);

/// Printed in a debug build's console only, like the rest of veloce's startup trace.
macro_rules! trace {
    ($($t:tt)*) => {
        if cfg!(debug_assertions) {
            eprintln!("veloce: {}", format_args!($($t)*));
        }
    };
}

/// WinRust's desktop window, whoever started it.
fn desktop_window() -> Option<windows::Win32::Foundation::HWND> {
    // SAFETY: a plain lookup by class and title (rust-explorer's desktop is class "Progman", title "rs-desktop").
    unsafe { FindWindowW(w!("Progman"), w!("rs-desktop")) }.ok().filter(|h| !h.is_invalid())
}

/// Where rust-explorer.exe is: installed under Program Files, or built next to veloce.exe (in the build folder veloce
/// was copied from).
fn exe() -> Option<String> {
    let program_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let own_dir = crate::runcopy::sys::source_dir();
    let exists = |p: &str| std::path::Path::new(p).is_file();
    dock::resolve_pin("winrust:files", &program_files, own_dir.as_deref(), exists)
}

/// Starts or ends WinRust's desktop to match `want`. Called whenever veloce places itself (start, settings change,
/// switch between veloce and the Windows taskbar).
/// `screen`: the primary monitor's size and scale (in %). A desktop started at another size or scale is started again:
/// it keeps the text size and icon spacing it measured at start, so after a switch (a VM's window that signs in at
/// 1024x768 and then takes 200 %) its icons were off and slid under the bar.
pub fn sync(want: bool, screen: (i32, i32, u32)) {
    let running = OURS.lock().map(|o| o.is_some()).unwrap_or(false);
    let changed = SCREEN.lock().map(|s| s.is_some_and(|s| s != screen)).unwrap_or(false);
    if want && running && changed {
        eprintln!("veloce: the screen changed to {}x{} at {} %: starting WinRust's desktop again", screen.0, screen.1, screen.2);
        stop();
        start();
    } else if want && !running {
        start();
    } else if !want && running {
        stop();
    }
    if let Ok(mut s) = SCREEN.lock() {
        *s = Some(screen);
    }
}

/// The screen the desktop was last synced at.
static SCREEN: Mutex<Option<(i32, i32, u32)>> = Mutex::new(None);

fn start() {
    if desktop_window().is_some() {
        eprintln!("veloce: WinRust's desktop is already running (not started by veloce): left as it is");
        return;
    }
    let Some(path) = exe() else {
        eprintln!("veloce: desktop = \"winrust\", but rust-explorer.exe is neither installed nor next to veloce.exe");
        return;
    };
    // The desktop paints the wallpaper from a BMP copy that rs-shell makes at sign-in; without rs-shell it would
    // be black. Made (or brought up to date) here first, as rs-shell does; quick when the copy is already there.
    if winrust_common::wallpaper::bmp(false).is_none() {
        eprintln!("veloce: no wallpaper copy for WinRust's desktop (no wallpaper set, or it could not be converted)");
    }
    // From a copy, as veloce runs from one: a rebuild then finds rust-explorer.exe free.
    let path = crate::runcopy::sys::copy_of(std::path::Path::new(&path), "rust-explorer").map_or(path, |p| p.display().to_string());
    let mut cmd: Vec<u16> = format!("\"{path}\" --desktop").encode_utf16().chain([0]).collect();
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: a new process from a writable, NUL-ended command line; its handles are kept or closed below.
    let made = unsafe {
        CreateProcessW(None, Some(PWSTR(cmd.as_mut_ptr())), None, None, false, CREATE_NEW_PROCESS_GROUP, None, None, &si, &mut pi)
    };
    if let Err(e) = made {
        eprintln!("veloce: could not start WinRust's desktop ({path}): {e}");
        return;
    }
    // SAFETY: the thread handle is not needed.
    let _ = unsafe { CloseHandle(pi.hThread) };
    let job = kill_with_us(pi.hProcess);
    eprintln!("veloce: started WinRust's desktop: {path} (pid {})", pi.dwProcessId);
    watch(pi.hProcess.0 as isize, pi.dwProcessId);
    if let Ok(mut o) = OURS.lock() {
        *o = Some(Ours { process: pi.hProcess.0 as isize, job: job.map_or(0, |j| j.0 as isize), pid: pi.dwProcessId });
    }
}

/// Reports, in the console, whether the desktop came up: its window within ten seconds, or the exit code if it ended.
fn watch(process: isize, pid: u32) {
    std::thread::spawn(move || {
        for _ in 0..20 {
            // SAFETY: the handle stays open until `stop` takes it out of OURS; reading the exit code needs no more.
            let ended = unsafe { WaitForSingleObject(HANDLE(process as *mut _), 500) } == WAIT_OBJECT_0;
            let still_ours = OURS.lock().map(|o| o.as_ref().is_some_and(|o| o.pid == pid)).unwrap_or(false);
            if !still_ours {
                return;
            }
            if ended {
                let mut code = 0u32;
                // SAFETY: as above.
                let _ = unsafe { GetExitCodeProcess(HANDLE(process as *mut _), &mut code) };
                eprintln!("veloce: WinRust's desktop (pid {pid}) ended at once, exit code {code:#x}");
                return;
            }
            if desktop_window().is_some() {
                eprintln!("veloce: WinRust's desktop is up (pid {pid})");
                return;
            }
        }
        eprintln!("veloce: WinRust's desktop (pid {pid}) runs, but its window did not show within 10 s");
    });
}

/// A job that ends `process` when veloce's last handle to it closes, which Windows does when veloce ends in any way.
fn kill_with_us(process: HANDLE) -> Option<HANDLE> {
    // SAFETY: a new unnamed job; the limit structure is ours and of the size passed.
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if set.is_err() || AssignProcessToJobObject(job, process).is_err() {
            let _ = CloseHandle(job);
            return None;
        }
        Some(job)
    }
}

/// Ends the desktop veloce started, if any: asks its window's thread to quit, waits up to two seconds, then ends it.
/// Safe to call more than once and from any thread (also from the panic and console-close handlers).
pub fn stop() {
    let Some(ours) = OURS.lock().ok().and_then(|mut o| o.take()) else { return };
    let process = HANDLE(ours.process as *mut _);
    if let Some(h) = desktop_window() {
        let mut pid = 0;
        // SAFETY: reading the owner of a window; posting WM_QUIT ends that thread's message loop.
        let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid == ours.pid && thread != 0 {
            let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, Default::default(), Default::default()) };
        }
    }
    // SAFETY: our own process handle, waited on and ended if it is still there.
    unsafe {
        if WaitForSingleObject(process, 2000) != WAIT_OBJECT_0 {
            let _ = TerminateProcess(process, 0);
        }
        let _ = CloseHandle(process);
        if ours.job != 0 {
            let _ = CloseHandle(HANDLE(ours.job as *mut _));
        }
    }
    trace!("WinRust's desktop ended: Windows' desktop is back");
}
