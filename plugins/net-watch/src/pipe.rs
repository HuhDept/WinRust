//! The one-way pipe to the bar: once a second what the network events said, for one reader at a time.
use crate::{events, wide};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND, WriteFile};
use windows_sys::Win32::System::Pipes::*;
use winrust_common::netwatch::{HEAD, MAX, PIPE, encode};

/// A user's SID and nothing else, as it goes into the pipe's security.
pub fn is_user(sid: &str) -> bool {
    sid.starts_with("S-1-") && sid.len() < 190 && sid[4..].split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// `sid` may read, nobody else, and nobody over the network.
pub fn sddl(sid: &str) -> String {
    format!("D:P(D;;GA;;;NU)(A;;GR;;;{sid})")
}

pub struct Pipe(HANDLE);

impl Pipe {
    /// The error is Windows' own. The name being taken is one (another program's pipe, or a second service).
    pub fn new(sid: &str) -> Result<Pipe, u32> {
        if !is_user(sid) {
            return Err(ERROR_INVALID_SID);
        }
        unsafe {
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(&sddl(sid)).as_ptr(), 1, &mut sd, null_mut()) == 0 {
                return Err(GetLastError());
            }
            let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd, bInheritHandle: 0 };
            let room = (4 * (HEAD + 20 * MAX)) as u32;
            // the one instance there may be: nobody can add one of their own
            let h = CreateNamedPipeW(wide(PIPE).as_ptr(), PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, room, 0, 0, &sa);
            let e = GetLastError();
            LocalFree(sd);
            if h == INVALID_HANDLE_VALUE { Err(e) } else { Ok(Pipe(h)) }
        }
    }

    /// One reader after the other, for ever. Returns only when the pipe itself fails.
    pub fn serve(&self) -> u32 {
        loop {
            unsafe {
                if ConnectNamedPipe(self.0, null_mut()) == 0 {
                    match GetLastError() {
                        ERROR_PIPE_CONNECTED => {}
                        ERROR_NO_DATA => {
                            DisconnectNamedPipe(self.0); // it came and went
                            continue;
                        }
                        e => return e,
                    }
                }
                // a reader that does not read must not hold the service: a full pipe takes nothing then
                self.mode(PIPE_NOWAIT);
                if events::start() {
                    self.tell();
                }
                events::stop();
                self.mode(PIPE_WAIT);
                DisconnectNamedPipe(self.0);
            }
        }
    }

    unsafe fn mode(&self, wait: u32) {
        let m = PIPE_READMODE_BYTE | wait;
        unsafe { SetNamedPipeHandleState(self.0, &m, null(), null()) };
    }

    /// Until the reader has gone.
    fn tell(&self) {
        let mut since = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let ms = since.elapsed().as_millis() as u32;
            since = Instant::now();
            let news = encode(ms, events::take());
            let mut n = 0;
            let ok = unsafe { WriteFile(self.0, news.as_ptr(), news.len() as u32, &mut n, null_mut()) };
            if ok == 0 || n as usize != news.len() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sid_goes_into_the_pipes_security() {
        assert!(is_user("S-1-5-21-1-2-3-1001"));
        for bad in ["", "S-1-", "S-1-5-21)(A;;GA;;;WD", "WD", "S-1-5--21", "S-1-5-21 "] {
            assert!(!is_user(bad), "{bad}");
            assert_eq!(Pipe::new(bad).err(), Some(ERROR_INVALID_SID));
        }
        assert!(!sddl("S-1-5-21-1").contains("GW"));
    }
}
