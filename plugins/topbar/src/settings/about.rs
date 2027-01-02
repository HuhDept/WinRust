//! Bar settings: what is installed, where the project lives and whether a newer release is out (#2484).

use super::*;
use winrust_common::install;

pub(super) const SECTION: usize = 11;
/// Posted to the window when the check for a newer release is over.
pub(super) const CHECKED: u32 = WM_APP + 87;

#[derive(Clone, Debug, PartialEq)]
enum Check {
    No,
    Busy,
    Done(Option<String>), // the newer release
    Failed(String),
}

static CHECK: std::sync::Mutex<Check> = std::sync::Mutex::new(Check::No);

fn check() -> std::sync::MutexGuard<'static, Check> {
    CHECK.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the check says, beside its row.
fn said(c: &Check) -> String {
    match c {
        Check::No => String::new(),
        Check::Busy => tr!("topbar.checking_for_updates").into(),
        Check::Done(None) => tr!("topbar.this_is_the_latest_version").into(),
        Check::Done(Some(v)) => trf!("topbar.update_available", v = v),
        Check::Failed(e) => e.clone(),
    }
}

/// Asks GitHub on a worker: the answer can take 15 seconds.
fn start(installed: Option<String>) {
    if std::mem::replace(&mut *check(), Check::Busy) == Check::Busy {
        return;
    }
    let h = WIN.get() as usize; // HWND is not Send
    crate::shared::spawn(move || {
        let found = install::check_latest_unelevated(installed.as_deref().unwrap_or_default());
        *check() = found.map_or_else(Check::Failed, Check::Done);
        unsafe { PostMessageW(h as HWND, CHECKED, 0, 0) };
    });
}

fn open_update_settings() {
    if let Some(exe) = crate::winrust_settings()
        && winrust_common::launch::executable_args(&exe, &["winrust"])
    {
        return;
    }
    let exe = {
        let u = install::updater_exe();
        if u.is_file() { u } else { install::self_exe() }
    };
    if exe.is_file() {
        unsafe { crate::elevate::runas(&exe.to_string_lossy(), "--updater") };
    } else {
        let url = format!("{}/latest", install::RELEASE_BASE);
        unsafe { crate::open(&wide(&url)) };
    }
}

pub(super) fn rows() -> Vec<Row> {
    let (installed, state) = (install::installed_version(), check().clone());
    let project = install::RELEASE_BASE.trim_end_matches("/releases");
    let version = installed.clone().unwrap_or_else(|| "-".into());
    let copied = tr!("topbar.copied");
    let mut v = vec![
        head("WinRust"),
        Row::new(tr!("topbar.installed_version"), Kind::Action, {
            let version = version.clone();
            move |_| if unsafe { super::hist::set_text(WIN.get(), &version) } { COPIED.set(Some(0)) }
        }).hint(if COPIED.get() == Some(0) { copied } else { &version }),
        Row::new(tr!("topbar.copy_icon_licenses"), Kind::Action, |_| {
            if unsafe { super::hist::set_text(WIN.get(), include_str!("../status/system-icons-NOTICES.txt")) } { COPIED.set(Some(1)) }
        }).hint(if COPIED.get() == Some(1) { copied } else { "" }),
        Row::new(tr!("topbar.the_project_on_github"), Kind::Action, move |_| unsafe { crate::open(&wide(project)) }).hint(project.trim_start_matches("https://")),
        Row::new(tr!("topbar.check_for_updates"), Kind::Action, move |_| start(installed.clone())).hint(said(&state)),
        Row::new(tr!("topbar.update_settings"), Kind::Action, |_| open_update_settings()).hint(install::update_mode_summary()),
    ];
    if let Check::Done(Some(new)) = state {
        v.push(Row::new(trf!("topbar.update_to", new = new), Kind::Action, |_| open_update_settings()));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_says_what_it_found() {
        assert!(said(&Check::No).is_empty());
        assert!(said(&Check::Done(Some("v9.9.9".into()))).contains("v9.9.9"));
        assert_eq!(said(&Check::Failed("offline".into())), "offline");
        assert_ne!(said(&Check::Busy), said(&Check::Done(None)));
    }

    #[test]
    fn the_section_is_the_last_one() {
        assert_eq!(sections().len(), SECTION + 1);
        let list = rows();
        assert_eq!(list.iter().filter(|r| r.live()).count(), 5); // includes Update settings policy row
        assert!(list.iter().any(|r| r.label == tr!("topbar.update_settings") && !r.hint.is_empty()));
    }
}
