//! Console, terminal, VS Code, shortcut target, and shared menu label helpers.
use crate::*;

/// Opens a command prompt in `dir`.
pub(crate) fn open_cmd(dir: &Path) {
    let comspec = env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    let d = dir.to_string_lossy();
    // cmd refuses a network folder as its current folder and opens in C:\Windows: `pushd` gives the folder a drive letter
    let _ = match system32().filter(|_| d.starts_with(r"\\") && !d.starts_with(r"\\?\")) {
        Some(sys) => spawn_console(Path::new(&comspec), &cmd_args(&d), &sys, SW_SHOWNORMAL),
        None => spawn_console(Path::new(&comspec), "", dir, SW_SHOWNORMAL),
    };
}

/// Starts the console program `exe` with `args` in `dir`, in a console of its own and with that console's input and output.
/// `Command` would hand it ours, and rs-shell starts us with NUL: cmd and PowerShell read its end and close at once (#1890).
pub(crate) fn spawn_console(exe: &Path, args: &str, dir: &Path, show: i32) -> std::io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOW};
    let (mut cmd, cwd) = (w(&format!("\"{}\" {args}", exe.display())), w(&dir.to_string_lossy()));
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        si.dwFlags = STARTF_USESHOWWINDOW;
        si.wShowWindow = show as u16;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(ptr::null(), cmd.as_mut_ptr(), ptr::null(), ptr::null(), 0, CREATE_NEW_CONSOLE, ptr::null(), cwd.as_ptr(), &si, &mut pi) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        CloseHandle(pi.hThread);
        Ok(OwnedHandle::from_raw_handle(pi.hProcess as _))
    }
}

/// A folder on disk a console can start in: not the Recycle Bin, a phone or the inside of an archive.
pub(crate) fn console_dir(dir: &Path) -> bool { dir.is_absolute() && dir.is_dir() && zipx::split_zip(dir).is_none() && !sh::is_portable(&dir.to_path_buf()) }

/// cmd's arguments to start in `dir`. Inside quotes only `%` still means something to cmd (file names cannot hold `"`):
/// each one goes outside the quotes as `^%`, so a folder named `%x%` is not expanded; /V:OFF keeps `!` plain.
pub(crate) fn cmd_args(dir: &str) -> String { format!("/V:OFF /k pushd {}", crate::actions::cmd_quote(dir)) }

/// PowerShell's command to go to `dir`: a single-quoted literal path, PowerShell's four single-quote characters doubled.
pub(crate) fn ps_cd(dir: &str) -> String {
    let q: String = dir.chars().flat_map(|c| if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') { vec![c, c] } else { vec![c] }).collect();
    format!("Set-Location -LiteralPath '{q}'")
}

const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";

pub(crate) fn system32() -> Option<PathBuf> {
    let mut sys = [0u16; 260];
    let n = unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(sys.as_mut_ptr(), 260) } as usize;
    (n > 0 && n < sys.len()).then(|| PathBuf::from(String::from_utf16_lossy(&sys[..n])))
}

/// Windows PowerShell in `dir`.
pub(crate) fn open_ps(h: HWND, dir: &Path) {
    let Some(sys) = system32() else { return };
    if let Err(e) = spawn_console(&sys.join(POWERSHELL), "", dir, SW_SHOWNORMAL) { warn(h, &e.to_string()); }
}

/// cmd or Windows PowerShell as administrator in `dir` (UAC asks), by full path from System32. An elevated System32
/// program starts in System32 whatever folder is asked for, so the folder goes in its arguments.
pub(crate) fn open_admin(h: HWND, dir: &Path, ps: bool) {
    let Some(sys) = system32() else { return };
    let d = dir.to_string_lossy();
    let (exe, args) = if ps { (sys.join(POWERSHELL), format!("-NoExit -Command \"{}\"", ps_cd(&d))) } else { (sys.join("cmd.exe"), cmd_args(&d)) };
    crate::actions::run_admin_in(h, &exe, Some(&args), Some(dir));
}

pub(crate) fn cmd_admin_label() -> &'static str { tr!("rust_explorer.open_cmd_as_administrator") }

pub(crate) fn ps_label() -> &'static str { tr!("rust_explorer.open_powershell_here") }

pub(crate) fn ps_admin_label() -> &'static str { tr!("rust_explorer.open_powershell_as_administrator") }

pub(crate) fn wt() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join(r"Microsoft\WindowsApps\wt.exe")).filter(|p| p.symlink_metadata().is_ok()) // an app alias: is_file() is false for it
}

/// Visual Studio Code, installed for this user or for everybody.
pub(crate) fn code() -> Option<PathBuf> {
    [("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"), ("ProgramFiles", r"Microsoft VS Code\Code.exe")]
        .into_iter()
        .find_map(|(v, sub)| Some(PathBuf::from(env::var_os(v)?).join(sub)).filter(|p| p.is_file()))
}

pub(crate) fn term_label() -> &'static str { tr!("rust_explorer.open_in_terminal") }

pub(crate) fn code_label() -> &'static str { tr!("rust_explorer.open_in_vs_code") }

fn term_command(exe: &Path, dir: &Path) -> std::process::Command {
    // A semicolon in a literal -d path would start a second Terminal command.
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["-d", "."]).current_dir(dir);
    cmd
}

fn code_command(exe: &Path, paths: &[PathBuf]) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(paths);
    cmd
}

pub(crate) fn open_term(h: HWND, dir: &Path) {
    if let Some(exe) = wt() {
        if let Err(e) = term_command(&exe, dir).spawn() { warn(h, &e.to_string()); }
    }
}

