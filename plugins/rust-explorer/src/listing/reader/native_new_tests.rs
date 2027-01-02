//! Deliver worker answers in a controlled order to the real window-side handlers.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};

fn with_view(test: impl FnOnce(HWND, HWND, HWND)) {
    let _list = wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _nav = wm::NAV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _sizes = finding::SIZE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let dir = PathBuf::from(r"C:\NativeFolderReloadTest");
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        let window = |class: &str, style, parent| CreateWindowExW(0, w(class).as_ptr(), ptr::null(), style, 0, 0, 600, 200,
            parent, ptr::null_mut(), ptr::null_mut(), ptr::null());
        let host = window("STATIC", WS_POPUP, ptr::null_mut());
        let list = window("SysListView32", WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_OWNERDATA | LVS_EDITLABELS, host);
        let edit = window("EDIT", WS_CHILD | WS_VISIBLE, host);
        assert!(!host.is_null() && !list.is_null() && !edit.is_null());
        crate::col(list, 0, "Name", 180);
        ST.with_borrow_mut(|st| {
            st.dir = dir.clone();
            st.tabs = vec![Tab::new(dir.clone()), Tab::new(dir)];
            st.active = 0;
            st.rows = vec![row("selected".into(), None)];
            st.list = list;
            st.main_list = list;
            st.edit = edit;
        });
        put(list, LVM_SETITEMCOUNT, 1, 0);
        test(host, list, edit);
        assert!(RELOADED.with_borrow(Option::is_none));
        DestroyWindow(host);
        ST.with_borrow_mut(|st| {
            st.dir.clear(); st.tabs.clear(); st.rows.clear(); st.active = 0;
            st.list = ptr::null_mut(); st.main_list = ptr::null_mut(); st.edit = ptr::null_mut();
        });
    }
}

fn read_rows(name: &str) -> Read {
    Read { dir: cur_dir(), seen: None, sort: (0, true), rows: Ok(vec![row(name.into(), None)]), file_ids: None, gone: false, portable: None }
}

fn native(name: &str) -> Answer {
    let origin = NativeNewItem::origin(&cur_dir()).unwrap().selected();
    Answer::NativeNewRead(NativeNewRead {
        listing: wm::LISTING.current(), retry: false, origin, edit: Some(cur_dir().join(name)), read: read_rows(name),
    })
}

fn ordinary(request: u32, name: &str) -> Answer {
    Answer::Again(Again { request, search: false, read: read_rows(name) })
}

fn check_row(name: &str) { ST.with_borrow(|st| assert_eq!(st.rows[0].name, name)); }

#[test]
fn newer_creation_keeps_its_rows_callback_and_editor_in_either_completion_order() {
    for native_first in [true, false] {
        with_view(|host, list, _| {
            let old = native("old");
            let (tx, rx) = std::sync::mpsc::channel();
            let first = queue_reload(Box::new(move || tx.send(1).unwrap()));
            let last = queue_reload(Box::new(|| rename_new(Some("created".into()))));
            answered(host, ordinary(first, "coalesced"));
            let mut old = Some(old);
            if native_first { answered(host, old.take().unwrap()); }
            check_row("selected");
            assert!(rx.try_recv().is_err());
            answered(host, ordinary(last, "created"));
            assert_eq!(rx.try_recv(), Ok(1));
            let label = put(list, LVM_GETEDITCONTROL, 0, 0);
            assert_ne!(label, 0);
            if let Some(old) = old { answered(host, old); }
            check_row("created");
            assert_eq!(put(list, LVM_GETEDITCONTROL, 0, 0), label);
        });
    }
}

#[test]
fn earlier_ordinary_callback_runs_before_a_later_native_read() {
    with_view(|host, list, _| {
        let request = queue_reload(Box::new(|| rename_new(Some("created".into()))));
        let origin = NativeNewItem::origin(&cur_dir()).unwrap().selected();
        answered(host, Answer::NativeNewItem(origin, Some(cur_dir().join("later"))));
        check_row("selected");
        answered(host, ordinary(request, "created"));
        check_row("created");
        assert_ne!(put(list, LVM_GETEDITCONTROL, 0, 0), 0);
        let early = refresh::rescan_result(vec![row("early".into(), None)]);
        answered(host, native("late"));
        put(list, LVM_CANCELEDITLABEL, 0, 0);
        answered(host, early);
        check_row("created");
        answered(host, refresh::rescan_result(vec![row("late".into(), None)]));
        check_row("late");
    });
}

