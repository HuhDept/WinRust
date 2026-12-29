//! "Safely remove hardware" of the bar's menu: the removable disks, each removed by a click. Windows' old dialog
//! (hotplug.dll through Control_RunDLL) opens, but refuses every device since Windows 10 (#4707).
use super::*;

mod devices;
use devices::Device;

fn title() -> String {
    winrust_common::barmenu::label(crate::barmenu::Item::Hardware, 0)
}

fn row(d: &Device) -> MItem {
    let label = trf!("topbar.eject", d.name);
    let drives = d.drives.iter().map(|c| format!("{c}:")).collect::<Vec<_>>().join(" ");
    MItem::new(label).hint(drives)
}

pub(super) unsafe fn open_menu(x: i32) {
    let bar = PICK_BAR.get();
    let list = devices::list();
    if list.is_empty() {
        let msg = tr!("topbar.no_devices_to_remove_safely");
        MessageBoxW(null_mut(), wide(msg).as_ptr(), wide(&title()).as_ptr(), winrust_common::message_flags() | MB_OK | MB_ICONINFORMATION);
        return;
    }
    let rows = list.iter().map(row).collect();
    widen_next_menu(80);
    menu(x, Some((null_mut(), "\u{E88E}", title(), String::new())), rows, move |i| {
        if let Some(d) = list.into_iter().nth(i) {
            crate::shared::spawn(move || remove(&d));
        }
    });
    if let Some(bar) = bar {
        move_menu(x, bar, crate::at_top());
    }
}

fn remove(d: &Device) {
    if devices::eject(&d.id) {
        if !crate::toast_enabled(opt(Opt::NoToasts)) || !crate::notif::welcome() { return; }
        let head = tr!("topbar.safe_to_remove_hardware");
        let body = trf!("topbar.can_now_be_safely_removed_from_the_compu", d.name);
        let card = crate::notify_ui::ToastCard::new(crate::notify_ui::ToastSource::TrayBalloon, title(), head.into(), body, crate::clock::short_time_now(), crate::notify_ui::model::DEFAULT_TIMEOUT_MS);
        crate::notify_ui::enqueue(card);
        unsafe { PostMessageW(BAR.load(Relaxed) as HWND, TOAST, 0, 0) };
        return;
    }
    let msg = trf!("topbar.could_not_eject_close_any_programs_or_wi", d.name);
    unsafe { MessageBoxW(null_mut(), wide(&msg).as_ptr(), wide(&title()).as_ptr(), winrust_common::message_flags() | MB_OK | MB_ICONWARNING | MB_SETFOREGROUND) };
}

#[test]
fn a_row_names_the_device_and_its_drives() {
    let r = row(&Device { id: "x".into(), name: "SanDisk".into(), drives: vec!['E', 'F'] });
    assert!(r.label.contains("SanDisk"));
    assert_eq!(r.hint, "E: F:");
}
