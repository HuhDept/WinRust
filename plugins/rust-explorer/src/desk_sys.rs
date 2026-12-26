//! The desktop's system rows (user folder, This PC, Network, Recycle Bin, Control Panel) and their linkage to
//! Windows' Personalization -> Themes -> Desktop icon settings. Everything of ours lives here on purpose: the
//! upstream files keep only small hooks (a splice in the listing, a name/icon/activation probe), so pulling a new
//! WinRust release cannot scatter conflicts across them.

use super::*;
use winrust_common::{deskicons, is_this_pc_address};

/// This PC, Control Panel and Network: the desktop's namespace rows next to the Recycle Bin. This PC uses the
/// namespace form (`shell:MyComputerFolder` does not resolve for icons and shell menus); opening maps it to [`THIS_PC`].
/// The Control Panel and Network CLSIDs are the ones Windows' own desktop icon dialog writes into HideDesktopIcons
/// (`winrust_common::deskicons`); the classic `{21EC2020-…}` no longer exists on modern systems.
pub(crate) const THIS_PC_NS: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub(crate) const CONTROL_PANEL: &str = "::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}";
pub(crate) const NETWORK: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";

/// The user's home folder as a desktop row: the real path, shown and opened like a folder but not a file to keep.
pub(crate) fn home_row() -> Option<String> { std::env::var_os("USERPROFILE").map(|v| v.to_string_lossy().into_owned()) }

/// True for the desktop rows that are not files of the desktop folder: the namespace icons (Recycle Bin, This PC,
/// Control Panel, Network) and the home folder row. None of them is renamed, copied, dragged or deleted.
pub(crate) fn is_special_row(name: &str) -> bool {
    name == BIN || name == CONTROL_PANEL || name == NETWORK || is_this_pc_address(name)
        || home_row().is_some_and(|h| h == name)
}

pub(crate) fn bin_shown() -> bool { !deskicons::hidden(deskicons::RECYCLE_BIN) }

/// True when Group Policy (`Policies\NonEnum`) forces the desktop Recycle Bin hidden.
pub(crate) fn bin_forced_hidden() -> bool { deskicons::forced_hidden(deskicons::RECYCLE_BIN) }

/// The four system icons beside the Recycle Bin; Windows' own desktop-icon values decide each one independently.
pub(crate) const SYSTEM_ICONS: [&str; 4] = [deskicons::USERS_FILES, deskicons::THIS_PC, deskicons::NETWORK, deskicons::CONTROL_PANEL];

/// True when Group Policy forces all four optional system icons hidden.
pub(crate) fn system_icons_forced_hidden() -> bool { SYSTEM_ICONS.iter().all(|clsid| deskicons::forced_hidden(clsid)) }

/// All controllable optional system icons are currently shown. False on a fresh profile, where their registry values
/// are absent and Windows' default hides them (and false if all four are forced hidden by Group Policy).
pub(crate) fn system_icons_shown() -> bool {
    let mut any = false;
    for clsid in SYSTEM_ICONS {
        if deskicons::forced_hidden(clsid) { continue; }
        any = true;
        if deskicons::hidden(clsid) { return false; }
    }
    any
}

/// The background menu's "Show Recycle Bin": writes `0`/`1` to `HKCU\...\HideDesktopIcons\NewStartPanel`
/// (no-op under Group Policy `Policies\NonEnum`), refreshes the desktop, and broadcasts the change (#1073, #3287).
pub(crate) unsafe fn toggle_bin(h: HWND) {
    let Some(hide_val) = deskicons::toggle_hide_dword(bin_shown(), bin_forced_hidden()) else {
        unsafe { sync_desktop(h); }
        return;
    };
    if !deskicons::set_shown(deskicons::RECYCLE_BIN, hide_val == 0) { return; }
    let _ = reload_sysicons();
    if hide_val == 0 { BIN_SHOWN.set(0); }
    unsafe { apply_sysicons(h); }
    broadcast_change(h);
}

/// The background menu's "Show system icons": a shortcut for ticking or clearing all four optional icons in
/// Windows' own desktop-icon settings, writing the same explicit `0`/`1` values as its dialog.
pub(crate) unsafe fn toggle_sysicons(h: HWND) {
    let shown = !system_icons_shown();
    let mut wrote = false;
    for clsid in SYSTEM_ICONS {
        wrote |= deskicons::set_shown(clsid, shown);
    }
    if wrote {
        let _ = reload_sysicons();
        unsafe { apply_sysicons(h); }
        broadcast_change(h);
    } else {
        unsafe { sync_desktop(h); }
    }
}