#[test]
fn selection_on_the_shell_worker_supersedes_a_late_command_and_its_read() {
    with_view(|host, _, _| {
        let late = NativeNewItem::origin(&cur_dir()).unwrap().selected();
        let stale = native("stale");
        let newer = native("still stale");
        let next = NativeNewItem::origin(&cur_dir()).unwrap();
        let next = std::thread::spawn(move || next.selected()).join().unwrap();
        answered(host, Answer::NativeNewItem(late, Some(cur_dir().join("late"))));
        answered(host, stale);
        check_row("selected");
        assert!(next.can_reload(host));
        answered(host, Answer::NativeNewRead(NativeNewRead {
            listing: wm::LISTING.current(), retry: false, origin: next, edit: None, read: read_rows("newest"),
        }));
        answered(host, newer);
        check_row("newest");
    });
}

#[test]
fn another_tabs_selection_and_pending_callback_survive_native_completion() {
    with_view(|host, list, _| {
        let old = native("old");
        ST.with_borrow_mut(|st| st.active = 1);
        wm::NETWORK_NAV.bump();
        let selected = LVITEMW { state: LVIS_SELECTED | LVIS_FOCUSED, stateMask: LVIS_SELECTED | LVIS_FOCUSED, ..unsafe { std::mem::zeroed() } };
        put(list, LVM_SETITEMSTATE, 0, &selected as *const _ as isize);
        let (tx, rx) = std::sync::mpsc::channel();
        let request = queue_reload(Box::new(move || tx.send(()).unwrap()));
        answered(host, old);
        check_row("selected");
        assert_eq!(put(list, LVM_GETSELECTEDCOUNT, 0, 0), 1);
        assert!(rx.try_recv().is_err());
        answered(host, ordinary(request, "other"));
        assert_eq!(rx.try_recv(), Ok(()));
    });
}

#[test]
fn delayed_native_rows_spare_address_search_and_label_text_then_a_poll_catches_up() {
    for mode in ["address", "search", "label"] {
        with_view(|host, list, edit| unsafe {
            let result = native("new");
            let input = if mode == "label" {
                SetFocus(list);
                put(list, LVM_EDITLABELW, 0, 0) as HWND
            } else {
                ui::set_asking(mode == "search");
                SetFocus(edit);
                edit
            };
            assert!(!input.is_null());
            assert_eq!(GetFocus(), input);
            SetWindowTextW(input, w("partially typed").as_ptr());
            answered(host, result);
            let poll = || refresh::rescan_result(vec![row("new".into(), None)]);
            answered(host, poll());
            check_row("selected");
            assert_eq!(GetFocus(), input);
            let mut buf = [0u16; 64];
            let len = GetWindowTextW(input, buf.as_mut_ptr(), buf.len() as i32);
            assert_eq!(String::from_utf16_lossy(&buf[..len as usize]), "partially typed");
            if mode == "label" { put(list, LVM_CANCELEDITLABEL, 0, 0); }
            ui::set_asking(false);
            SetFocus(list);
            answered(host, poll()); // unchanged directory timestamp
            check_row("new");
            assert_eq!(put(list, LVM_GETEDITCONTROL, 0, 0), 0);
        });
    }
}

fn with_files(test: impl FnOnce(HWND, HWND, &Path)) {
    use super::super::native_new::TEST_FOREGROUND;
    with_view(|host, list, _| {
        let dir = env::temp_dir().join(format!("rx-native-{}-{:?}", std::process::id(), std::thread::current().id()));
        fs::create_dir(&dir).unwrap();
        for name in ["created.txt", "other.txt"] { fs::write(dir.join(name), []).unwrap(); }
        TEST_FOREGROUND.set(Some(host));
        test(host, list, &dir);
        TEST_FOREGROUND.set(None);
        fs::remove_dir_all(dir).unwrap();
    });
}

fn switch_to(dir: &Path, index: usize) {
    wm::NETWORK_NAV.bump();
    ST.with_borrow_mut(|st| {
        st.active = index;
        st.dir = dir.to_owned();
        st.tabs[index].set_dir(dir.to_owned());
    });
}

