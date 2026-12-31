//! The name of the signed-in user as Windows shows it.
//!
//! `USERNAME` and the profile folder are not it: for a Microsoft account Windows cuts both to the first five letters of
//! the e-mail address, so "Ada Lovelace" would read "adalo".
use std::{ptr::null, sync::OnceLock};
use windows_sys::Win32::NetworkManagement::NetManagement::{NetApiBufferFree, NetUserGetInfo, USER_INFO_10};

#[link(name = "secur32")]
unsafe extern "system" {
    fn GetUserNameExW(format: i32, name: *mut u16, len: *mut u32) -> u8;
}

/// "Ada Lovelace", or the user name for an account without a full name. Asked once.
pub fn display_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let user = std::env::var("USERNAME").unwrap_or_default();
        pick([sign_in_name(), local_full_name(&user)], user)
    })
}

/// The first name that says something.
fn pick(full: [Option<String>; 2], user: String) -> String {
    full.into_iter().flatten().map(|n| n.trim().to_string()).find(|n| !n.is_empty()).unwrap_or(user)
}

fn sign_in_name() -> Option<String> {
    let mut b = [0u16; 256];
    let mut n = b.len() as u32;
    let ok = unsafe { GetUserNameExW(3 /* NameDisplay */, b.as_mut_ptr(), &mut n) } != 0;
    ok.then(|| String::from_utf16_lossy(&b[..(n as usize).min(b.len())]))
}

/// The full name in this PC's user list: `GetUserNameExW` promises a display name for domain accounts only.
fn local_full_name(user: &str) -> Option<String> {
    if user.is_empty() {
        return None;
    }
    let user: Vec<u16> = user.encode_utf16().chain([0]).collect();
    let mut info: *mut u8 = std::ptr::null_mut();
    unsafe {
        let found = NetUserGetInfo(null(), user.as_ptr(), 10, &mut info) == 0 && !info.is_null();
        let name = found.then(|| (*info.cast::<USER_INFO_10>()).usri10_full_name).filter(|p| !p.is_null()).map(|p| {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        });
        if !info.is_null() {
            NetApiBufferFree(info.cast());
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_full_name_wins_over_the_short_user_name() {
        let s = |t: &str| Some(t.to_string());
        assert_eq!(pick([s("Ada Lovelace"), s("Other")], "adalo".into()), "Ada Lovelace");
        assert_eq!(pick([None, s(" Ada Lovelace ")], "adalo".into()), "Ada Lovelace");
        assert_eq!(pick([s(" "), s("")], "adalo".into()), "adalo");
        assert_eq!(pick([None, None], "adalo".into()), "adalo");
    }

    #[test]
    fn an_account_always_has_some_name() {
        assert!(std::env::var("USERNAME").is_err() || !display_name().is_empty());
        assert_eq!(local_full_name(""), None);
        assert_eq!(local_full_name("no such user here"), None);
    }
}
