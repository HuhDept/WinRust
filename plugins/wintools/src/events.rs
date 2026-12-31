//! The newest events of any channel, filtered by level and text; the message of the selected one below.
//! A channel can be exported to .evtx, and cleared once its copy is saved.
use crate::gui::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::EventLog::*;
use winrust_common::{tr, trf};

mod copy;
mod message;
mod rows;
mod saved;
use message::{Publishers, message, said};
use rows::{level, local_time};
use saved::{is_file, open_saved};

const COUNT: usize = 1000; // shortcut: newest 1000 per log, add paging when someone needs older ones
const LOGS: [&str; 4] = ["System", "Application", "Security", "Setup"]; // first in the list, then every other channel
/// (label, the query) of the level box.
fn levels() -> [(&'static str, &'static str); 5] {
    [
        (tr!("wintools.all_levels"), "*"),
        (tr!("wintools.critical_and_errors"), "*[System[(Level=1 or Level=2)]]"),
        (tr!("wintools.warnings"), "*[System[(Level=3)]]"),
        (tr!("wintools.information"), "*[System[(Level=4 or Level=0)]]"),
        (tr!("wintools.verbose"), "*[System[(Level=5)]]"),
    ]
}

struct Evt {
    h: EVT_HANDLE,
    provider: String,
    xml: String,
    said: OnceCell<String>, // the publisher's text, asked for once
}

impl Drop for Evt {
    fn drop(&mut self) {
        unsafe { EvtClose(self.h) };
    }
}

thread_local! {
    static EVENTS: RefCell<Vec<Evt>> = const { RefCell::new(Vec::new()) };
    static CTL: Cell<[isize; 5]> = const { Cell::new([0; 5]) }; // log combo, list, message, level combo, search
    static ROWS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) }; // list row -> event
}

fn channels() -> Vec<String> {
    let mut all: Vec<String> = LOGS.iter().map(|s| s.to_string()).collect();
    let e = unsafe { EvtOpenChannelEnum(0, 0) };
    if e == 0 {
        return all;
    }
    let mut more = vec![];
    let mut b = [0u16; 512];
    let mut used = 0;
    while unsafe { EvtNextChannelPath(e, b.len() as u32, b.as_mut_ptr(), &mut used) } != 0 {
        let name = from_w(&b);
        if !LOGS.contains(&name.as_str()) {
            more.push(name);
        }
    }
    unsafe { EvtClose(e) };
    more.sort_by_key(|n| n.to_lowercase());
    all.extend(more);
    all
}

fn channel() -> String {
    text(ctl_h(0))
}

fn query() -> &'static str {
    levels()[send(ctl_h(3), CB_GETCURSEL, 0, 0).max(0) as usize].1
}

/// Fills the list with the loaded events that contain the search text in their source, id, data or message. The selected one stays selected.
fn show() {
    let needle = text(ctl_h(4)).to_lowercase();
    let was = selected(ctl_h(1)).and_then(|i| ROWS.with_borrow(|r| r.get(i).copied()));
    clear(ctl_h(1));
    set_text(ctl_h(2), "");
    send(ctl_h(1), WM_SETREDRAW, 0, 0);
    let rows: Vec<usize> = EVENTS.with_borrow(|v| {
        let mut publishers = Publishers::default();
        let mut has = |e: &Evt| needle.is_empty() || e.xml.to_lowercase().contains(&needle) || said(e, &mut publishers).to_lowercase().contains(&needle);
        let mut rows: Vec<usize> = v.iter().enumerate().filter(|(_, e)| has(e)).map(|(i, _)| i).collect();
        rows::sort(&mut rows, v);
        rows
    });
    for &i in &rows {
        let Some(cells) = EVENTS.with_borrow(|v| {
            v.get(i).map(|e| {
                let field = |tag, attr| field(&e.xml, tag, attr).unwrap_or("").to_string();
                [level(&field("Level", None)).to_string(), local_time(&field("TimeCreated", Some("SystemTime"))), e.provider.clone(), field("EventID", None)]
            })
        }) else { continue };
        row(ctl_h(1), &cells.each_ref().map(String::as_str));
    }
    send(ctl_h(1), WM_SETREDRAW, 1, 0);
    let again = was.and_then(|i| rows.iter().position(|&r| r == i));
    ROWS.set(rows);
    if let Some(row) = again {
        select(ctl_h(1), row); // shows its text too
    }
}

