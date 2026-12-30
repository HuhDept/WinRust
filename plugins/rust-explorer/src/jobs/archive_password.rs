//! Native masked credential prompt. Passwords are kept only for the current attempt.
use std::{ffi::c_void, ptr::{null, null_mut}};
use winrust_common::t;

#[repr(C)]
struct CredUiInfo {
    size: u32,
    parent: *mut c_void,
    message: *const u16,
    caption: *const u16,
    banner: *mut c_void,
}

#[link(name = "credui")]
unsafe extern "system" {
    fn CredUIPromptForCredentialsW(info: *const CredUiInfo, target: *const u16,
        reserved: *mut c_void, error: u32, user: *mut u16, user_len: u32,
        password: *mut u16, password_len: u32, save: *mut i32, flags: u32) -> u32;
}

pub(super) fn prompt(parent: isize, retry: bool) -> Option<String> {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let caption = wide(t!("Пароль архива", "Archive password"));
    let message = wide(if retry { t!("Неверный пароль. Повторите ввод.", "Incorrect password. Try again.") }
        else { t!("Введите пароль для распаковки архива.", "Enter the password to extract the archive.") });
    let target = wide("WinRust archive extraction");
    let info = CredUiInfo { size: size_of::<CredUiInfo>() as u32, parent: parent as _, message: message.as_ptr(), caption: caption.as_ptr(), banner: null_mut() };
    let mut user = [0u16; 128];
    let mut password = [0u16; 256];
    let mut save = 0;
    // Generic credentials, always show, do not persist, exclude certificates.
    let result = unsafe { CredUIPromptForCredentialsW(&info, target.as_ptr(), null_mut(), 0,
        user.as_mut_ptr(), user.len() as u32, password.as_mut_ptr(), password.len() as u32,
        &mut save, 0x40000 | 0x80 | 0x2 | 0x8) };
    let value = (result == 0).then(|| String::from_utf16_lossy(&password[..password.iter().position(|&c| c == 0).unwrap_or(password.len())]));
    password.fill(0);
    value
}

pub(super) fn password_error(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    ["password", "passphrase", "encrypted", "decrypt", "checksum verification failed"].iter().any(|s| e.contains(s))
}

#[cfg(test)]
mod tests {
    use super::password_error;
    #[test]
    fn distinguishes_password_errors() {
        assert!(password_error("Incorrect passphrase"));
        assert!(!password_error("Access denied"));
    }
}
