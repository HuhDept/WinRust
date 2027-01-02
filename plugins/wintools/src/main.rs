#![windows_subsystem = "windows"]
// wintools <notepad|calc|regedit|events|devices|disks|player|notify> [args]
// Small replacements of the Windows accessories, one exe. Nothing of Windows is replaced or hooked.
mod anim;
mod calc;
mod devices;
mod draw;
mod elevate;
mod disks;
mod events;
mod gui;
mod look_order;
mod notepad;
mod notify;
mod player;
mod redirect;
mod regedit;
mod regperm;
mod regsearch;
mod richedit;
mod theme;

/// Runs the test `name` once more in a process of its own, for what tests on other threads would disturb: true in that process.
#[cfg(test)]
fn alone(name: &str, env: &[(&str, &str)]) -> bool {
    const MARK: &str = "WINTOOLS_TEST_ALONE";
    if std::env::var_os(MARK).is_some() {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name])
        .env(MARK, "1")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains(" 1 passed;"), "{:?}\n{text}{}", out.status, String::from_utf8_lossy(&out.stderr));
    false
}

/// Order = icon resource ids 1.. in app.rc.
const TOOLS: [&str; 8] = ["notepad", "calc", "regedit", "events", "devices", "disks", "player", "notify"];

/// The app chooser keeps only a shortcut's target and drops its arguments, so picking
/// WinRust Notepad there runs `wintools.exe "<file>"` with no tool name. A first
/// argument that is an existing file opens in Notepad instead of showing the usage box.
fn bare_file(tool: &str, is_file: bool) -> Option<std::path::PathBuf> {
    if is_file && !TOOLS.contains(&tool) {
        Some(std::path::PathBuf::from(tool))
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Dispatch {
    Tool(String, Option<std::path::PathBuf>),
    PassThrough,
    PassThroughReg,
    Exit,
}

fn dispatch(
    tool: &str,
    rest: &[std::ffi::OsString],
    rest_strings: &[String],
    enabled: impl FnOnce() -> winrust_common::wintools::WtSelection,
    is_file: bool,
) -> Dispatch {
    // started by Windows in place of one of its own programs (IFEO): the first argument is that program
    if let Some(program) = redirect::program(tool) {
        let route_args: Vec<String>;
        let args = if elevate::is_relaunch(tool, rest_strings) {
            route_args = rest_strings.iter().filter(|a| !elevate::is_sentinel(a)).cloned().collect();
            &route_args[..]
        } else {
            rest_strings
        };
        match redirect::route_with(&program, args, enabled()) {
            redirect::To::Tool(t, f) => Dispatch::Tool(t.to_string(), f.map(Into::into)),
            redirect::To::Windows => Dispatch::PassThrough,
            redirect::To::Exit => Dispatch::Exit,
        }
    } else if redirect::is_reg_invocation(tool, rest_strings) {
        Dispatch::PassThroughReg
    } else if let Some(path) = bare_file(tool, is_file) {
        Dispatch::Tool("notepad".to_string(), Some(path))
    } else {
        let file = if elevate::is_relaunch(tool, rest_strings) {
            rest.iter().find(|a| a.to_str().is_none_or(|s| !elevate::is_sentinel(s)))
        } else {
            rest.first()
        }
        .map(std::path::PathBuf::from);
        Dispatch::Tool(tool.to_string(), file)
    }
}

fn main() {
    let _ = winrust_common::dpi::per_monitor_aware_v2();
    let mut args = std::env::args_os().skip(1);
    let tool = args.next().and_then(|a| a.into_string().ok()).unwrap_or_default();
    let rest: Vec<std::ffi::OsString> = args.collect();
    let mut rest_strings: Vec<String> = rest.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let (tool, file) = match dispatch(
        &tool,
        &rest,
        &rest_strings,
        winrust_common::wintools::load_beside_exe,
        std::path::Path::new(&tool).is_file(),
    ) {
        Dispatch::Tool(t, f) => (t, f),
        Dispatch::PassThrough => return redirect::pass_through(&tool),
        Dispatch::PassThroughReg => return redirect::pass_through_reg(),
        Dispatch::Exit => return,
    };
    if elevate::maybe_elevate(&tool, &rest_strings) {
        return;
    }
    elevate::strip_sentinel(&tool, &mut rest_strings);
    if let Some(i) = TOOLS.iter().position(|&t| t == tool) {
        gui::ICON.store(i + 1, std::sync::atomic::Ordering::Relaxed);
        // separate taskbar buttons, each with its own icon
        unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(gui::w(&format!("WinRust.{tool}")).as_ptr()) };
    }
    theme::load();
    match tool.as_str() {
        "notepad" => notepad::run(file),
        "calc" => calc::run(),
        "regedit" => regedit::run(),
        "events" => events::run(file),
        "devices" => devices::run(),
        "disks" => disks::run(),
        "player" => player::run(file),
        "notify" => notify::run(&rest_strings),
        _ => gui::info(std::ptr::null_mut(), winrust_common::tr!("wintools.wintools_notepad_calc_regedit_events_dev")),
    }
}

#[cfg(test)]
mod tests {
    use super::{Dispatch, bare_file, dispatch};
    use winrust_common::wintools::WtSelection;

    #[test]
    fn bare_existing_file_opens_in_notepad() {
        assert_eq!(bare_file("Dockerfile", true), Some(std::path::PathBuf::from("Dockerfile")));
        assert_eq!(bare_file(r"C:\notes\todo.txt", true), Some(std::path::PathBuf::from(r"C:\notes\todo.txt")));
    }

    #[test]
    fn tool_names_and_missing_files_stay_usage() {
        assert_eq!(bare_file("notepad", true), None);
        assert_eq!(bare_file("calc", true), None);
        assert_eq!(bare_file("no-such-file", false), None);
        assert_eq!(bare_file("", false), None);
    }

    #[test]
    fn elevated_regedit_relaunch_opens_wintools_instead_of_passing_through() {
        let run = |tool: &str, args: &[&str], sel: WtSelection| {
            let os: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
            let strings: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
            dispatch(tool, &os, &strings, || sel, false)
        };
        assert_eq!(run("regedit", &["--no-elevate"], WtSelection::ALL), Dispatch::Tool("regedit".into(), None));
        assert_eq!(run("regedit", &["/m", "--no-elevate"], WtSelection::ALL), Dispatch::Tool("regedit".into(), None));
        assert_eq!(run("regedit", &["--no-elevate", "/m"], WtSelection::ALL), Dispatch::Tool("regedit".into(), None));
        assert_eq!(run("regedit", &[], WtSelection::ALL), Dispatch::Tool("regedit".into(), None));
        assert_eq!(run(r"C:\Windows\regedit.exe", &[], WtSelection::ALL), Dispatch::Tool("regedit".into(), None));
        assert_eq!(run(r"C:\Windows\regedit.exe", &["/s", "a.reg"], WtSelection::ALL), Dispatch::PassThrough);
        assert_eq!(run("regedit", &["/s", "a.reg", "--no-elevate"], WtSelection::ALL), Dispatch::PassThrough);
        assert_eq!(run("regedit", &[], WtSelection::EMPTY), Dispatch::PassThrough);
        assert_eq!(run("regedit", &["--no-elevate"], WtSelection::EMPTY), Dispatch::PassThrough);
        assert_eq!(run("regedit.exe", &["--no-elevate"], WtSelection::ALL), Dispatch::PassThrough);
    }
}
