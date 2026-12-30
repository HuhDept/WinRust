//! Which apps use the network. Windows tells that only to administrators and to services, so WinRust's own small service
//! (plugins/net-watch) listens and tells the numbers, while the panel is open. Without the service there is no list.

use super::*;
use std::collections::HashMap;
use std::io::Read;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING, SECURITY_ANONYMOUS, SECURITY_SQOS_PRESENT};
use windows_sys::Win32::System::Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW};
use winrust_common::netwatch as news;

#[derive(Clone, PartialEq, Debug)]
pub(in crate::fly) struct AppRate { pub(in crate::fly) exe: String, pub(in crate::fly) down: u64, pub(in crate::fly) up: u64 }

static ON: AtomicBool = AtomicBool::new(false);
static READER: AtomicBool = AtomicBool::new(false); // one at a time
static LIST: Mutex<Vec<AppRate>> = Mutex::new(Vec::new());

/// Whether the service runs; the panel has no list otherwise. The answer is kept for a moment: a frame asks several times.
pub(super) fn allowed() -> bool {
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if PREVIEW.load(Relaxed) { return true; }
    let mut last = LAST.lock().unwrap();
    if let Some((_, yes)) = last.filter(|(at, _)| at.elapsed().as_secs() < 5) { return yes; }
    let yes = winrust_common::svc::pid(news::SERVICE).is_some();
    *last = Some((Instant::now(), yes));
    yes
}

pub(super) fn list() -> Option<Vec<AppRate>> { allowed().then(|| LIST.lock().unwrap().clone()) }

/// The panel opens or closes. The service tells something every second, so that the reader sees it within one.
pub(super) fn watch(on: bool) {
    if on && !allowed() || ON.swap(on, Relaxed) == on || !on { return; }
    LIST.lock().unwrap().clear();
    if !READER.swap(true, Relaxed) {
        crate::shared::spawn(|| {
            while ON.load(Relaxed) {
                if listen().is_none() { break; }
            }
            READER.store(false, Relaxed);
        });
    }
}

/// Reads until the panel closes (Some: it was opened again meanwhile) or the service goes.
fn listen() -> Option<()> {
    let mut f = connect()?;
    while ON.load(Relaxed) {
        let mut h = [0u8; news::HEAD];
        f.read_exact(&mut h).ok()?;
        let (ms, len) = news::head(&h)?;
        let mut body = vec![0u8; len];
        f.read_exact(&mut body).ok()?;
        show(busiest(news::rows(&body), ms as f64 / 1000.0, exe_of_pid));
    }
    Some(())
}

/// The service's pipe, when it is really the service that made it. It learns nothing about who reads.
fn connect() -> Option<std::fs::File> {
    let name = wide(news::PIPE);
    unsafe {
        WaitNamedPipeW(name.as_ptr(), 1500); // the one before may be on its way out
        let h = CreateFileW(name.as_ptr(), GENERIC_READ, 0, null(), OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS, null_mut());
        if h == INVALID_HANDLE_VALUE { return None; }
        let f = std::fs::File::from_raw_handle(h as _);
        let mut pid = 0;
        (GetNamedPipeServerProcessId(f.as_raw_handle() as _, &mut pid) != 0 && winrust_common::svc::pid(news::SERVICE) == Some(pid)).then_some(f)
    }
}

/// The busiest programs of `bytes`, counted over `secs`; the processes of one program are added up.
fn busiest(bytes: Vec<news::Row>, secs: f64, exe: impl Fn(u32) -> String) -> Vec<AppRate> {
    let mut by: HashMap<String, (u64, u64)> = HashMap::new();
    for news::Row { pid, down, up } in bytes {
        let path = exe(pid);
        if path.is_empty() { continue; }
        let at = by.entry(path).or_default();
        *at = (at.0 + down, at.1 + up);
    }
    let per = |b: u64| (b as f64 / secs.max(0.1)) as u64;
    let mut v: Vec<_> = by.into_iter().map(|(exe, (d, u))| AppRate { exe, down: per(d), up: per(u) }).filter(|a| a.down + a.up > 0).collect();
    v.sort_by(|a, b| (b.down + b.up).cmp(&(a.down + a.up)).then_with(|| a.exe.cmp(&b.exe)));
    v.truncate(APPS);
    v
}

fn show(now: Vec<AppRate>) {
    let mut list = LIST.lock().unwrap();
    // an app that pauses for a second stays, or the rows would jump about
    let mut rest: Vec<AppRate> = list.iter().filter(|a| a.down + a.up > 0 && !now.iter().any(|n| n.exe == a.exe)).map(|a| AppRate { down: 0, up: 0, ..a.clone() }).collect();
    *list = now;
    rest.truncate(APPS - list.len());
    list.extend(rest);
}

fn exe_of_pid(pid: u32) -> String {
    unsafe {
        let p = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if p.is_null() { return String::new(); }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(p);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&b[..n as usize]) }
    }
}

pub(super) fn sample() {
    let win = std::env::var("SystemRoot").unwrap_or_default();
    let app = |exe: &str, down, up| AppRate { exe: format!(r"{win}\{exe}"), down, up };
    *LIST.lock().unwrap() = vec![app(r"explorer.exe", 3_900_000, 210_000), app(r"System32\notepad.exe", 1_250_000, 48_000), app(r"System32\mspaint.exe", 96_000, 380_000), app(r"regedit.exe", 12_000, 3_000), app(r"System32\cmd.exe", 0, 900)];
}

#[test]
fn the_processes_of_an_app_are_one_row() {
    let m = [(1, 4000, 0), (2, 2000, 1000), (3, 9000, 0), (4, 5, 5)].map(|(pid, down, up)| news::Row { pid, down, up }).to_vec();
    let v = busiest(m, 2.0, |p| match p { 1 | 2 => "a.exe".into(), 3 => "b.exe".into(), _ => String::new() });
    assert_eq!(v, [AppRate { exe: "b.exe".into(), down: 4500, up: 0 }, AppRate { exe: "a.exe".into(), down: 3000, up: 500 }]);
}

/// Needs the installed service: `topbar-*.exe live_app_list --ignored`. Prints numbers only, never which app.
#[test]
#[ignore = "listens to the network stack of the whole PC for a few seconds; needs the WinRustNet service"]
fn live_app_list() {
    assert!(allowed(), "the service does not run");
    watch(true);
    let t = Instant::now();
    let mut seen = 0;
    while t.elapsed().as_secs() < 8 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        seen = seen.max(list().unwrap().iter().filter(|a| a.down + a.up > 0).count());
    }
    watch(false);
    println!("{seen} apps at once");
    assert!(seen > 0);
}
