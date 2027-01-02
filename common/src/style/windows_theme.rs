//! The Windows Colours switch shared by Quick Settings and the desktop's Night Light schedule.
use crate::reg;

const PERSONALIZE: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const APPS: &str = "AppsUseLightTheme";
const SYSTEM: &str = "SystemUsesLightTheme";

/// The live value, including changes not announced by the shell.
pub fn apps_light() -> bool {
    reg::get_dword(PERSONALIZE, APPS).unwrap_or(1) != 0
}

pub fn windows_light() -> [bool; 2] {
    [apps_light(), reg::get_dword(PERSONALIZE, SYSTEM).unwrap_or(1) != 0]
}

/// Ok(true) means the caller needs to broadcast on a worker thread.
pub fn set_light(light: bool) -> Result<bool, u32> {
    let before = [APPS, SYSTEM].map(|name| reg::get_dword(PERSONALIZE, name));
    change(before, light, |name, value| match value {
        Some(v) => reg::set_dword_err(PERSONALIZE, name, v),
        None => reg::delete_existing_value(PERSONALIZE, name).map(|_| ()),
    })
}

fn change(before: [Option<u32>; 2], light: bool, mut write: impl FnMut(&str, Option<u32>) -> Result<(), u32>) -> Result<bool, u32> {
    let want = Some(u32::from(light));
    let [apps, system] = before;
    if apps != want { write(APPS, want)?; }
    if system != want && let Err(e) = write(SYSTEM, want) {
        if apps != want { write(APPS, apps)?; }
        return Err(e);
    }
    Ok(before != [want; 2])
}

/// A hung window can hold up this broadcast. Never run it on the UI thread.
pub fn broadcast() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, windows_sys::w!("ImmersiveColorSet") as isize,
            SMTO_ABORTIFHUNG, 200, std::ptr::null_mut());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_redundant_writes_and_restores_even_an_absent_apps_value_on_failure() {
        assert_eq!(change([Some(1); 2], true, |_, _| panic!()), Ok(false));
        assert_eq!(change([Some(0), Some(1)], false, |key, value| {
            assert_eq!((key, value), (SYSTEM, Some(0)));
            Ok(())
        }), Ok(true));
        for old in [None, Some(1)] {
            let mut apps = old;
            let result = change([old, Some(1)], false, |key, value| {
                if key == SYSTEM { return Err(5); }
                apps = value;
                Ok(())
            });
            assert_eq!((result, apps), (Err(5), old));
        }
    }
}
