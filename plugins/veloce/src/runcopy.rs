//! veloce never runs from the file a build writes. At start it copies the newest build (`veloce.exe` in its source
//! folder: `target\debug`, `target\release` or where it is installed) to `%LOCALAPPDATA%\Veloce\run\` under a name made
//! from the file's size and time, starts that copy and ends. A rebuild then always finds `veloce.exe` free: no "Access
//! is denied" from Cargo while veloce runs. WinRust's desktop (rust-explorer.exe) is started from a copy the same way.
//!
//! Also here: starting at sign-in (the scheduled task `veloce`, with the user's normal rights: Windows starts the `Run`
//! key's programs late, minutes after sign-in on a busy PC; Explorer keeps running),
//! handing over from a veloce that already runs, and a small watcher process that gives the taskbar back when veloce
//! ends without cleaning up (a crash, or ended from Task Manager).
//!
//! The command line: `--source <folder>` is where the newest build is looked for (passed on to the copy), `--home
//! <folder>` the working folder, where `veloce.toml` and `palette.toml` are read (the sign-in entry has no other way to
//! set it), `--autostart` marks a start at sign-in, `--watch <pid>` runs the watcher, `--no-autostart` removes the
//! sign-in entry and ends.

/// The sign-in task; the installer (src/install/veloce.rs) uses the same name.
pub const TASK: &str = "veloce";
/// The user's `Run` key and the value used when the task is refused (and by older versions).
pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "Veloce";

/// The arguments veloce was started with, read once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub source: Option<String>,
    pub home: Option<String>,
    pub autostart: bool,
    pub watch: Option<u32>,
    pub no_autostart: bool,
    pub restore: bool,
    /// Anything else, passed on unchanged to the copy.
    pub rest: Vec<String>,
}

impl Args {
    pub fn parse(args: &[String]) -> Args {
        let mut a = Args::default();
        let mut it = args.iter();
        while let Some(x) = it.next() {
            match x.as_str() {
                "--source" => a.source = it.next().cloned(),
                "--home" => a.home = it.next().cloned(),
                "--watch" => a.watch = it.next().and_then(|p| p.parse().ok()),
                "--autostart" => a.autostart = true,
                "--no-autostart" => a.no_autostart = true,
                "--restore" => a.restore = true,
                _ => a.rest.push(x.clone()),
            }
        }
        a
    }

    /// The arguments for the copy: these, with the source and the working folder written out.
    pub fn for_copy(&self, source: &str, home: &str) -> Vec<String> {
        let mut v = vec!["--source".to_string(), source.to_string(), "--home".to_string(), home.to_string()];
        if self.autostart {
            v.push("--autostart".into());
        }
        v.extend(self.rest.iter().cloned());
        v
    }
}

/// The copy's file name: `stem` plus the build's size and modification time, so each build gets its own copy and an
/// unchanged build is not copied again.
pub fn copy_name(stem: &str, len: u64, modified_secs: u64) -> String {
    format!("{stem}-{len:x}-{modified_secs:x}.exe")
}

/// Copies in the run folder that are not `keep`: removed at start (one still running cannot be, and stays until next
/// time).
pub fn stale<'a>(names: &'a [String], stem: &str, keep: &str) -> Vec<&'a String> {
    let prefix = format!("{stem}-");
    names
        .iter()
        .filter(|n| {
            let l = n.to_lowercase();
            l.starts_with(&prefix) && l.ends_with(".exe") && !n.eq_ignore_ascii_case(keep)
        })
        .collect()
}

/// One command-line argument, quoted the way Windows programs read them back.
pub fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// A whole command line: the program, then its arguments.
pub fn command_line(exe: &str, args: &[String]) -> String {
    std::iter::once(quote(exe)).chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ")
}

/// The watcher's rule: give the taskbar back when veloce ended with an error code (a clean end is 0; Ctrl+C and a
/// closed console restore by themselves, and doing it again does no harm), unless another veloce runs now (it took
/// over, or the user started one again) and holds the taskbar's place.
pub fn must_restore(exit_code: u32, another_runs: bool) -> bool {
    exit_code != 0 && !another_runs
}

