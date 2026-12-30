//! Device Manager changes need administrator. Windows' own one (devmgmt.msc) starts with the rights of an administrator's
//! account, so ours asks for them when it opens. A standard account, or "No" at the prompt, gets the window as before.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevationType, TokenElevationTypeLimited};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

use crate::gui::w;

/// True for an administrator's process that UAC left without the rights: the only case where asking adds them.
/// A standard account would be asked for someone else's password, and an elevated process has them already.
fn limited(kind: TOKEN_ELEVATION_TYPE) -> bool { kind == TokenElevationTypeLimited }

fn token_kind() -> Option<TOKEN_ELEVATION_TYPE> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 { return None; }
        let (mut kind, mut len) = (0 as TOKEN_ELEVATION_TYPE, 0u32);
        let ok = GetTokenInformation(token, TokenElevationType, (&mut kind as *mut TOKEN_ELEVATION_TYPE).cast(), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut len);
        CloseHandle(token);
        (ok != 0).then_some(kind)
    }
}

/// Starts `tool` again as administrator. True when that copy started, so this one must end.
pub fn restarted(tool: &str) -> bool {
    if !token_kind().is_some_and(limited) { return false; }
    let Ok(exe) = std::env::current_exe() else { return false };
    let (verb, exe, tool) = (w("runas"), w(&exe.display().to_string()), w(tool));
    let code = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), exe.as_ptr(), tool.as_ptr(), std::ptr::null(), SW_SHOW) };
    code as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeFull};

    #[test]
    fn only_an_administrator_without_the_rights_is_asked() {
        assert!(limited(TokenElevationTypeLimited));
        assert!(!limited(TokenElevationTypeFull));
        assert!(!limited(TokenElevationTypeDefault)); // a standard account, or UAC off
    }
}
