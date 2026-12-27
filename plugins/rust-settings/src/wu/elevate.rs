//! Installing with administrator rights from a window without them: Windows asks the user, then a second
//! `rust-settings.exe --wu-install` installs and sends what became of each update back through a pipe.
use super::{Found, Outcome, Results, Which};
use std::{
    io::{Read, Write},
    os::windows::{fs::OpenOptionsExt, io::{FromRawHandle, OwnedHandle}},
    ptr::{null, null_mut},
};
use windows::core::HRESULT;
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION},
    System::{
        Pipes::{CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE},
        Threading::{INFINITE, WaitForSingleObject},
    },
    UI::{
        Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn pipe_path(id: u32) -> String {
    format!(r"\\.\pipe\WinRust.Settings.WU.{id}")
}

fn last_error() -> HRESULT {
    HRESULT::from_win32(unsafe { GetLastError() })
}

/// The end of the pipe that this window reads. Its buffer holds the whole answer, so the helper never waits for a reader.
fn listen(id: u32) -> Result<std::fs::File, HRESULT> {
    unsafe {
        let h = CreateNamedPipeW(wide(&pipe_path(id)).as_ptr(), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, 1, 0, 1 << 20, 0, null());
        if h == INVALID_HANDLE_VALUE { Err(last_error()) } else { Ok(OwnedHandle::from_raw_handle(h).into()) }
    }
}

/// Installs through the helper; blocks until it is done. A "No" to Windows' question comes back as its error code.
pub fn install(which: Which, optional: &[String]) -> Result<Results, HRESULT> {
    let id = std::process::id();
    let mut pipe = listen(id)?;
    let me = std::env::current_exe().map_err(|_| last_error())?;
    // ids are GUIDs: nothing to quote
    let args = format!("--wu-install {id} {} {}", word(which), optional.join(" "));
    let (verb, exe, args) = (wide("runas"), wide(&me.to_string_lossy()), wide(&args));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        (info.hwnd, info.lpVerb, info.lpFile, info.lpParameters, info.nShow) = (null_mut(), verb.as_ptr(), exe.as_ptr(), args.as_ptr(), SW_SHOWNORMAL);
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(last_error());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        CloseHandle(info.hProcess);
    }
    // the helper has ended: what it wrote waits in the pipe, and nothing is there if it died
    let mut text = Vec::new();
    let _ = pipe.read_to_end(&mut text);
    decode(&String::from_utf8_lossy(&text)).unwrap_or(Err(HRESULT(0)))
}

/// `rust-settings.exe --wu-install <pipe> <which> [ids]`: the helper. Returns the exit code.
pub fn run_cli(args: &[String]) -> i32 {
    let [id, which, optional @ ..] = args else { return 2 };
    let (Ok(id), Some(which)) = (id.parse(), [Which::Available, Which::Picked, Which::All].into_iter().find(|w| word(*w) == which)) else { return 2 };
    // whoever made the pipe learns who writes, but cannot act with these rights
    let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(pipe_path(id)) else { return 1 };
    let r = super::run(which, optional).map_err(|e| e.code());
    if pipe.write_all(encode(&r).as_bytes()).is_ok() { 0 } else { 1 }
}

fn word(w: Which) -> &'static str {
    match w {
        Which::Available => "available",
        Which::Picked => "picked",
        Which::All => "all",
    }
}

/// One line per update, or `error` and the code; `end` tells a whole answer from a cut one.
fn encode(r: &Result<Results, HRESULT>) -> String {
    let mut s = String::new();
    match r {
        Err(e) => s += &format!("error\t{}\n", e.0),
        Ok(list) => {
            for (f, o) in list {
                let (kind, code) = match o {
                    Outcome::Installed => ("installed", 0),
                    Outcome::Restart => ("restart", 0),
                    Outcome::NotDownloaded(c) => ("download", c.0),
                    Outcome::Failed(c) => ("failed", c.0),
                };
                s += &format!("{kind}\t{code}\t{}\t{}\t{}\t{}\n", f.id, f.optional, f.driver, f.title.replace(['\t', '\r', '\n'], " "));
            }
        }
    }
    s + "end\n"
}

fn decode(s: &str) -> Option<Result<Results, HRESULT>> {
    let mut list = Vec::new();
    for line in s.strip_suffix("end\n")?.lines() {
        let v: Vec<&str> = line.splitn(6, '\t').collect();
        let code = HRESULT(v.get(1)?.parse().ok()?);
        let outcome = match v[0] {
            "error" => return Some(Err(code)),
            "installed" => Outcome::Installed,
            "restart" => Outcome::Restart,
            "download" => Outcome::NotDownloaded(code),
            "failed" => Outcome::Failed(code),
            _ => return None,
        };
        let [_, _, id, optional, driver, title] = v[..] else { return None };
        list.push((Found { id: id.into(), title: title.into(), optional: optional == "true", driver: driver == "true" }, outcome));
    }
    Some(Ok(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Results {
        let u = |id: &str, title: &str, optional: bool| Found { id: id.into(), title: title.into(), optional, driver: optional };
        vec![
            (u("a", "Update\t(KB1)", false), Outcome::Installed),
            (u("b", "Обновление (KB2)", false), Outcome::Restart),
            (u("c", "Driver", true), Outcome::NotDownloaded(HRESULT(0x8024_402C_u32 as i32))),
            (u("d", "Driver 2", true), Outcome::Failed(HRESULT(0x8024_200B_u32 as i32))),
        ]
    }

    fn plain(r: Option<Result<Results, HRESULT>>) -> Vec<(String, String, bool, bool, Outcome)> {
        r.unwrap().unwrap().into_iter().map(|(f, o)| (f.id, f.title, f.optional, f.driver, o)).collect()
    }

    #[test]
    fn the_answer_of_the_helper_survives_the_trip() {
        let back = plain(decode(&encode(&Ok(sample()))));
        assert_eq!(back[0], ("a".into(), "Update (KB1)".into(), false, false, Outcome::Installed));
        assert_eq!(back[1..], plain(Some(Ok(sample())))[1..]);
        assert_eq!(decode(&encode(&Err(HRESULT(-5)))).unwrap().err(), Some(HRESULT(-5)));
        assert!(decode(&encode(&Ok(Vec::new()))).unwrap().unwrap().is_empty());
    }

    #[test]
    fn a_cut_or_foreign_answer_is_refused() {
        let s = encode(&Ok(sample()));
        assert!(decode("").is_none() && decode(&s[..s.len() - 6]).is_none() && decode("what\t1\nend\n").is_none());
    }

    #[test]
    fn the_pipe_keeps_the_answer_after_the_helper_has_gone() {
        let id = u32::MAX - 7; // no process has this id
        let mut pipe = listen(id).unwrap();
        assert!(listen(id).is_err(), "nobody else can answer in its place");
        let sent = encode(&Ok((0..200).flat_map(|_| sample()).collect()));
        std::fs::OpenOptions::new().write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(pipe_path(id)).unwrap().write_all(sent.as_bytes()).unwrap();
        let mut got = String::new();
        let _ = pipe.read_to_string(&mut got);
        assert_eq!(got.len(), sent.len());
        assert_eq!(decode(&got).unwrap().unwrap().len(), 800);
    }
}
