//! Which apps use the network, from the events of Windows' network stack. They are asked for only while the panel is
//! open, and only an administrator's program gets them.

use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::Instant;
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::core::GUID;

const NAME: &str = "WinRust network panel";
const PROVIDER: GUID = GUID::from_u128(0x7DD42A49_5329_4832_8DFD_43D979153A88); // Microsoft-Windows-Kernel-Network

#[derive(Clone, PartialEq, Debug)]
pub(in crate::fly) struct AppRate { pub(in crate::fly) exe: String, pub(in crate::fly) down: u64, pub(in crate::fly) up: u64 }

type Bytes = HashMap<u32, (u64, u64)>; // by process

static ON: AtomicBool = AtomicBool::new(false);
static SESSION: AtomicU64 = AtomicU64::new(0);
static LOCK: Mutex<()> = Mutex::new(()); // one start or stop at a time
static BYTES: Mutex<Option<(Instant, Bytes)>> = Mutex::new(None);
static LIST: Mutex<Vec<AppRate>> = Mutex::new(Vec::new());

/// Whether this program may see them; the panel has no list otherwise.
pub(super) fn allowed() -> bool {
    static YES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    PREVIEW.load(Relaxed) || *YES.get_or_init(|| unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 })
}

pub(super) fn list() -> Option<Vec<AppRate>> { allowed().then(|| LIST.lock().unwrap().clone()) }

/// Starts or stops listening, on a worker.
pub(super) fn watch(on: bool) {
    if !allowed() || ON.swap(on, Relaxed) == on { return; }
    crate::shared::spawn(move || {
        let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if ON.load(Relaxed) != on { return; } // it was changed back meanwhile
        LIST.lock().unwrap().clear();
        *BYTES.lock().unwrap() = on.then(|| (Instant::now(), Bytes::new()));
        unsafe { if on { start() } else { stop() } }
    });
}

/// The properties Windows wants for a session, with room for its name behind them.
unsafe fn props() -> Vec<u64> {
    let size = size_of::<EVENT_TRACE_PROPERTIES>() + 2 * (NAME.len() + 1);
    let mut v = vec![0u64; size.div_ceil(8)];
    let p = &mut *(v.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
    p.Wnode.BufferSize = (v.len() * 8) as u32;
    p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.Wnode.ClientContext = 1;
    p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.FlushTimer = 1; // second
    p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    v
}

unsafe fn stop() {
    let mut p = props();
    // by its name: also one that a bar which crashed left behind
    ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, wide(NAME).as_ptr(), p.as_mut_ptr() as _, EVENT_TRACE_CONTROL_STOP);
    SESSION.store(0, Relaxed);
}

unsafe fn start() {
    stop();
    let (mut p, mut h) = (props(), CONTROLTRACE_HANDLE { Value: 0 });
    if StartTraceW(&mut h, wide(NAME).as_ptr(), p.as_mut_ptr() as _) != 0 { return; }
    SESSION.store(h.Value, Relaxed);
    if EnableTraceEx2(h, &PROVIDER, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION as u8, 0, 0, 0, null()) != 0 { return stop(); }
    // reads until the session is stopped
    crate::shared::spawn(|| {
        let mut name = wide(NAME);
        let mut log: EVENT_TRACE_LOGFILEW = zeroed();
        log.LoggerName = name.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(event);
        let h = OpenTraceW(&mut log);
        if h.Value != u64::MAX {
            ProcessTrace(&h, 1, null(), null());
            CloseTrace(h);
        }
    });
}

unsafe extern "system" fn event(e: *mut EVENT_RECORD) {
    let e = &*e;
    if e.UserData.is_null() { return; }
    let data = std::slice::from_raw_parts(e.UserData as *const u8, e.UserDataLength as usize);
    if let Some((pid, bytes, down)) = traffic(e.EventHeader.EventDescriptor.Id, data)
        && let Some((_, m)) = BYTES.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
    {
        let at = m.entry(pid).or_default();
        if down { at.0 += bytes } else { at.1 += bytes }
    }
}

/// The process, the bytes and whether they came in. None for other events and for talk within this PC.
fn traffic(id: u16, d: &[u8]) -> Option<(u32, u64, bool)> {
    let (v6, down) = match id {
        10 | 42 => (false, false), // sent over TCP, UDP
        11 | 43 => (false, true),
        26 | 58 => (true, false),
        27 | 59 => (true, true),
        _ => return None,
    };
    let n = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let home = if v6 { d.get(8..24)? == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1] } else { *d.get(8)? == 127 };
    (!home).then_some((n(0)?, n(4)? as u64, down))
}

/// The busiest programs of `bytes`, counted over `secs`; the processes of one program are added up.
fn busiest(bytes: Bytes, secs: f64, exe: impl Fn(u32) -> String) -> Vec<AppRate> {
    let mut by: HashMap<String, (u64, u64)> = HashMap::new();
    for (pid, (down, up)) in bytes {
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

/// Once a second: what came since the last look.
pub(super) fn read() {
    let (secs, bytes) = {
        let mut b = BYTES.lock().unwrap_or_else(|e| e.into_inner());
        let Some((since, m)) = b.as_mut() else { return };
        (std::mem::replace(since, Instant::now()).elapsed().as_secs_f64(), std::mem::take(m))
    };
    let now = busiest(bytes, secs, exe_of_pid);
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
fn an_event_says_who_and_how_much() {
    let mut d = [0u8; 20];
    d[..4].copy_from_slice(&77u32.to_le_bytes());
    d[4..8].copy_from_slice(&1500u32.to_le_bytes());
    d[8..12].copy_from_slice(&[8, 8, 8, 8]);
    assert_eq!((traffic(11, &d), traffic(42, &d)), (Some((77, 1500, true)), Some((77, 1500, false))));
    assert_eq!((traffic(12, &d), traffic(11, &d[..6]), traffic(27, &d)), (None, None, None)); // a connect; cut short
    d[8] = 127;
    assert_eq!(traffic(11, &d), None); // within this PC
}

#[test]
fn the_processes_of_an_app_are_one_row() {
    let m = Bytes::from([(1, (4000, 0)), (2, (2000, 1000)), (3, (9000, 0)), (4, (5, 5))]);
    let v = busiest(m, 2.0, |p| match p { 1 | 2 => "a.exe".into(), 3 => "b.exe".into(), _ => String::new() });
    assert_eq!(v, [AppRate { exe: "b.exe".into(), down: 4500, up: 0 }, AppRate { exe: "a.exe".into(), down: 3000, up: 500 }]);
}

/// Needs an administrator: `topbar-*.exe live_app_list --ignored`. Prints numbers only, never which app.
#[test]
#[ignore = "listens to the network stack of the whole PC for a few seconds; needs an administrator"]
fn live_app_list() {
    assert!(allowed(), "not an administrator");
    watch(true);
    let t = Instant::now();
    let mut seen = 0;
    while t.elapsed().as_secs() < 8 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        read();
        seen = seen.max(list().unwrap().iter().filter(|a| a.down + a.up > 0).count());
    }
    watch(false);
    std::thread::sleep(std::time::Duration::from_millis(800));
    println!("{seen} apps at once");
    assert!(seen > 0);
}