pub(crate) fn open_code(h: HWND, paths: &[PathBuf]) {
    if let Some(exe) = code() {
        if let Err(e) = code_command(&exe, paths).spawn() { warn(h, &e.to_string()); }
    }
}

/// Where a shortcut points, when that still exists ("Open file location" on a .lnk).
pub(crate) fn link_target(lnk: &Path) -> Option<PathBuf> { link_path(lnk).filter(|t| t.exists()) }

/// The file or folder a shortcut names, there or not.
pub(crate) fn link_path(lnk: &Path) -> Option<PathBuf> {
    crate::actions::read_link_info(lnk).map(|info| info.target)
}

/// Opens a folder window on `target`'s folder with it selected (the file manager's own `/select` command line).
pub(crate) fn show_in_folder(target: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(env::current_exe().unwrap_or_default()).raw_arg(format!("/select,\"{}\"", target.display())).spawn();
}

/// Always opens a dedicated new window on `target`'s folder with `target` selected (bypasses single-window forwarding).
pub(crate) fn show_in_new_window(target: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(env::current_exe().unwrap_or_default())
        .arg("--new-window")
        .raw_arg(format!("/select,\"{}\"", target.display()))
        .spawn();
}

/// Opens `target`'s parent folder in a new foreground tab of the current window and selects `target`.
pub(crate) fn open_location_in_tab(h: HWND, target: &Path) {
    let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) else {
        show_in_folder(target);
        return;
    };
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned());
    tab_open_front(h, parent.to_path_buf(), move || { if let Some(n) = name { select_row(&n); } });
}

/// The item to reveal in its parent folder for "Open file location" (Recent, Home, Search, or a `.lnk` shortcut).
pub(crate) fn location_target(dir: &Path, paths: &[PathBuf], searching: bool, recent: bool) -> Option<PathBuf> {
    let [p] = paths else { return None };
    if sh::is_portable(p) { return None; }
    if recent || is_home(dir) || searching {
        return p.parent().filter(|d| !d.as_os_str().is_empty()).map(|_| p.clone());
    }
    link_target(p)
}

pub(crate) fn open_location_label() -> &'static str {
    tr!("rust_explorer.open_file_location")
}

pub(crate) fn open_location_new_window_label() -> &'static str {
    tr!("rust_explorer.open_file_location_in_new_window")
}

/// "Copy as path" as Explorer writes it: quoted, one per line.
pub(crate) fn path_text(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join("\r\n")
}

pub(crate) fn open_label() -> &'static str { tr!("rust_explorer.open_2") }

pub(crate) fn copy_path_label() -> &'static str { tr!("rust_explorer.copy_as_path") }

pub(crate) fn properties_label() -> &'static str { tr!("rust_explorer.properties") }

pub(crate) fn more_label() -> &'static str { tr!("rust_explorer.show_more_options") }

pub(crate) fn cmd_label() -> &'static str { tr!("rust_explorer.open_cmd_here") }

pub(crate) fn open_tab_label() -> &'static str { tr!("rust_explorer.open_in_new_tab") }

pub(crate) const MENU_CALC_SIZE: u32 = 0x901B;

pub(crate) fn calc_size_label() -> &'static str { tr!("rust_explorer.calculate_size") }

pub(crate) fn calc_all_sizes_label() -> &'static str { tr!("rust_explorer.calculate_folder_sizes") }


#[cfg(test)]
mod launch_tests {
    use super::*;
    #[test]
    fn scripts_and_programs_get_their_verbs() {
        assert_eq!(super::super::script_verbs(Path::new(r"C:\a\x.BAT")), (true, true));
        assert_eq!(super::super::script_verbs(Path::new("x.ps1")), (false, true));
        assert_eq!(super::super::script_verbs(Path::new("x.exe")), (true, false));
        assert_eq!(super::super::script_verbs(Path::new("x.txt")), (false, false));
    }
    #[test]
    fn editor_gets_all_files_as_separate_arguments() {
        let paths = [PathBuf::from(r"C:\my project\a b.rs"), PathBuf::from(r"D:\ä & b\test;2.rs")];
        let cmd = code_command(Path::new("Code.exe"), &paths);
        assert!(cmd.get_args().eq(paths.iter().map(|p| p.as_os_str())));
    }
    #[test]
    fn terminal_keeps_special_characters_out_of_its_command_line() {
        let dir = Path::new(r"C:\my project\ä; new-tab & b");
        let cmd = term_command(Path::new("wt.exe"), dir);
        assert_eq!(cmd.get_current_dir(), Some(dir));
        assert!(cmd.get_args().eq(["-d", "."]));
    }
    #[test]
    fn location_target_covers_recent_home_and_search_items() {
        let hit = PathBuf::from(r"D:\Videos\clip 01.mkv");
        let root = Path::new(r"C:\");
        assert_eq!(location_target(root, std::slice::from_ref(&hit), true, false), Some(hit.clone()));
        assert_eq!(location_target(root, std::slice::from_ref(&hit), false, true), Some(hit.clone()));
        assert_eq!(location_target(Path::new(HOME), std::slice::from_ref(&hit), false, false), Some(hit.clone()));
        assert_eq!(location_target(Path::new(r"D:\Videos"), std::slice::from_ref(&hit), false, false), None);
        assert_eq!(location_target(root, &[hit.clone(), hit], true, true), None);
        let args = ["--new-window".to_string(), r#"/select,"D:\Videos\clip 01.mkv""#.to_string()];
        assert_eq!(crate::startup::parse_start_target(args.into_iter()), (PathBuf::from(r"D:\Videos"), Some("clip 01.mkv".into())));
    }
}
