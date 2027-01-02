//! What Windows knows about the signed-in user: display name, e-mail and account picture.
//!
//! `USERNAME` and the profile folder are not the display name: for a Microsoft account Windows cuts both to the first
//! five letters of the e-mail address, so "Ada Lovelace" would read "adalo".
use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree},
    NetworkManagement::NetManagement::{NetApiBufferFree, NetUserGetInfo, USER_INFO_10},
    Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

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

/// The Microsoft account e-mail, or None for a local or domain account. Windows keeps the signed-in identities as
/// subkeys named by their e-mail address. Asked once.
pub fn email() -> Option<&'static str> {
    static EMAIL: OnceLock<Option<String>> = OnceLock::new();
    EMAIL.get_or_init(|| pick_email(crate::reg::subkeys(IDENTITY_KEY))).as_deref()
}

const IDENTITY_KEY: &str = r"HKCU\Software\Microsoft\IdentityCRL\UserExtendedProperties";

fn pick_email(keys: Vec<String>) -> Option<String> {
    keys.into_iter().map(|k| k.trim().to_string()).find(|k| looks_like_email(k))
}

/// A plain address check: the key names in IdentityCRL are e-mail addresses, but other entries can sit beside them.
fn looks_like_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The signed-in account's picture as Windows stores it, largest first, or None when the account has no picture.
/// Windows lists the sizes under HKLM\...\AccountPicture\Users\<the account's SID>. Asked once.
pub fn picture_path() -> Option<&'static Path> {
    static PICTURE: OnceLock<Option<PathBuf>> = OnceLock::new();
    PICTURE
        .get_or_init(|| {
            let key = format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{}", current_sid()?);
            ["Image192", "Image96", "Image64", "Image48", "Image32"].iter().find_map(|size| {
                let path = crate::reg::get_text(&key, size)?;
                let path = path.trim();
                (!path.is_empty()).then(|| PathBuf::from(path))
            })
        })
        .as_deref()
}

fn current_sid() -> Option<String> {
    let mut token = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut buf = [0u64; 64];
    let mut need = 0u32;
    let mut sid = null_mut();
    let read = unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, &mut need) } != 0;
    let sid = if read && unsafe { ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut sid) } != 0 {
        let len = (0..).take_while(|&i| unsafe { *sid.add(i) } != 0).count();
        let text = unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(sid, len)) };
        unsafe { LocalFree(sid as _) };
        Some(text)
    } else {
        None
    };
    unsafe { CloseHandle(token) };
    sid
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

    #[test]
    fn the_email_is_the_identity_key_that_looks_like_an_address() {
        let keys = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_email(keys(&["not-an-email", "Ada.Lovelace@example.com"])).as_deref(), Some("Ada.Lovelace@example.com"));
        assert_eq!(pick_email(keys(&["@example.com", "ada@", "ada@.example.com", "two words@example.com"])), None);
        assert_eq!(pick_email(vec![]), None);
    }

    #[test]
    fn account_details_never_panic() {
        let _ = email();
        let _ = picture_path();
        assert!(current_sid().is_some_and(|s| s.starts_with("S-1-")));
    }
}
