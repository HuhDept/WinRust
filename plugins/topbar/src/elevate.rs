//! Elevation asked for from the bar. The bar runs elevated, so its own `runas` shows no UAC prompt, and a program planted
//! behind a user-writable shortcut would get admin rights silently. A copy of the bar with the desktop user's token asks
//! instead: Windows then always shows the prompt.

use super::*;

const FLAG: &str = "--runas";

/// Runs `file` with its command line `args` as administrator, after the UAC prompt (or directly with the
/// unsplit elevated desktop token when UAC is disabled / built-in Admin Approval Mode is off).
pub(crate) unsafe fn runas(file: &str, args: &str) {
    AllowSetForegroundWindow(u32::MAX); // else the prompt only flashes behind other windows
    // Never fall back to the bar's own `runas` (silent elevation under UAC) or `runas /trustlevel:0x20000`
    // (crippled Basic User token that cannot elevate): `session_user_args` uses a clean session token only.
    if let Ok(me) = std::env::current_exe() {
        winrust_common::launch::session_user_args(&me, &child_args(file, args));
    }
}

fn child_args<'a>(file: &'a str, args: &'a str) -> [&'a str; 3] {
    [FLAG, file, args]
}

fn parse(mut argv: impl Iterator<Item = std::ffi::OsString>) -> Option<(String, String)> {
    if argv.next()? != FLAG { return None; }
    let file = argv.next()?.into_string().ok()?;
    Some((file, argv.next().unwrap_or_default().into_string().ok()?))
}

fn optional_args(args: &str) -> Option<Vec<u16>> {
    (!args.is_empty()).then(|| wide(args))
}

/// The copy's side (`topbar --runas <file> <args>`): false when this process was not started for it.
pub(crate) fn run_child() -> bool {
    let Some((file, args)) = parse(std::env::args_os().skip(1)) else { return false };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if file.starts_with("shell:") {
            // a Store app has no file to run: its shell item's own verb
            fly::Launcher::invoke_packaged(&file);
        } else {
            let file_w = wide(&file);
            let args_w = optional_args(&args);
            let args_ptr = args_w.as_ref().map_or(null(), |a| a.as_ptr());
            ShellExecuteW(null_mut(), wide("runas").as_ptr(), file_w.as_ptr(), args_ptr, null(), SW_SHOWNORMAL);
        }
    }
    true
}

#[test]
fn the_copy_reads_back_what_the_bar_asked_for() {
    // the same quoting rules as std's parser: spaces, quotes and trailing backslashes survive
    let argv = |v: &[&str]| parse(v.iter().map(std::ffi::OsString::from));
    assert_eq!(argv(&["--runas", r"C:\a b\x.exe", "-w new"]), Some((r"C:\a b\x.exe".into(), "-w new".into())));
    assert_eq!(argv(&["--runas", "x.exe"]), Some(("x.exe".into(), String::new())));
    assert_eq!(argv(&["--shot", "x.exe"]), None);
    assert_eq!(child_args("x.exe", r#"-p "a b""#), ["--runas", "x.exe", r#"-p "a b""#]);
    assert_eq!(argv(&child_args("x.exe", r#"-p "a b""#)), Some(("x.exe".into(), r#"-p "a b""#.into())));
    assert_eq!(optional_args(""), None);
    assert_eq!(optional_args("-w new"), Some(wide("-w new")));
}