/// Asks where to, then writes the channel (with the level filter) as .evtx. true = the file is written.
fn export(h: HWND, query: &str) -> bool {
    let Some(mut to) = save_file(h, "", "*.evtx|*.evtx|") else { return false };
    if to.extension().is_none() {
        to.set_extension("evtx");
    }
    // written beside the target first: a failed export must not cost an older file
    let mut tmp = to.clone().into_os_string();
    tmp.push(format!(".{}.evtx", std::process::id()));
    let log = channel();
    let ok = unsafe { EvtExportLog(0, w(&log).as_ptr(), w(query).as_ptr(), w(&tmp.to_string_lossy()).as_ptr(), if is_file(&log) { EvtExportLogFilePath } else { EvtExportLogChannelPath }) } != 0
        && std::fs::rename(&tmp, &to).is_ok();
    if !ok {
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
        let _ = std::fs::remove_file(&tmp);
        os_error(h, &log, code);
    }
    ok
}

fn clear_log(h: HWND) {
    let log = channel();
    if is_file(&log) {
        return info(h, tr!("wintools.this_is_a_saved_log_only_the_logs_of_win"));
    }
    let ask = trf!("wintools.clear_the_log_save_a_copy_first_without", log = log);
    // the copy holds everything, whatever the level filter says
    if !confirm(h, &ask) || !export(h, "*") {
        return;
    }
    if unsafe { EvtClearLog(0, w(&log).as_ptr(), null(), 0) } == 0 {
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
        return os_error(h, &log, code);
    }
    load(h);
}

fn ctl_h(i: usize) -> HWND {
    CTL.get()[i] as HWND
}

/// The first `<tag ...>` element: its attribute `attr`, or its text when `attr` is None.
pub fn field<'a>(xml: &'a str, tag: &str, attr: Option<&str>) -> Option<&'a str> {
    let open = format!("<{tag}");
    let at = xml.match_indices(&open).map(|m| m.0 + open.len()).find(|&i| matches!(xml.as_bytes().get(i), Some(b' ' | b'>' | b'/')))?;
    let rest = &xml[at..];
    let end = rest.find('>')?;
    match attr {
        Some(a) => {
            let key = format!(" {a}='");
            let v = &rest[..end][rest[..end].find(&key)? + key.len()..];
            v.split('\'').next()
        }
        None => rest[end + 1..].split('<').next(),
    }
}

fn render_xml(h: EVT_HANDLE) -> String {
    let (mut used, mut props) = (0, 0);
    unsafe {
        EvtRender(0, h, EvtRenderEventXml, 0, null_mut(), &mut used, &mut props);
        let mut b = vec![0u16; used as usize / 2 + 1];
        if EvtRender(0, h, EvtRenderEventXml, (b.len() * 2) as u32, b.as_mut_ptr().cast(), &mut used, &mut props) == 0 {
            return String::new();
        }
        from_w(&b)
    }
}

