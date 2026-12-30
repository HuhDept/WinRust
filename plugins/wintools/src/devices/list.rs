//! Reads the devices and fills the tree with those that fit the search and the filters.
use super::{CLASSES, Class, DEVS, Dev, HIDDEN, ONLY_BAD, SET, ctl_h, details, icons, property, selected_dev, text};
use crate::gui::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Devices::DeviceAndDriverInstallation::*, Graphics::Gdi::{InvalidateRect, UpdateWindow}};
use winrust_common::t;

/// The row of the computer itself, above the classes.
pub(super) const COMPUTER: isize = isize::MIN;

thread_local! {
    static OPEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; // the classes left open in the full list
    static NARROWED: Cell<bool> = const { Cell::new(false) }; // the tree shows a search or a filter, all of it open
}

/// Reads the devices again.
pub(super) fn load() {
    let old = SET.get();
    let present = if HIDDEN.get() { 0 } else { DIGCF_PRESENT };
    let set = unsafe { SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_ALLCLASSES | present) };
    let mut root = 0;
    unsafe { CM_Locate_DevNodeW(&mut root, null(), CM_LOCATE_DEVNODE_NORMAL) };
    let mut devs = vec![];
    for i in 0.. {
        let mut d: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
        d.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        if unsafe { SetupDiEnumDeviceInfo(set, i, &mut d) } == 0 {
            break;
        }
        if d.DevInst != root {
            devs.push(read(set, d)); // the root is what all the others hang from: nameless, Windows leaves it out too
        }
    }
    let was = selected_dev().map(|d| d.data.DevInst);
    SET.set(set);
    DEVS.set(devs);
    if old != 0 as HDEVINFO {
        unsafe { SetupDiDestroyDeviceInfoList(old) };
    }
    fill(was);
}

fn read(set: HDEVINFO, d: SP_DEVINFO_DATA) -> Dev {
    let mut name = property(set, &d, SPDRP_FRIENDLYNAME);
    if name.is_empty() {
        name = property(set, &d, SPDRP_DEVICEDESC);
    }
    if name.is_empty() {
        name = t!("Неизвестное устройство", "Unknown device", ar: "جهاز غير معروف", ja: "不明なデバイス", pt: "Dispositivo desconhecido", zh: "未知设备", es: "Dispositivo desconocido", de: "Unbekanntes Gerät", fr: "Périphérique inconnu", tr: "Bilinmeyen aygıt", tw: "未知的裝置", ko: "알 수 없는 장치", uk: "Невідомий пристрій", pl: "Nieznane urządzenie").into();
    }
    let (mut status, mut problem) = (0, 0);
    // no status at all = the device is not there now
    let absent = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, d.DevInst, 0) } != 0;
    if absent || status & DN_HAS_PROBLEM == 0 {
        problem = 0;
    }
    let mut b = [0u16; 256];
    let ok = unsafe { SetupDiGetClassDescriptionW(&d.ClassGuid, b.as_mut_ptr(), 256, null_mut()) } != 0;
    let group = if ok { from_w(&b) } else { t!("Другие устройства", "Other devices", ar: "أجهزة أخرى", zh: "其他设备", tw: "其他裝置", uk: "Інші пристрої", es: "Otros dispositivos", fr: "Autres périphériques", de: "Andere Geräte", tr: "Diğer aygıtlar", pl: "Inne urządzenia").into() };
    Dev { name, group, class: property(set, &d, SPDRP_CLASS), maker: property(set, &d, SPDRP_MFG), hwid: property(set, &d, SPDRP_HARDWAREID), problem, absent, data: d }
}

