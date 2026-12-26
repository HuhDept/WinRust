//! Replay only the Store tasks Explorer missed before the desktop handoff.
use super::{launch, same_session};
use crate::shell::log;
use std::{path::Path, thread, time::Duration};
use windows_sys::Win32::Foundation::REGDB_E_CLASSNOTREG;
use winrust_common::{apps, launch::executable_cmdline, proc, reg, startup::apps::{Task, is_on, tasks}};

const SPACING: Duration = Duration::from_millis(800);

pub(crate) fn enabled() -> Vec<Task> {
    tasks().into_iter().filter(|t| t.enabled).collect()
}

pub(crate) fn target(t: &Task) -> String {
    match &t.aumid {
        Some(id) => format!("{id} {}", t.args).trim_end().to_string(),
        None => t.command(),
    }
}

fn same_path(a: &str, b: &str) -> bool {
    a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
}

fn running(t: &Task, processes: &[(u32, String)]) -> bool {
    let name = t.exe.rsplit('\\').next().unwrap();
    processes.iter().any(|(pid, n)| n.eq_ignore_ascii_case(name) && same_session(*pid)
        && proc::exe_path(*pid).is_some_and(|p| same_path(&t.exe, &p)))
}

// Remove observed paths permanently, including one-shot tasks and apps the user closed.
pub(crate) fn observe(pending: &mut Vec<Task>, processes: &[(u32, String)]) {
    pending.retain(|t| !running(t, processes));
}

fn same_target(a: &Task, b: &Task) -> bool {
    match (&a.aumid, &b.aumid) {
        (Some(x), Some(y)) => x.eq_ignore_ascii_case(y),
        (None, None) => same_path(&a.exe, &b.exe) && a.args == b.args,
        _ => false,
    }
}

fn still_enabled(t: &Task) -> bool {
    reg::get_dword(&t.key, "State").is_some_and(is_on)
}

fn activate(mut attempt: impl FnMut() -> Result<u32, i32>, wait: impl FnOnce(Duration), needed: impl FnOnce() -> bool) {
    if attempt() == Err(REGDB_E_CLASSNOTREG) {
        // ShellAppRuntime can still be registering its classes at the first sign-in activation.
        wait(SPACING);
        if needed() { let _ = attempt(); }
    }
}

fn covered(t: &Task, path: &str, args: &str) -> bool {
    same_path(path, &t.exe) && (t.aumid.is_some() || args == t.args)
}

pub(crate) fn replay(commands: Vec<String>, mut pending: Vec<Task>) {
    let mut started = vec![];
    for c in commands {
        log(&format!("autostart fallback: {c}"));
        if let Some((path, args)) = launch(&c) {
            pending.retain(|t| !covered(t, &path, &args));
            started.push(path);
        }
        thread::sleep(SPACING);
    }
    let mut sent: Vec<&Task> = vec![];
    for t in &pending {
        if sent.iter().any(|s| same_target(s, t)) || !still_enabled(t) { continue; }
        // A previous Store task may use this same exe with a different app ID or command.
        if !started.iter().any(|p| same_path(p, &t.exe)) && running(t, &proc::list()) { continue; }
        started.push(t.exe.clone());
        sent.push(t);
        if let Some(id) = &t.aumid {
            activate(|| {
                let result = apps::activate_startup(id, &t.args);
                log(&format!("Store activate {id} -> {result:?}"));
                result
            }, thread::sleep, || still_enabled(t) && !running(t, &proc::list()));
        } else {
            let ok = executable_cmdline(Path::new(&t.exe), &t.args);
            log(&format!("Store helper {} -> {ok}", t.exe));
        }
        thread::sleep(SPACING);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: Option<&str>, exe: &str, args: &str) -> Task {
        Task { aumid: id.map(str::to_string), exe: exe.into(), args: args.into(), key: String::new(), enabled: true,
            full: String::new(), package: String::new(), title: String::new() }
    }

    #[test]
    fn dedup_uses_app_ids_and_full_helper_commands() {
        let app = task(Some("Family!Main"), r"C:\Pkg\App.exe", "--startup");
        assert_eq!(target(&app), "Family!Main --startup");
        assert!(same_target(&app, &task(Some("family!main"), "App.exe", "")));
        assert!(!same_target(&app, &task(Some("Family!Other"), &app.exe, "")));
        let helper = task(None, r"C:\Pkg\Tray.exe", r#"--name "A B""#);
        assert_eq!(target(&helper), r#""C:\Pkg\Tray.exe" --name "A B""#);
        assert!(covered(&app, "C:/Pkg/App.exe", ""));
        assert!(covered(&helper, &helper.exe, &helper.args));
        assert!(!covered(&helper, &helper.exe, "--other"));
        assert!(!covered(&helper, &helper.exe, ""));
        assert!(!covered(&app, r"C:\Other\App.exe", ""));
        assert!(same_target(&helper, &task(None, "c:/pkg/TRAY.exe", &helper.args)));
        assert!(!same_target(&helper, &task(None, &helper.exe, "--other")));
        assert!(!same_target(&helper, &task(None, r"C:\Other\Tray.exe", &helper.args)));
    }

    #[test]
    fn only_this_sessions_matching_exe_is_removed() {
        let pid = std::process::id();
        let path = proc::exe_path(pid).unwrap();
        let name = proc::exe_name(pid).unwrap();
        let mut tasks = vec![task(None, &path, ""), task(None, &format!(r"C:\Other\{name}"), "")];
        observe(&mut tasks, &[(u32::MAX, name.clone())]);
        assert_eq!(tasks.len(), 2);
        observe(&mut tasks, &[(pid, name)]);
        observe(&mut tasks, &[]);
        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].exe.starts_with(r"C:\Other"));
    }

    #[test]
    fn cold_runtime_retries_once_only_if_still_needed() {
        for (result, needed, expected) in [(Ok(123), true, 1), (Err(-1), true, 1),
            (Err(REGDB_E_CLASSNOTREG), false, 1), (Err(REGDB_E_CLASSNOTREG), true, 2)] {
            let mut calls = 0;
            let mut waited = false;
            activate(|| { calls += 1; result }, |delay| {
                assert_eq!(delay, Duration::from_millis(800));
                waited = true;
            }, || needed);
            assert_eq!(waited, result == Err(REGDB_E_CLASSNOTREG));
            assert_eq!(calls, expected);
        }
    }
}