fn load(h: HWND) {
    let log = channel();
    let log = log.as_str();
    clear(ctl_h(1));
    set_text(ctl_h(2), "");
    ROWS.set(Vec::new());
    EVENTS.set(Vec::new());
    let q = unsafe { EvtQuery(0, w(log).as_ptr(), w(query()).as_ptr(), if is_file(log) { EvtQueryFilePath } else { EvtQueryChannelPath } | EvtQueryReverseDirection) };
    if q == 0 {
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
        return os_error(h, log, code); // Security needs administrator
    }
    let mut events = Vec::new();
    let mut batch = [0isize; 64];
    let mut n = 0;
    while events.len() < COUNT && unsafe { EvtNext(q, batch.len() as u32, batch.as_mut_ptr(), 2000, 0, &mut n) } != 0 {
        for &eh in &batch[..n as usize] {
            let xml = render_xml(eh);
            let provider = field(&xml, "Provider", Some("Name")).unwrap_or("").to_string();
            events.push(Evt { h: eh, provider, xml, said: OnceCell::new() });
        }
    }
    unsafe { EvtClose(q) };
    EVENTS.set(events);
    show();
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let combo = ctl(h, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 0, 1);
            for l in channels() {
                send(combo, CB_ADDSTRING, 0, w(&l).as_ptr() as isize);
            }
            let level = ctl(h, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32, 0, 4);
            for (l, _) in levels() {
                send(level, CB_ADDSTRING, 0, w(l).as_ptr() as isize);
            }
            send(level, CB_SETCURSEL, 0, 0);
            let search = search_field(h, 5, tr!("wintools.search_source_id_text"));
            send(combo, CB_SETCURSEL, 0, 0);
            let list = list(h, 2, &[(tr!("wintools.level"), 130), (tr!("wintools.time_2"), 150), (tr!("wintools.source"), 340), (tr!("wintools.id"), 70)]);
            let text = ctl(h, "EDIT", "", WS_VSCROLL | (ES_MULTILINE | ES_READONLY) as u32, WS_EX_CLIENTEDGE, 3);
            CTL.set([combo as isize, list as isize, text as isize, level as isize, search as isize]);
            sort_mark(list, rows::sorted_by().0, rows::sorted_by().1);
            menu(h, &[(tr!("wintools.action"), &[(8, tr!("wintools.copy_ctrl_c")), (0, ""), (2, tr!("wintools.refresh_f5")), (9, tr!("wintools.open_saved_log")), (6, tr!("wintools.export_as_evtx")), (7, tr!("wintools.clear_log")), (3, tr!("wintools.restart_as_administrator"))])]);
        }
        WM_SIZE => {
            let (cx, cy) = client(h);
            let (top, low) = (px(44), cy / 3);
            place(ctl_h(0), px(4), px(10), px(380), px(400));
            place(ctl_h(3), px(390), px(10), px(190), px(200));
            place(ctl_h(4), px(588), px(4), cx - px(596), px(36));
            place(ctl_h(1), 0, top, cx, cy - top - low);
            place(ctl_h(2), 0, cy - low, cx, low);
        }
        WM_NOTIFY => {
            let (id, code) = notification(lp);
            if id == 2 && code == LVN_ITEMCHANGED {
                let at = selected(ctl_h(1)).and_then(|i| ROWS.with_borrow(|r| r.get(i).copied()));
                let text = at.and_then(|i| EVENTS.with_borrow(|v| v.get(i).map(message)));
                if let Some(s) = text {
                    set_text(ctl_h(2), &s.replace("\r\n", "\n").replace('\n', "\r\n"));
                }
            } else if id == 2 && code == LVN_COLUMNCLICK {
                rows::clicked(unsafe { (*(lp as *const NMLISTVIEW)).iSubItem } as usize);
                sort_mark(ctl_h(1), rows::sorted_by().0, rows::sorted_by().1);
                show();
            } else if id == 2 && code == LVN_KEYDOWN {
                let key = unsafe { (*(lp as *const NMLVKEYDOWN)).wVKey };
                if key == b'C' as u16 && unsafe { GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 } {
                    copy::copy(h);
                }
            }
        }
        WM_CONTEXTMENU if wp as HWND == ctl_h(1) => copy::menu(h, lp),
        WM_COMMAND => {
            let (id, code) = (wp & 0xffff, (wp >> 16) as u32);
            match id {
                1 | 4 if lp != 0 && code == CBN_SELCHANGE => load(h),
                5 if lp != 0 && code == EN_CHANGE => show(),
                2 if lp == 0 => load(h),
                3 if lp == 0 => elevate(h, "events"),
                6 if lp == 0 => {
                    export(h, query());
                }
                7 if lp == 0 => clear_log(h),
                9 if lp == 0 => saved::ask(h),
                8 if lp == 0 => copy::copy(h),
                _ => {}
            }
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

pub fn run(file: Option<std::path::PathBuf>) {
    let h = window("wintools-events", tr!("wintools.event_viewer"), 900, 620, proc, MAIN, 0);
    match file {
        Some(file) => open_saved(h, &file),
        None => load(h),
    }
    keep_focus(h);
    crate::gui::run(h, &[(false, VK_F5, 2)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_fields_from_event_xml() {
        let x = "<Event><System><Provider Name='Service Control Manager' Guid='{1}'/><EventID Qualifiers='1'>7036</EventID><Level>4</Level></System></Event>";
        assert_eq!(field(x, "Provider", Some("Name")), Some("Service Control Manager"));
        assert_eq!(field(x, "EventID", None), Some("7036"));
        assert_eq!(field(x, "Level", None), Some("4"));
        assert_eq!(field(x, "Task", None), None);
    }
}