/// The namespace rows the desktop starts with, in their fixed pinned order: the user folder, This PC, Network, the
/// Recycle Bin, Control Panel. The Recycle Bin keeps its own switch and every row follows Windows' own desktop-icon
/// values, including the absent-value defaults (only the Recycle Bin starts shown). `dir: false` keeps the namespace
/// rows off the drop targets; the home folder is a real folder and accepts drops.
pub(crate) fn special_desktop_rows() -> Vec<Row> {
    let mut rows = vec![];
    if !deskicons::hidden(deskicons::USERS_FILES) {
        if let Some(home) = home_row().filter(|p| Path::new(p).is_dir()) {
            rows.push(Row { display_date: None, name: home, dir: true, size: 0, time: 0, icon: -1, thumb: -2, hdr: false, grp: -1 });
        }
    }
    for (name, clsid) in [(THIS_PC_NS, deskicons::THIS_PC), (NETWORK, deskicons::NETWORK)] {
        if !deskicons::hidden(clsid) { rows.push(Row { display_date: None, name: name.into(), dir: false, size: 0, time: 0, icon: -1, thumb: -2, hdr: false, grp: -1 }); }
    }
    if bin_shown() { rows.push(Row { display_date: None, name: BIN.into(), dir: false, size: 0, time: 0, icon: -1, thumb: -2, hdr: false, grp: -1 }); }
    if !deskicons::hidden(deskicons::CONTROL_PANEL) { rows.push(Row { display_date: None, name: CONTROL_PANEL.into(), dir: false, size: 0, time: 0, icon: -1, thumb: -2, hdr: false, grp: -1 }); }
    rows
}

/// Display text of a namespace row (`None`: the caller's own rules apply, e.g. the file name of the home folder).
pub(crate) fn display_name(name: &str) -> Option<String> {
    if is_this_pc_address(name) { return Some(pc_label().into()); }
    if name == CONTROL_PANEL { return Some(t!("Панель управления", "Control Panel", ja: "コントロール パネル", pt: "Painel de Controle", zh: "控制面板", es: "Panel de control", de: "Systemsteuerung", fr: "Panneau de configuration", tr: "Denetim Masası", tw: "控制台", ko: "제어판", uk: "Панель керування", pl: "Panel sterowania").into()); }
    if name == NETWORK { return Some(t!("Сеть", "Network", ja: "ネットワーク", pt: "Rede", zh: "网络", es: "Red", de: "Netzwerk", fr: "Réseau", tr: "Ağ", tw: "網路", ko: "네트워크", uk: "Мережа", pl: "Sieć").into()); }
    None
}

/// The system image-list index of a namespace row. The stock icons work on any thread (like the bin's), but the
/// Control Panel has no stock icon on modern Windows: its classic panel is control.exe's own file icon, resolved
/// like any exe row.
pub(crate) fn namespace_icon(p: &Path) -> Option<i32> {
    use windows_sys::Win32::UI::Shell::{SHGSI_SYSICONINDEX, SHSTOCKICONINFO, SIID_DESKTOPPC, SIID_WORLD, SHGetStockIconInfo};
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned())?;
    if !name.starts_with("::{") { return None; }
    let id = if name.eq_ignore_ascii_case(THIS_PC_NS) { Some(SIID_DESKTOPPC) }
        else if name.eq_ignore_ascii_case(NETWORK) { Some(SIID_WORLD) }
        else { None };
    if let Some(id) = id {
        let mut si: SHSTOCKICONINFO = unsafe { std::mem::zeroed() };
        si.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
        unsafe { SHGetStockIconInfo(id, SHGSI_SYSICONINDEX, &mut si) };
        return Some(si.iSysImageIndex);
    }
    if name.eq_ignore_ascii_case(CONTROL_PANEL) {
        let control = winrust_common::launch::system_program("control.exe");
        return Some(icon_of(&PathBuf::from(control), false));
    }
    None
}

