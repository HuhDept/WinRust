//! Print queue fallback for desktops without Explorer. Never call the spooler on the UI thread.
use std::{mem::size_of, ptr::{null, null_mut}, sync::Mutex, time::Duration};
use windows_sys::Win32::{
    Foundation::{HWND, INVALID_HANDLE_VALUE, POINT, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Graphics::Printing::*,
    System::Threading::WaitForSingleObject,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub(crate) const UPDATE: u32 = WM_APP + 101;
pub(crate) const CLICK: u32 = WM_APP + 102;
pub(super) const ID: u32 = 0x5052;
type Queues = Vec<(String, usize)>;
static PENDING: Mutex<Queues> = Mutex::new(Vec::new());
thread_local! {
    static SHOWN: std::cell::RefCell<Queues> = const { std::cell::RefCell::new(Vec::new()) };
}

struct Printer(PRINTER_HANDLE);
impl Drop for Printer {
    fn drop(&mut self) { unsafe { ClosePrinter(self.0); } }
}

unsafe fn open(name: *const u16) -> Option<Printer> {
    let mut h = PRINTER_HANDLE::default();
    if OpenPrinterW(name, &mut h, null()) == 0 { None } else { Some(Printer(h)) }
}

// Both Enum APIs return an array followed by its strings. Keep pointer alignment and retry
// if another job arrived between the size query and the read.
fn read_buffer(mut fill: impl FnMut(*mut u8, u32, &mut u32, &mut u32) -> i32) -> Option<(Vec<usize>, usize)> {
    let mut buf = Vec::<usize>::new();
    for _ in 0..3 {
        let bytes = std::mem::size_of_val(buf.as_slice()) as u32;
        let ptr = if bytes == 0 { null_mut() } else { buf.as_mut_ptr().cast() };
        let (mut needed, mut n) = (0, 0);
        if fill(ptr, bytes, &mut needed, &mut n) != 0 {
            return Some((buf, n as usize));
        }
        if needed <= bytes || needed > 64 * 1024 * 1024 { break; }
        buf.resize((needed as usize).div_ceil(size_of::<usize>()), 0);
    }
    None
}

fn active(status: u32) -> bool {
    status & (JOB_STATUS_PRINTED | JOB_STATUS_COMPLETE | JOB_STATUS_DELETED | JOB_STATUS_DELETING) == 0
}

unsafe fn scan() -> Option<Queues> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (buf, n) = read_buffer(|p, len, need, count| EnumPrintersW(flags, null(), 4, p, len, need, count))?;
    let mut rows = Vec::new();
    for i in 0..n {
        let name = (*buf.as_ptr().cast::<PRINTER_INFO_4W>().add(i)).pPrinterName;
        if name.is_null() { continue; }
        let Some(h) = open(name) else { continue };
        let Some((jobs, count)) = read_buffer(|p, len, need, count| EnumJobsW(h.0, 0, u32::MAX, 1, p, len, need, count)) else { continue };
        let mut latest = [0; 7];
        let mut total = 0;
        for j in 0..count {
            let job = &*jobs.as_ptr().cast::<JOB_INFO_1W>().add(j);
            if !active(job.Status) { continue; }
            let t = job.Submitted;
            latest = latest.max([t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds]);
            total += 1;
        }
        if total > 0 {
            let name = String::from_utf16_lossy(windows::core::PCWSTR(name).as_wide());
            rows.push((latest, (name, total)));
        }
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    Some(rows.into_iter().map(|(_, row)| row).collect())
}

pub(crate) fn start(hwnd: HWND) {
    if winrust_common::settings::explorer_comes() { return; }
    let bar = hwnd as isize;
    crate::shared::spawn(move || unsafe {
        while IsWindow(bar as HWND) != 0 {
            watch(bar as HWND);
            // Spooler stopped, disabled or restarted. Don't leave a stale icon.
            publish(bar as HWND, Vec::new());
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

unsafe fn publish(hwnd: HWND, rows: Queues) {
    *PENDING.lock().unwrap() = rows;
    PostMessageW(hwnd, UPDATE, 0, 0);
}

unsafe fn watch(hwnd: HWND) {
    let Some(server) = open(null()) else { return };
    let change = FindFirstPrinterChangeNotification(server.0, PRINTER_CHANGE_JOB, 0, null());
    if change == INVALID_HANDLE_VALUE || change.is_null() { return; }
    while IsWindow(hwnd) != 0 {
        // Connections may not signal the local server. Reconcile periodically as well.
        publish(hwnd, scan().unwrap_or_default());
        match WaitForSingleObject(change, 30_000) {
            WAIT_TIMEOUT => continue,
            WAIT_OBJECT_0 => {
                std::thread::sleep(Duration::from_millis(200));
                let mut flags = 0;
                if FindNextPrinterChangeNotification(change, &mut flags, null_mut(), null_mut()) == 0 { break; }
            }
            _ => break,
        }
    }
    FindClosePrinterChangeNotification(change);
}

fn label((name, count): &(String, usize)) -> String { format!("{name} ({count})") }

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: ID, ..Default::default() }
}

pub(crate) unsafe fn remove(hwnd: HWND) {
    if !SHOWN.take().is_empty() { Shell_NotifyIconW(NIM_DELETE, &data(hwnd)); }
}

pub(crate) unsafe fn update(hwnd: HWND) {
    let rows = PENDING.lock().unwrap().clone();
    if !rows.is_empty() && !matches!(super::tray_state(), winrust_common::settings::ShellTray::NotFound) {
        remove(hwnd);
        return;
    }
    show(hwnd, rows);
}

unsafe fn show(hwnd: HWND, rows: Queues) {
    if rows.is_empty() {
        remove(hwnd);
        return;
    }
    if SHOWN.with_borrow(|old| *old == rows) { return; }
    let mut icon = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    if SHGetStockIconInfo(SIID_PRINTER, SHGSI_ICON | SHGSI_SMALLICON, &mut icon) < 0 { return; }
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = CLICK;
    d.hIcon = icon.hIcon;
    let tip = rows.iter().map(label).collect::<Vec<_>>().join(" | ");
    for (dst, src) in d.szTip[..127].iter_mut().zip(tip.encode_utf16()) { *dst = src; }
    if (0xd800..=0xdbff).contains(&d.szTip[126]) { d.szTip[126] = 0; }
    let add = SHOWN.with_borrow(Vec::is_empty);
    if (!add && Shell_NotifyIconW(NIM_MODIFY, &d) != 0) || Shell_NotifyIconW(NIM_ADD, &d) != 0 {
        SHOWN.replace(rows);
    }
    DestroyIcon(icon.hIcon);
}

pub(crate) unsafe fn click(hwnd: HWND, event: u32) {
    // TrackPopupMenu pumps messages. Use a snapshot even if the queue empties mid-menu.
    let rows = SHOWN.with_borrow(Clone::clone);
    if rows.is_empty() { return; }
    let index = match event {
        WM_LBUTTONDBLCLK => 0,
        WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            if menu.is_null() { return; }
            for (i, row) in rows.iter().enumerate() {
                let text = crate::wide(&label(row).replace('&', "&&"));
                AppendMenuW(menu, MF_STRING, i + 1, text.as_ptr());
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            if id <= 0 { return; }
            id as usize - 1
        }
        _ => return,
    };
    if let Some((name, _)) = rows.get(index) {
        let exe = std::path::PathBuf::from(winrust_common::launch::system32_dir()).join("rundll32.exe");
        winrust_common::launch::executable_args(&exe, &["printui.dll,PrintUIEntry", "/o", "/n", name]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_still_needing_attention_stay_visible() {
        for s in [0, JOB_STATUS_PAUSED, JOB_STATUS_OFFLINE, JOB_STATUS_PRINTING | JOB_STATUS_RETAINED, JOB_STATUS_ERROR] {
            assert!(active(s));
        }
        for s in [JOB_STATUS_PRINTED | JOB_STATUS_RETAINED, JOB_STATUS_COMPLETE, JOB_STATUS_DELETING, JOB_STATUS_DELETED] {
            assert!(!active(s));
        }
    }

    #[test]
    fn growing_job_list_retries_and_caps_allocations() {
        let mut calls = 0;
        let result = read_buffer(|_, bytes, needed, count| {
            calls += 1;
            *needed = if calls == 1 { 48 } else { 96 };
            *count = 1;
            i32::from(bytes >= *needed)
        });
        assert_eq!(result.unwrap().1, 1);
        assert_eq!(calls, 3);
        assert!(read_buffer(|_, _, needed, _| { *needed = u32::MAX; 0 }).is_none());
    }

    #[test]
    #[ignore = "requires a running Windows print spooler"]
    fn live_queues() {
        unsafe {
            let server = open(null()).expect("local print server");
            let change = FindFirstPrinterChangeNotification(server.0, PRINTER_CHANGE_JOB, 0, null());
            assert!(!change.is_null() && change != INVALID_HANDLE_VALUE);
            FindClosePrinterChangeNotification(change);
        }
        let rows = unsafe { scan() }.expect("enumerate print queues");
        println!("{} active queues", rows.len());
    }

    #[test]
    #[ignore = "shows a temporary sample icon on an interactive desktop"]
    fn preview_queues() {
        unsafe {
            let hwnd = CreateWindowExW(0, windows_sys::core::w!("STATIC"), null(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), null_mut(), null());
            assert!(!hwnd.is_null());
            let rows = vec![("Office".into(), 2), ("Label".into(), 1)];
            show(hwnd, rows.clone());
            assert_eq!(SHOWN.with_borrow(Clone::clone), rows);
            std::thread::sleep(Duration::from_secs(4));
            show(hwnd, vec![("Label".into(), 1)]);
            assert_eq!(SHOWN.with_borrow(Vec::len), 1);
            show(hwnd, vec![]);
            assert!(SHOWN.with_borrow(Vec::is_empty));
            DestroyWindow(hwnd);
        }
    }
}
