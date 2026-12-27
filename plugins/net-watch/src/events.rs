//! The events of Windows' network stack, added up by process.
use crate::wide;
use std::collections::HashMap;
use std::ptr::null;
use std::sync::{LazyLock, Mutex};
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::core::GUID;
use winrust_common::netwatch::Row;

const NAME: &str = "WinRust network panel";
const PROVIDER: GUID = GUID::from_u128(0x7DD42A49_5329_4832_8DFD_43D979153A88); // Microsoft-Windows-Kernel-Network

static BYTES: LazyLock<Mutex<HashMap<u32, (u64, u64)>>> = LazyLock::new(Mutex::default); // by process: down, up

/// The properties Windows wants for a session, with room for its name behind them.
fn props() -> Vec<u64> {
    let size = size_of::<EVENT_TRACE_PROPERTIES>() + 2 * (NAME.len() + 1);
    let mut v = vec![0u64; size.div_ceil(8)];
    let p = unsafe { &mut *(v.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
    p.Wnode.BufferSize = (v.len() * 8) as u32;
    p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.Wnode.ClientContext = 1;
    p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.FlushTimer = 1; // second
    p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    v
}

/// Ends the session by its name: also one that a killed service left behind.
pub fn stop() {
    let mut p = props();
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, wide(NAME).as_ptr(), p.as_mut_ptr() as _, EVENT_TRACE_CONTROL_STOP) };
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Starts to listen. false when Windows does not allow it.
pub fn start() -> bool {
    stop();
    unsafe {
        let (mut p, mut h) = (props(), CONTROLTRACE_HANDLE { Value: 0 });
        if StartTraceW(&mut h, wide(NAME).as_ptr(), p.as_mut_ptr() as _) != 0 {
            return false;
        }
        if EnableTraceEx2(h, &PROVIDER, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION as u8, 0, 0, 0, null()) != 0 {
            stop();
            return false;
        }
    }
    // reads until the session is stopped
    std::thread::spawn(|| unsafe {
        let mut name = wide(NAME);
        let mut log: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
        log.LoggerName = name.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(event);
        let h = OpenTraceW(&mut log);
        if h.Value != u64::MAX {
            ProcessTrace(&h, 1, null(), null());
            CloseTrace(h);
        }
    });
    true
}

/// What came since the last call.
pub fn take() -> Vec<Row> {
    let all = std::mem::take(&mut *BYTES.lock().unwrap_or_else(|e| e.into_inner()));
    all.into_iter().map(|(pid, (down, up))| Row { pid, down, up }).collect()
}

unsafe extern "system" fn event(e: *mut EVENT_RECORD) {
    let e = unsafe { &*e };
    if e.UserData.is_null() {
        return;
    }
    let data = unsafe { std::slice::from_raw_parts(e.UserData as *const u8, e.UserDataLength as usize) };
    if let Some((pid, bytes, down)) = traffic(e.EventHeader.EventDescriptor.Id, data) {
        let mut m = BYTES.lock().unwrap_or_else(|e| e.into_inner());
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