/// Working directory for ShellExecute on a custom namespace row: a bare namespace address has an empty parent, which
/// must reach the Shell as "no directory" rather than as the invalid empty string.
pub(crate) fn launch_dir(path: &Path) -> Option<Vec<u16>> {
    path.parent().filter(|d| !d.as_os_str().is_empty()).map(|d| w(&d.to_string_lossy()))
}

/// Opens a namespace row (`p` carries the desktop folder in front, the address is its file name): true when `p` was
/// one and the action ran, so the caller stops. The Recycle Bin opens its own window, This PC our drive view (from
/// the desktop in a new window, like any folder there), Control Panel and Network the Shell opens on a worker.
pub(crate) fn activate_row(h: HWND, p: &Path) -> bool {
    let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return false };
    if !name.starts_with("::{") { return false; }
    if name == BIN {
        let _ = std::process::Command::new(env::current_exe().unwrap_or_default()).arg("--bin").spawn();
        return true;
    }
    if is_this_pc_address(&name) {
        if desk() { let _ = std::process::Command::new(env::current_exe().unwrap_or_default()).arg(THIS_PC).spawn(); } else { load(h, THIS_PC.into()) }
        return true;
    }
    // on a worker: a slow handler must not hold the window's messages (like the file branch)
    let hw = h as usize;
    let file = w(&name);
    std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        ShellExecuteW(hw as HWND, w("open").as_ptr(), file.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL);
    });
    true
}

// Cached visibility of the five desktop system icons (Recycle Bin first) plus live Shell/setting notifications.
const ALL_DESK_ICONS: [&str; 5] = [
    deskicons::RECYCLE_BIN,
    deskicons::THIS_PC,
    deskicons::CONTROL_PANEL,
    deskicons::NETWORK,
    deskicons::USERS_FILES,
];
thread_local! { static SYSICON_STATE: std::cell::Cell<[u8; 5]> = const { std::cell::Cell::new([2; 5]) }; } // 2 = not known yet
static SHELL_NOTIFY_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Pure state transition for the five desktop icons: returns `(changed, bin_reappeared)`.
/// The initial `[2; 5]` snapshot only seeds the cache without triggering a reload.
fn sysicon_transition(old: [u8; 5], now: [u8; 5]) -> (bool, bool) {
    if old == [2; 5] || old == now { return (false, false); }
    (true, old[0] == 1 && now[0] == 0)
}

fn read_sysicon_state() -> [u8; 5] {
    ALL_DESK_ICONS.map(|c| deskicons::hidden(c) as u8)
}

pub(crate) fn changed_msg() -> u32 {
    static MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustDeskIconsChanged").as_ptr()) })
}

fn broadcast_change(h: HWND) {
    static SHELL_STATE: [u16; 11] = [
        b'S' as u16, b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16,
        b'S' as u16, b't' as u16, b'a' as u16, b't' as u16, b'e' as u16, 0,
    ];
    let msg = changed_msg();
    if msg != 0 { unsafe { PostMessageW(HWND_BROADCAST, msg, h as usize, 0); } }
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, SHELL_STATE.as_ptr() as LPARAM); }
}

/// Seeds the desktop-icon cache at startup and registers for Desktop Shell notifications (`SHChangeNotifyRegister`)
/// so Windows' Desktop Icon Settings (`desk.cpl ,5`) updates sync immediately even without `WM_SETTINGCHANGE`.
pub(crate) fn init(h: HWND) {
    let _ = reload_sysicons();
    watch_desktop_shell(h);
}

fn watch_desktop_shell(h: HWND) {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, SHCNE_ASSOCCHANGED, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM,
        SHCNRF_NewDelivery, SHCNRF_ShellLevel, SHChangeNotifyEntry, SHChangeNotifyRegister,
        SHGetKnownFolderIDList,
    };
    unsafe {
        let Ok(pidl) = SHGetKnownFolderIDList(&FOLDERID_Desktop, 0, None) else { return };
        let entry = SHChangeNotifyEntry { pidl, fRecursive: false.into() };
        let events = (SHCNE_UPDATEITEM.0 | SHCNE_UPDATEDIR.0 | SHCNE_ASSOCCHANGED.0) as i32;
        let id = SHChangeNotifyRegister(
            windows::Win32::Foundation::HWND(h as _),
            SHCNRF_ShellLevel | SHCNRF_NewDelivery,
            events,
            wm::WM_DESK_SHELL,
            1,
            &entry,
        );
        CoTaskMemFree(Some(pidl as _));
        if id != 0 { SHELL_NOTIFY_ID.store(id, Relaxed); }
    }
}