// A real worker can return immediately or post WM_ROWS on a slow machine.
fn check_editor(host: HWND, list: HWND, name: &str) {
    use std::time::{Duration, Instant};
    let limit = Instant::now() + Duration::from_secs(5);
    while put(list, LVM_GETEDITCONTROL, 0, 0) == 0 {
        let mut msg = MSG::default();
        if unsafe { PeekMessageW(&mut msg, host, wm::WM_ROWS, wm::WM_ROWS, PM_REMOVE) } != 0 {
            answered(host, unsafe { wm::ROWS.take(msg.wParam) });
        } else {
            assert!(Instant::now() < limit, "no editor for {name}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    assert_eq!(put(list, LVM_GETSELECTEDCOUNT, 0, 0), 1);
    let i = put(list, LVM_GETNEXTITEM, usize::MAX, (LVNI_SELECTED | LVNI_FOCUSED) as isize);
    ST.with_borrow(|st| assert_eq!(st.rows[i as usize].name, name));
}

#[test]
fn an_unrelated_ordinary_cancellation_cannot_swallow_native_creation() {
    for same_dir in [false, true] {
        with_files(|host, list, dir| {
            if same_dir { switch_to(dir, 0); }
            let (tx, rx) = std::sync::mpsc::channel();
            let request = queue_reload(Box::new(move || tx.send(()).unwrap()));
            let old = ordinary(request, "old");
            switch_to(dir, 1);
            let origin = NativeNewItem::origin(dir).unwrap().selected();
            answered(host, Answer::NativeNewItem(origin, Some(dir.join("created.txt"))));
            answered(host, old);
            assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
            check_editor(host, list, "created.txt");
        });
    }
}

fn poll(host: HWND, names: &[&str]) {
    let before = wm::LISTING.current();
    let rows = names.iter().map(|name| row((*name).into(), None)).collect();
    let now = SEEN_CHANGE.get().is_none().then_some(std::time::UNIX_EPOCH);
    answered(host, refresh::poll_result(rows, now));
    assert!(!wm::LISTING.is_live(before), "the poll must actually replace the rows");
}

#[test]
fn poll_already_showing_the_exact_item_keeps_its_rows_and_opens_the_editor() {
    with_files(|host, list, dir| {
        switch_to(dir, 0);
        let old = native("created.txt");
        poll(host, &["other.txt", "created.txt"]);
        let polled = wm::LISTING.current();
        answered(host, old);
        check_editor(host, list, "created.txt");
        assert!(wm::LISTING.is_live(polled));
        check_row("other.txt");
    });
}

#[test]
fn poll_missing_the_item_retries_with_a_fresh_directory_read_and_the_original_edit() {
    with_files(|host, list, dir| {
        switch_to(dir, 0);
        let old = native("created.txt");
        poll(host, &["other.txt"]);
        let polled = wm::LISTING.current();
        answered(host, old);
        check_editor(host, list, "created.txt");
        assert_eq!(wm::LISTING.current(), polled.wrapping_add(1));
        ST.with_borrow(|st| assert!(st.rows.iter().any(|r| r.name == "other.txt")));
    });
}

#[test]
fn a_stale_retry_cannot_repeat_or_reclaim_an_edit_from_a_newer_operation() {
    with_files(|host, list, dir| {
        switch_to(dir, 0);
        let retry = || {
            let Answer::NativeNewRead(mut read) = native("created.txt") else { unreachable!() };
            read.retry = true;
            Answer::NativeNewRead(read)
        };
        let last = retry();
        poll(host, &["other.txt"]);
        answered(host, last);
        check_row("other.txt");
        assert_eq!(put(list, LVM_GETEDITCONTROL, 0, 0), 0);
        // The fallback is a plain poll, with no automatic edit attached.
        answered(host, refresh::rescan_result(vec![row("created.txt".into(), None)]));
        check_row("created.txt");
        assert_eq!(put(list, LVM_GETEDITCONTROL, 0, 0), 0);

        let superseded = retry();
        poll(host, &["other.txt", "created.txt"]);
        let newer = NativeNewItem::origin(dir).unwrap().selected();
        answered(host, superseded);
        check_row("other.txt");
        assert!(newer.can_reload(host));
        assert_eq!(put(list, LVM_GETEDITCONTROL, 0, 0), 0);
    });
}
