//! Which taskbar buttons windows share. One button per app, but a generic host process (Store apps in
//! ApplicationFrameHost, java, python...) can host windows of several apps, so such a window is told apart by its
//! AppUserModelID instead of its executable alone (#90, #518).

/// A process that hosts windows of other apps.
pub(crate) fn is_host(exe: &str) -> bool {
    const HOSTS: [&str; 8] = [
        "applicationframehost.exe",
        "javaw.exe",
        "java.exe",
        "pythonw.exe",
        "python.exe",
        "mmc.exe",
        "rundll32.exe",
        "dllhost.exe",
    ];
    HOSTS.iter().any(|h| exe.rsplit('\\').next() == Some(*h))
}

/// The key windows of one button share. None = a button of its own.
pub(crate) fn group_key(exe: &str, aumid: &str) -> Option<String> {
    // a host process is shared by several apps, so only its windows that carry an app id can be grouped;
    // windows of an ordinary app belong together whether or not they have one
    if exe.is_empty() || (is_host(exe) && aumid.is_empty()) {
        return None;
    }
    Some(format!("{exe}|{aumid}"))
}


/// What left-clicking a grouped taskbar button should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupClickAction<T> {
    Default,
    Minimize(T),
    Focus(T),
}

/// Decides what left-clicking a grouped taskbar button does for the chosen `Opt::GroupClick` mode.
/// `mode`: 0 = default (preview/menu), 1 = last active (minimize when focused), 2 = last active (cycle when focused).
pub(crate) fn group_click_action<T: Copy + PartialEq>(
    mode: u32,
    wins: &[T],
    active_fg: Option<T>,
    last_active: Option<T>,
) -> GroupClickAction<T> {
    let Some(&fallback) = wins.first() else {
        return GroupClickAction::Default;
    };
    let target = last_active.filter(|w| wins.contains(w)).unwrap_or(fallback);
    match mode {
        1 => match active_fg.filter(|w| wins.contains(w)) {
            Some(fg) => GroupClickAction::Minimize(fg),
            None => GroupClickAction::Focus(target),
        },
        2 => match active_fg.and_then(|fg| wins.iter().position(|&w| w == fg)) {
            Some(i) => GroupClickAction::Focus(wins[(i + 1) % wins.len()]),
            None => GroupClickAction::Focus(target),
        },
        _ => GroupClickAction::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &str = r"c:\windows\system32\applicationframehost.exe";
    const NOTES: &str = "microsoft.microsoftstickynotes_8wekyb3d8bbwe!app";
    const CALC: &str = "microsoft.windowscalculator_8wekyb3d8bbwe!app";

    #[test]
    fn windows_of_one_store_app_group() {
        assert!(
            group_key(FRAME, NOTES).is_some(),
            "a hosted window with an app id can be grouped"
        );
        assert_eq!(group_key(FRAME, NOTES), group_key(FRAME, NOTES));
        assert_ne!(
            group_key(FRAME, NOTES),
            group_key(FRAME, CALC),
            "different Store apps stay apart"
        );
        assert_eq!(
            group_key(FRAME, ""),
            None,
            "a host window without an app id cannot be told from another app"
        );
    }

    #[test]
    fn ordinary_apps_group_by_executable() {
        let exe = r"c:\program files\brave\brave.exe";
        assert_eq!(group_key(exe, ""), group_key(exe, ""));
        assert_eq!(group_key(exe, ""), Some(format!("{exe}|")));
        assert_ne!(group_key(exe, ""), group_key(exe, "brave.profile1"));
        assert_eq!(group_key("", "x"), None);
    }

    #[test]
    fn group_click_modes_handle_focus_minimize_and_cycle() {
        let wins = [10u32, 20, 30];
        assert_eq!(group_click_action(0, &wins, None, Some(20)), GroupClickAction::Default);
        assert_eq!(group_click_action(99, &wins, None, Some(20)), GroupClickAction::Default);

        // Mode 1: Last active (minimize when focused)
        assert_eq!(group_click_action(1, &wins, None, Some(20)), GroupClickAction::Focus(20));
        assert_eq!(group_click_action(1, &wins, Some(999), Some(30)), GroupClickAction::Focus(30));
        assert_eq!(group_click_action(1, &wins, Some(20), Some(20)), GroupClickAction::Minimize(20));
        assert_eq!(group_click_action(1, &wins, None, Some(999)), GroupClickAction::Focus(10));

        // Mode 2: Last active (cycle when focused)
        assert_eq!(group_click_action(2, &wins, None, Some(20)), GroupClickAction::Focus(20));
        assert_eq!(group_click_action(2, &wins, Some(20), Some(20)), GroupClickAction::Focus(30));
        assert_eq!(group_click_action(2, &wins, Some(30), Some(30)), GroupClickAction::Focus(10));
        assert_eq!(group_click_action::<u32>(2, &[], None, None), GroupClickAction::Default);
    }
}
