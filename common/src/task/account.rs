use windows_sys::Win32::{
    Security::{LookupAccountNameW, SID_NAME_USE},
    System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_INFO_CLASS, WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName},
};

pub fn session_sid(session: u32) -> Option<String> {
    name_sid(&wts_user(session)?)
}

/// "DOMAIN\user" of a session, straight from the terminal-services session table: no process list, no WMI, and it
/// answers in sessions where enumerating processes is restricted or the shell is not a process we know.
fn wts_user(session: u32) -> Option<String> {
    unsafe fn query(session: u32, class: WTS_INFO_CLASS) -> Option<String> {
        let mut buf: *mut u16 = std::ptr::null_mut();
        let mut len = 0u32;
        if unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, session, class, &mut buf, &mut len) } == 0 || buf.is_null() {
            return None;
        }
        let units = unsafe { std::slice::from_raw_parts(buf, (len / 2) as usize) };
        let s = String::from_utf16_lossy(&units[..units.iter().position(|&c| c == 0).unwrap_or(units.len())]);
        unsafe { WTSFreeMemory(buf as *mut core::ffi::c_void) };
        Some(s)
    }
    let name = unsafe { query(session, WTSUserName) }?;
    if name.is_empty() {
        return None;
    }
    let domain = unsafe { query(session, WTSDomainName) }.unwrap_or_default();
    Some(if domain.is_empty() { name } else { format!("{domain}\\{name}") })
}

/// The SID of an account name ("DOMAIN\user" or "user").
pub(super) fn name_sid(account: &str) -> Option<String> {
    let name: Vec<u16> = account.encode_utf16().chain([0]).collect();
    unsafe {
        let mut sid = [0u8; 68]; // SECURITY_MAX_SID_SIZE
        let mut len = sid.len() as u32;
        let mut domain = [0u16; 256];
        let mut dlen = domain.len() as u32;
        let mut kind: SID_NAME_USE = 0;
        let ok = LookupAccountNameW(std::ptr::null(), name.as_ptr(), sid.as_mut_ptr().cast(), &mut len, domain.as_mut_ptr(), &mut dlen, &mut kind);
        (ok != 0).then(|| sid_text(&sid))
    }
}

/// Decodes a SID as Windows lays one out in memory: 1 byte revision, 1 byte sub-authority count,
/// 6 bytes identifier authority big-endian, then `count` sub-authorities as little-endian u32.
/// The caller guarantees the buffer covers all of it; a `SECURITY_MAX_SID_SIZE` buffer always does.
pub fn sid_text(sid: &[u8]) -> String {
    let (revision, count) = (sid[0], sid[1] as usize);
    let mut authority = 0u64;
    for &b in &sid[2..8] {
        authority = authority << 8 | b as u64;
    }
    let mut s = format!("S-{revision}-{authority}");
    for chunk in sid[8..].chunks_exact(4).take(count) {
        let v = u32::from_le_bytes(chunk.try_into().unwrap());
        s.push('-');
        s.push_str(&v.to_string());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A SID buffer the way Windows writes one: revision, count, authority big-endian, sub-authorities little-endian.
    fn sid(revision: u8, authority: u64, subs: &[u32]) -> Vec<u8> {
        let mut v = vec![revision, subs.len() as u8];
        v.extend_from_slice(&authority.to_be_bytes()[2..]);
        for s in subs {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    /// The exact bytes GetTokenInformation and LookupAccountNameW hand back for two well-known SIDs.
    #[test]
    fn golden_bytes() {
        assert_eq!(sid_text(&[0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x12, 0x00, 0x00, 0x00]), "S-1-5-18");
        assert_eq!(
            sid_text(&[0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x20, 0x00, 0x00, 0x00, 0x20, 0x02, 0x00, 0x00]),
            "S-1-5-32-544"
        );
    }

    #[test]
    fn service_and_group_sids() {
        assert_eq!(sid_text(&sid(1, 5, &[18])), "S-1-5-18"); // SYSTEM
        assert_eq!(sid_text(&sid(1, 5, &[19])), "S-1-5-19"); // LOCAL SERVICE
        assert_eq!(sid_text(&sid(1, 5, &[20])), "S-1-5-20"); // NETWORK SERVICE
        assert_eq!(sid_text(&sid(1, 5, &[32, 544])), "S-1-5-32-544"); // Administrators
        assert_eq!(sid_text(&sid(1, 5, &[32, 545])), "S-1-5-32-545"); // Users
    }

    #[test]
    fn user_sid() {
        assert_eq!(
            sid_text(&sid(1, 5, &[21, 2424999217, 72997243, 2763689804, 1006])),
            "S-1-5-21-2424999217-72997243-2763689804-1006"
        );
    }

    #[test]
    fn authority_is_big_endian() {
        assert_eq!(sid_text(&sid(1, 0x010203040506, &[])), "S-1-1108152157446");
    }

    #[test]
    fn subauthorities_are_little_endian() {
        assert_eq!(sid_text(&sid(1, 5, &[0x12345678])), "S-1-5-305419896");
        assert_eq!(sid_text(&sid(1, 5, &[u32::MAX])), "S-1-5-4294967295");
    }

    #[test]
    fn short_and_empty_sids() {
        assert_eq!(sid_text(&sid(1, 5, &[])), "S-1-5");
        assert_eq!(sid_text(&sid(1, 0, &[])), "S-1-0");
    }

    #[test]
    fn padded_buffer_reads_only_the_real_sid() {
        // name_sid hands over a SECURITY_MAX_SID_SIZE buffer: zeros past the real SID must not leak into the text.
        let mut v = vec![0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x12, 0x00, 0x00, 0x00];
        v.resize(68, 0);
        assert_eq!(sid_text(&v), "S-1-5-18");
    }
}