pub(crate) fn unwatch_desktop_shell() {
    let id = SHELL_NOTIFY_ID.swap(0, Relaxed);
    if id != 0 {
        unsafe { let _ = windows::Win32::UI::Shell::SHChangeNotifyDeregister(id); }
    }
}

pub(crate) unsafe fn on_shell_notify(h: HWND, wp: WPARAM, lp: LPARAM) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::UI::Shell::{SHChangeNotification_Lock, SHChangeNotification_Unlock};
    unsafe {
        let lock = SHChangeNotification_Lock(HANDLE(wp as _), lp as u32, None, None);
        if !lock.is_invalid() {
            let _ = SHChangeNotification_Unlock(HANDLE(lock.0));
        }
        sync_desktop(h);
    }
}

/// Re-reads Windows' Desktop Icon Settings & Group Policy; returns `true` if effective visibility changed.
pub(crate) fn reload_sysicons() -> bool {
    let now = read_sysicon_state();
    let old = SYSICON_STATE.replace(now);
    let (changed, bin_reappeared) = sysicon_transition(old, now);
    if bin_reappeared { BIN_SHOWN.set(0); }
    changed
}

unsafe fn apply_sysicons(h: HWND) {
    let list = ST.with_borrow(|st| st.list);
    if !RENAMING.load(Relaxed) && !desk::dragging() && (list.is_null() || put(list, LVM_GETEDITCONTROL, 0, 0) == 0) {
        reload_kept(h);
    } else {
        unsafe { PostMessageW(h, WM_DESKCHANGED, 0, 0); }
    }
}

/// Reloads desktop-icon registry & policy state and refreshes the desktop immediately if visibility changed.
pub(crate) unsafe fn sync_desktop(h: HWND) {
    if reload_sysicons() {
        unsafe { apply_sysicons(h); }
    }
}

/// The desktop's 2 s poll fallback for silent registry edits (e.g. `reg.exe` or rust-settings without broadcast).
pub(crate) fn follow_sysicons(h: HWND) {
    unsafe { sync_desktop(h); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_system_rows_are_special_and_desktop_files_are_not() {
        for name in [BIN, THIS_PC_NS, CONTROL_PANEL, NETWORK] {
            assert!(is_special_row(name), "{name}");
        }
        match home_row() {
            Some(home) => assert!(is_special_row(&home)),
            None => assert!(std::env::var_os("USERPROFILE").is_none()),
        }
        assert!(!is_special_row("заметки.txt"));
        assert!(!is_special_row(r"C:\Users\Public\Desktop\Steam.lnk"));
    }

    #[test]
    fn custom_namespace_rows_use_the_current_language_for_their_titles() {
        let english = winrust_common::en!();
        let pc = if english { "This PC" } else { "Этот компьютер" };
        let control = if english { "Control Panel" } else { "Панель управления" };
        let network = if english { "Network" } else { "Сеть" };
        assert_eq!(shown_name(THIS_PC_NS, true), pc);
        assert_eq!(shown_name(CONTROL_PANEL, true), control);
        assert_eq!(shown_name(NETWORK, true), network);
    }

    #[test]
    fn sysicon_transition_seeds_silently_and_tracks_bin_reappearance() {
        // First read seeds the cache without triggering a reload.
        assert_eq!(sysicon_transition([2; 5], [0, 1, 1, 1, 1]), (false, false));
        // Unchanged state is a no-op.
        assert_eq!(sysicon_transition([0, 1, 1, 1, 1], [0, 1, 1, 1, 1]), (false, false));
        // Hiding Recycle Bin reloads without flagging reappearance.
        assert_eq!(sysicon_transition([0, 1, 1, 1, 1], [1, 1, 1, 1, 1]), (true, false));
        // Re-showing Recycle Bin reloads and flags bin reappearance so empty/full state refreshes.
        assert_eq!(sysicon_transition([1, 1, 1, 1, 1], [0, 1, 1, 1, 1]), (true, true));
        // Toggling another system icon reloads without touching Recycle Bin icon state.
        assert_eq!(sysicon_transition([0, 1, 1, 1, 1], [0, 0, 1, 1, 1]), (true, false));
    }
}