#[cfg(windows)]
pub mod sys {
    use super::{Args, RUN_KEY, RUN_VALUE, TASK, command_line, copy_name, must_restore, quote, stale};
    use std::path::{Path, PathBuf};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
    use windows::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, DETACHED_PROCESS, GetExitCodeProcess, OpenProcess, PROCESS_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW, WaitForSingleObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, FindWindowW, GetWindowThreadProcessId, MSGFLT_ALLOW, PostMessageW, RegisterWindowMessageW,
    };
    use windows::core::{PWSTR, w};
    use winrust_common::task;

    /// The class and title of veloce's host window (`main.rs`).
    const HOST_CLASS: windows::core::PCWSTR = w!("WinRustVeloce");
    const HOST_TITLE: windows::core::PCWSTR = w!("veloce");

    pub fn run_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Veloce").join("run"))
    }

    fn own_exe() -> Option<PathBuf> {
        std::env::current_exe().ok()
    }

    static SOURCE_DIR: std::sync::OnceLock<String> = std::sync::OnceLock::new();

    /// The folder of the newest build: where WinRust's programs built next to veloce are found too.
    pub fn source_dir() -> Option<String> {
        SOURCE_DIR.get().cloned().or_else(|| own_exe().and_then(|e| e.parent().map(|d| d.display().to_string())))
    }

    fn same_file(a: &Path, b: &Path) -> bool {
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        canon(a).to_string_lossy().eq_ignore_ascii_case(&canon(b).to_string_lossy())
    }

    /// `path`'s copy in the run folder, made when missing; older copies of the same program are removed (those still
    /// running cannot be). None when there is no run folder or the copy fails: then `path` itself is used.
    pub fn copy_of(path: &Path, stem: &str) -> Option<PathBuf> {
        let dir = run_dir()?;
        let meta = std::fs::metadata(path).ok()?;
        let secs = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        let name = copy_name(stem, meta.len(), secs);
        let target = dir.join(&name);
        if !target.is_file() {
            std::fs::create_dir_all(&dir).ok()?;
            let part = dir.join(format!("{name}.part"));
            std::fs::copy(path, &part).ok()?;
            std::fs::rename(&part, &target).ok()?;
        }
        let names: Vec<String> =
            std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        for old in stale(&names, stem, &name) {
            let _ = std::fs::remove_file(dir.join(old));
        }
        Some(target)
    }

    /// Starts `exe` with `args`; `console`: in this console (veloce's messages show in it), else with none.
    fn spawn(exe: &Path, args: &[String], console: bool) -> Option<u32> {
        let mut cmd: Vec<u16> = command_line(&exe.display().to_string(), args).encode_utf16().chain([0]).collect();
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        let flags = if console { Default::default() } else { DETACHED_PROCESS | CREATE_NO_WINDOW };
        // SAFETY: a new process from a writable, NUL-ended command line; both handles are closed here.
        unsafe {
            CreateProcessW(None, Some(PWSTR(cmd.as_mut_ptr())), None, None, false, flags, None, None, &si, &mut pi).ok()?;
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
        Some(pi.dwProcessId)
    }

    /// Run first: when this is not the copy of the newest build, makes it, starts it and returns true (this process
    /// then ends). `VELOCE_NO_COPY=1` runs veloce where it is, as before.
    pub fn relaunch_from_copy(args: &Args) -> bool {
        let Some(own) = own_exe() else { return false };
        let source = args.source.clone().or_else(|| own.parent().map(|d| d.display().to_string())).unwrap_or_default();
        let _ = SOURCE_DIR.set(source.clone());
        if std::env::var_os("VELOCE_NO_COPY").is_some_and(|v| v == "1") {
            return false;
        }
        let build = Path::new(&source).join("veloce.exe");
        let build = if build.is_file() { build } else { own.clone() };
        let Some(copy) = copy_of(&build, "veloce") else {
            eprintln!("veloce: could not copy {} to the run folder: running it where it is", build.display());
            return false;
        };
        if same_file(&copy, &own) {
            return false;
        }
        // The installer's sign-in task names no working folder and starts in System32: the user's own folder then.
        let start = if args.autostart { std::env::var_os("USERPROFILE").map(PathBuf::from) } else { std::env::current_dir().ok() };
        let home = args.home.clone().or_else(|| start.map(|d| d.display().to_string())).unwrap_or_default();
        // In this console when started from one (its messages show there); with none at sign-in.
        match spawn(&copy, &args.for_copy(&source, &home), !args.autostart) {
            Some(pid) => {
                if cfg!(debug_assertions) {
                    eprintln!("veloce: running from a copy, so the build stays free: {} (pid {pid})", copy.display());
                }
                true
            }
            None => false,
        }
    }

    /// Sends this process's messages (stderr) to `%LOCALAPPDATA%\Veloce\veloce.log`, after a line with the time and
    /// the command line: a start at sign-in has no console. The log is started afresh when it grows past 1 MB.
    pub fn log_to_file() {
        use std::io::Write;
        use std::os::windows::io::IntoRawHandle;
        use windows::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
        let Some(dir) = run_dir().and_then(|d| d.parent().map(Path::to_path_buf)) else { return };
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("veloce.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
            let _ = std::fs::remove_file(&path);
        }
        let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let line: Vec<String> = std::env::args().collect();
        let _ = writeln!(f, "---- {secs} (unix time), pid {}: {}", std::process::id(), line.join(" "));
        // SAFETY: the handle stays open for the life of the process, as a standard handle must.
        let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, windows::Win32::Foundation::HANDLE(f.into_raw_handle())) };
    }

    /// The working folder from `--home` (a start at sign-in begins elsewhere).
    pub fn enter_home(args: &Args) {
        if let Some(h) = &args.home {
            if let Err(e) = std::env::set_current_dir(h) {
                eprintln!("veloce: cannot use {h} as the working folder: {e}");
            }
        }
    }

    /// A message the running veloce answers by ending as on "Quit veloce", also when the new one runs with fewer
    /// rights (from the sign-in entry while an elevated one runs).
    pub fn quit_message() -> u32 {
        // SAFETY: a static string.
        unsafe { RegisterWindowMessageW(w!("WinRustVeloceQuit")) }
    }

    /// Lets a veloce with fewer rights send `quit_message` to `host`.
    pub fn accept_quit(host: HWND) {
        // SAFETY: our own window; the filter structure is optional.
        let _ = unsafe { ChangeWindowMessageFilterEx(host, quit_message(), MSGFLT_ALLOW, None) };
    }

    fn running_host() -> Option<HWND> {
        // SAFETY: a plain lookup by class and title.
        unsafe { FindWindowW(HOST_CLASS, HOST_TITLE) }.ok().filter(|h| !h.is_invalid())
    }

    /// Asks a veloce that already runs to end, and waits for it (at most 5 s), before this one takes the taskbar's
    /// place.
    pub fn take_over() {
        let Some(h) = running_host() else { return };
        let mut pid = 0u32;
        // SAFETY: plain value out.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid == std::process::id() {
            return;
        }
        eprintln!("veloce: another veloce runs (pid {pid}): asking it to end first");
        // SAFETY: opened only to wait for its end; closed below.
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok();
        // SAFETY: a registered message to another program's window, without pointers.
        let _ = unsafe { PostMessageW(Some(h), quit_message(), WPARAM(0), LPARAM(0)) };
        match process {
            Some(p) => {
                // SAFETY: a handle we opened.
                let ended = unsafe { WaitForSingleObject(p, 5000) } == WAIT_OBJECT_0;
                let _ = unsafe { CloseHandle(p) };
                if !ended {
                    eprintln!("veloce: the other veloce did not end within 5 s");
                }
            }
            None => std::thread::sleep(std::time::Duration::from_millis(1500)),
        }
    }

    /// Starts the watcher for this process.
    pub fn start_watcher() {
        let Some(own) = own_exe() else { return };
        let args = vec!["--watch".to_string(), std::process::id().to_string()];
        if spawn(&own, &args, false).is_none() {
            eprintln!("veloce: could not start the watcher; after a crash run `veloce --restore`");
        }
    }

    /// `veloce --watch <pid>`: waits for that veloce to end, then gives the taskbar back if it did not clean up.
    pub fn watch(pid: u32, restore: impl FnOnce()) {
        // SAFETY: opened to wait for its end and read its exit code; closed below.
        let Ok(p) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return };
        let mut code = 0u32;
        // SAFETY: a handle we opened; the out value outlives the call.
        unsafe {
            let _ = WaitForSingleObject(p, u32::MAX);
            let _ = GetExitCodeProcess(p, &mut code);
            let _ = CloseHandle(p);
        }
        // A veloce that takes over starts while this one ends: give it a moment to show its window.
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if must_restore(code, running_host().is_some()) {
            restore();
        }
    }

    /// Whether veloce starts at sign-in: by its task, or by the `Run` value (an older veloce's, or when Windows refused
    /// the task).
    pub fn autostart_on() -> bool {
        task::enabled(TASK) || winrust_common::reg::get_text(RUN_KEY, RUN_VALUE).is_some()
    }

    /// The sign-in entry: this copy, the build folder and the working folder. A scheduled task (it needs no admin rights
    /// for one's own sign-in); the `Run` value only when that is refused. Written when it is switched on, and again at a
    /// start that finds it out of date, so it always starts the newest copy.
    pub fn set_autostart(on: bool) -> bool {
        if !on {
            // One that may not be removed (made by an administrator) may still be switched off.
            if task::delete(TASK).is_err() && task::enabled(TASK) {
                let _ = task::set_enabled(TASK, false);
            }
            let _ = winrust_common::reg::delete_value(RUN_KEY, RUN_VALUE);
            return !autostart_on();
        }
        let Some((own, args)) = sign_in_command() else { return false };
        let line = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
        let sid = winrust_common::proc::user_sid(std::process::id());
        let made = sid.ok_or_else(|| "the user's SID is unknown".to_string()).and_then(|sid| {
            task::Task { name: TASK, exe: &own, args: &line, user: Some(&sid), highest: false, when: task::When::Logon }.register()
        });
        if let Err(e) = &made {
            eprintln!("veloce: the sign-in task could not be written: {e}");
        }
        // A task that is there and on still starts veloce (the installed one, which then runs its newest copy).
        if made.is_ok() || task::enabled(TASK) {
            let _ = winrust_common::reg::delete_value(RUN_KEY, RUN_VALUE);
            return true;
        }
        winrust_common::reg::set_text(RUN_KEY, RUN_VALUE, &command_line(&own.display().to_string(), &args))
    }

    /// What starts veloce at sign-in: this copy and its arguments.
    fn sign_in_command() -> Option<(PathBuf, Vec<String>)> {
        let (own, source) = (own_exe()?, source_dir()?);
        let home = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
        Some((own, Args { autostart: true, ..Default::default() }.for_copy(&source, &home)))
    }

    /// At start: keeps the sign-in entry pointing at this copy while it is on, and turns an older veloce's `Run` value
    /// into the task.
    pub fn refresh_autostart() {
        if !autostart_on() {
            return;
        }
        let Some((own, args)) = sign_in_command() else { return };
        let line = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
        let current = task::enabled(TASK) && task::action(TASK).is_some_and(|(e, a)| e.eq_ignore_ascii_case(&own.display().to_string()) && a == line);
        if !current || winrust_common::reg::get_text(RUN_KEY, RUN_VALUE).is_some() {
            let _ = set_autostart(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn arguments_are_read_and_passed_on() {
        let a = Args::parse(&s(&["--home", r"C:\dev\veloce", "--autostart", "--verbose"]));
        assert_eq!(a.home.as_deref(), Some(r"C:\dev\veloce"));
        assert!(a.autostart && !a.no_autostart && a.watch.is_none());
        assert_eq!(a.rest, s(&["--verbose"]));
        assert_eq!(a.for_copy(r"C:\dev\veloce\target\debug", r"C:\dev\veloce"),
            s(&["--source", r"C:\dev\veloce\target\debug", "--home", r"C:\dev\veloce", "--autostart", "--verbose"]));
        assert_eq!(Args::parse(&s(&["--watch", "4242"])).watch, Some(4242));
        assert!(Args::parse(&s(&["--restore"])).restore && Args::parse(&s(&["--no-autostart"])).no_autostart);
    }

    #[test]
    fn each_build_has_its_own_copy_and_old_ones_go() {
        let a = copy_name("veloce", 0x1234, 0x6600);
        assert_eq!(a, "veloce-1234-6600.exe");
        let names = s(&["veloce-1-2.exe", &a, "rust-explorer-1-2.exe", "veloce-1-2.exe.part", "notes.txt", "VELOCE-9-9.EXE"]);
        assert_eq!(stale(&names, "veloce", &a), [&names[0], &names[5]]);
        assert_eq!(stale(&names, "rust-explorer", "rust-explorer-5-5.exe"), [&names[2]]);
    }

    #[test]
    fn command_lines_are_quoted_as_windows_reads_them() {
        assert_eq!(quote("plain"), "plain");
        assert_eq!(quote(r"C:\Program Files\x"), r#""C:\Program Files\x""#);
        assert_eq!(quote(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote(""), r#""""#);
        assert_eq!(command_line(r"C:\Users\A B\veloce.exe", &s(&["--home", r"C:\dev"])), r#""C:\Users\A B\veloce.exe" --home C:\dev"#);
    }

    #[test]
    fn the_watcher_restores_only_after_an_unclean_end() {
        assert!(!must_restore(0, false));
        assert!(must_restore(0xC000_0005, false));
        assert!(must_restore(1, false), "ended from Task Manager");
        assert!(!must_restore(1, true), "another veloce has the taskbar's place now");
    }
}