/// Every word of `query` is somewhere in the device's texts.
fn fits(d: &Dev, query: &str) -> bool {
    let all = [&d.name, &d.group, &d.maker, &d.class, &d.hwid].map(|s| s.to_lowercase()).join("\n");
    query.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

/// The search or a filter changed: the same devices, other rows.
pub(super) fn refill() {
    fill(selected_dev().map(|d| d.data.DevInst));
}

/// The classes that are open and the device that is selected stay so in the new rows.
fn fill(was: Option<u32>) {
    let tree = ctl_h(0);
    if !NARROWED.get() {
        let rows: Vec<(HTREEITEM, String)> = CLASSES.with_borrow(|c| c.iter().map(|c| (c.item, c.name.clone())).collect());
        let open = rows.into_iter().filter(|c| send(tree, TVM_GETITEMSTATE, c.0 as usize, TVIS_EXPANDED as isize) as u32 & TVIS_EXPANDED != 0);
        OPEN.set(open.map(|c| c.1).collect());
    }
    let class_was = super::selected_class();
    let query = text(ctl_h(1));
    let narrowed = ONLY_BAD.get() || !query.trim().is_empty();
    NARROWED.set(narrowed);
    let devs = DEVS.with_borrow(|d| d.clone());
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, d) in devs.iter().enumerate().filter(|(_, d)| (!ONLY_BAD.get() || d.problem != 0) && fits(d, &query)) {
        groups.entry(d.group.clone()).or_default().push(i);
    }

    send(tree, WM_SETREDRAW, 0, 0);
    CLASSES.take();
    send(tree, TVM_DELETEITEM, 0, TVI_ROOT);
    let computer = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into());
    let mut again = if narrowed { 0 } else { node(tree, 0, &computer, COMPUTER, false) };
    let open = OPEN.with_borrow(|o| o.clone());
    for (n, (name, mut ids)) in groups.into_iter().enumerate() {
        ids.sort_by_key(|&i| devs[i].name.to_lowercase());
        let item = node(tree, 0, &name, -1 - n as isize, true);
        if was.is_none() && class_was.as_ref() == Some(&name) {
            again = item;
        }
        let bad = ids.iter().any(|&i| !matches!(devs[i].problem, 0 | 22));
        let off = ids.iter().any(|&i| devs[i].problem == 22);
        let unfold = narrowed || bad || off || open.contains(&name);
        CLASSES.with_borrow_mut(|c| c.push(Class { item, name, glyph: icons::glyph(&devs[ids[0]].class), count: ids.len(), bad, off }));
        for i in ids {
            let d = &devs[i];
            // the row is painted by `rows`; this is what a screen reader says
            let label = match (d.absent, d.problem) {
                (true, _) => format!("{} ({})", d.name, t!("отсутствует", "not connected", ar: "غير متصل", zh: "未连接", tw: "未連線", uk: "відсутнє", es: "no conectado", fr: "non connecté", de: "nicht angeschlossen", tr: "bağlı değil", pl: "niepodłączone")),
                (false, 0) => d.name.clone(),
                _ => format!("⚠ {}", d.name),
            };
            let child = node(tree, item, &label, i as isize, false);
            if was == Some(d.data.DevInst) || (narrowed && again == 0) { // a search shows its first find
                again = child;
            }
        }
        if unfold {
            expand(tree, item);
        }
    }
    if again != 0 {
        send(tree, TVM_SELECTITEM, TVGN_CARET as usize, again); // shows its details too
    }
    send(tree, WM_SETREDRAW, 1, 0);
    if again != 0 {
        send(tree, TVM_ENSUREVISIBLE, 0, again);
    }
    unsafe {
        InvalidateRect(tree, null(), 1);
        UpdateWindow(tree);
    }
    details::update();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_finds_all_its_words_in_any_text_of_a_device() {
        let d = Dev { data: unsafe { std::mem::zeroed() }, name: "Realtek Audio".into(), group: "Звуковые устройства".into(), class: "MEDIA".into(), maker: "Realtek".into(), hwid: r"HDAUDIO\VEN_10EC".into(), problem: 0, absent: false };
        for query in ["", "  ", "realtek", "ЗВУКОВЫЕ real", "ven_10ec"] {
            assert!(fits(&d, query), "{query}");
        }
        assert!(!fits(&d, "realtek usb"));
    }
}
