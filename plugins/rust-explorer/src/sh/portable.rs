use std::{cell::RefCell, ffi::c_void, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, System::Com::*, UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL}}};

// ---------- phones, cameras and other portable (MTP) devices ----------
// They are not drives: Windows shows them under This PC through the shell. Their folders get readable paths here
// ("Portable devices\Nothing Phone\Internal storage\DCIM"), mapped to the shell's own items. Their parsing names do not survive
// SHCreateItemFromParsingName on some phones: the storage folder then never opened (#319).

pub const PORTABLE: &str = "Portable devices";

/// A connected portable (MTP/WPD) device shown in the Devices sidebar section and This PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortableDevice {
    pub name: String,
    pub path: PathBuf,
    pub icon: i32,
}

thread_local! {
    pub(super) static ITEMS: RefCell<std::collections::HashMap<PathBuf, IShellItem>> = RefCell::new(std::collections::HashMap::new());
}

pub fn is_portable(p: &PathBuf) -> bool { p.starts_with(PORTABLE) }

/// The listed portable path whose PIDL matches `pidl`, if this thread has already opened that item.
pub fn path_for_pidl(pidl: *const Common::ITEMIDLIST) -> Option<PathBuf> {
    if pidl.is_null() { return None; }
    ITEMS.with_borrow(|m| m.iter().find_map(|(path, item)| {
        let Ok(have) = (unsafe { SHGetIDListFromObject(item) }) else { return None };
        let same = pidl_eq(pidl, have);
        unsafe { CoTaskMemFree(Some(have as *const c_void)) };
        same.then(|| path.clone())
    }))
}

fn pidl_eq(a: *const Common::ITEMIDLIST, b: *const Common::ITEMIDLIST) -> bool {
    unsafe {
        let (na, nb) = (ILGetSize(Some(a)) as usize, ILGetSize(Some(b)) as usize);
        na > 0 && na == nb && std::slice::from_raw_parts(a as *const u8, na) == std::slice::from_raw_parts(b as *const u8, nb)
    }
}

/// Resolve Paste after the menu closes. A portable item is a Shell object, not a directory on disk.
pub fn paste_target<'a>(dir: &'a Path, paths: &'a [PathBuf]) -> Result<&'a Path> {
    use windows::Win32::System::SystemServices::SFGAO_FOLDER;
    let [p] = paths else { return Ok(dir) };
    let folder = if is_portable(p) {
        // The cache is keyed by display path. Two sibling rows can share it; neither can safely be picked by name.
        let name = p.strip_prefix(dir).ok();
        let count = crate::ST.with_borrow(|st| if st.dir != dir { 0 } else {
            st.rows.iter().filter(|r| !r.hdr && Some(Path::new(&r.name)) == name).take(2).count()
        });
        if count != 1 { return Err((if count == 0 { ERROR_NOT_FOUND } else { ERROR_DUP_NAME }).to_hresult().into()); }
        let it = ITEMS.with_borrow(|m| m.get(p).cloned()).ok_or_else(|| Error::from(ERROR_NOT_FOUND.to_hresult()))?;
        unsafe { it.GetAttributes(SFGAO_FOLDER)? }.0 & SFGAO_FOLDER.0 != 0
    } else { p.is_dir() };
    Ok(if folder { p } else { dir })
}

#[test]
fn portable_paste_uses_the_shell_item_at_selection() {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    unsafe { OleInitialize(None).unwrap() };
    let dir = PathBuf::from(PORTABLE).join("Synthetic paste target");
    let exe = std::env::current_exe().unwrap();
    crate::ST.with_borrow_mut(|st| {
        st.dir = dir.clone();
        st.rows = ["folder", "file"].map(|name| crate::row(name.into(), None)).into();
    });
    for (name, real, folder) in [("folder", exe.parent().unwrap(), true), ("file", exe.as_path(), false)] {
        let key = dir.join(name);
        let object = super::fileop::item(&real.to_owned()).unwrap();
        ITEMS.with_borrow_mut(|m| assert!(m.insert(key.clone(), object).is_none()));
        let target = paste_target(&dir, std::slice::from_ref(&key));
        if folder {
            crate::ST.with_borrow_mut(|st| st.rows.push(crate::row(name.into(), None)));
            assert_eq!(paste_target(&dir, std::slice::from_ref(&key)).unwrap_err().code(), ERROR_DUP_NAME.to_hresult());
            drop(crate::ST.with_borrow_mut(|st| st.rows.pop()));
        }
        drop(ITEMS.with_borrow_mut(|m| m.remove(&key)));
        assert_eq!(target.unwrap(), if folder { &key } else { &dir });
        assert_eq!(paste_target(&dir, std::slice::from_ref(&key)).unwrap_err().code(), ERROR_NOT_FOUND.to_hresult());
    }
    crate::ST.with_borrow_mut(|st| { st.rows.clear(); st.dir.clear(); });
    unsafe { OleUninitialize() };
}

pub(super) unsafe fn name_of(it: &IShellItem, sigdn: SIGDN) -> Option<String> {
    unsafe {
        let p = it.GetDisplayName(sigdn).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// None when the folder cannot be opened (the device is gone).
pub(super) unsafe fn children(parent: &IShellItem) -> Option<Vec<IShellItem>> { unsafe {
    collect_children(|| parent.BindToHandler(None, &BHID_EnumItems).ok(),
                     |en: &mut IEnumShellItems, buf, n| en.Next(buf, Some(n)).is_ok())
} }

fn collect_children<E, T>(mut open: impl FnMut() -> Option<E>, mut next: impl FnMut(&mut E, &mut [Option<T>], &mut u32) -> bool) -> Option<Vec<T>> {
    let mut en = open()?;
    let mut out = vec![];
    let mut width = 32;
    loop {
        let mut buf = [const { None }; 32];
        let mut n = 0;
        if !next(&mut en, &mut buf[..width], &mut n) {
            if width == 1 { break; }
            let Some(fresh) = open() else { break };
            // A failed batch can advance the cursor: retry single items from the beginning, never splice two listings.
            en = fresh; width = 1; out.clear(); continue;
        }
        if n == 0 { break; }
        out.extend(buf.into_iter().take(n as usize).flatten()); // include the final partial batch (S_FALSE)
    }
    Some(out)
}

#[test]
fn shell_enumeration_keeps_partial_batches_and_restarts_on_failure() {
    for fail_at in [None, Some(1), Some(2)] {
        let mut calls = 0;
        let out = collect_children(|| Some(0..65), |input, buf, n| {
            calls += 1;
            if Some(calls) == fail_at { input.next(); return false; } // the failing batch consumed an item
            for (slot, item) in buf.iter_mut().zip(input) { *slot = Some(item); *n += 1; }
            true
        }).unwrap();
        assert_eq!(out, (0..65).collect::<Vec<_>>());
        assert_eq!(calls, fail_at.map_or(4, |failed| failed + 66));
    }
}

unsafe fn item_icon(it: &IShellItem) -> i32 {
    let Ok(pidl) = (unsafe { SHGetIDListFromObject(it) }) else { return -1; };
    let mut fi: windows_sys::Win32::UI::Shell::SHFILEINFOW = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        windows_sys::Win32::UI::Shell::SHGetFileInfoW(
            pidl as *const u16, 0, &mut fi, size_of::<windows_sys::Win32::UI::Shell::SHFILEINFOW>() as u32,
            windows_sys::Win32::UI::Shell::SHGFI_PIDL
                | windows_sys::Win32::UI::Shell::SHGFI_SYSICONINDEX
                | windows_sys::Win32::UI::Shell::SHGFI_SMALLICON,
        )
    };
    unsafe { CoTaskMemFree(Some(pidl as *const c_void)) };
    if ok != 0 { fi.iIcon } else { -1 }
}

/// Connected portable (MTP/WPD) devices under This PC, returned with their marshaled PIDLs.
/// Does not touch thread-local `ITEMS`, so it is safe on any STA thread.
pub(super) unsafe fn enumerate_portable_devices() -> (Vec<PortableDevice>, Vec<(PathBuf, PortablePidl)>) {
    unsafe {
        let Ok(pc) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) else {
            return (vec![], vec![]);
        };
        let mut devices = Vec::new();
        let mut pidls = Vec::new();
        for it in children(&pc).unwrap_or_default() {
            use windows::Win32::System::SystemServices::{SFGAO_FILESYSANCESTOR, SFGAO_FILESYSTEM, SFGAO_FOLDER};
            let Ok(a) = it.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM | SFGAO_FILESYSANCESTOR) else { continue };
            // drives and known folders carry a file-system path or contain one; a device has neither
            if a.0 & SFGAO_FOLDER.0 == 0 || a.0 & (SFGAO_FILESYSTEM.0 | SFGAO_FILESYSANCESTOR.0) != 0 { continue; }
            let Some(parse) = name_of(&it, SIGDN_DESKTOPABSOLUTEPARSING) else { continue };
            if !parse.contains(r"\\?\") { continue; } // device paths (\\?\usb#..., \\?\swd#wpdbusenum#...), not shell folders like Network
            let Some(shown) = name_of(&it, SIGDN_NORMALDISPLAY) else { continue };
            let path = PathBuf::from(PORTABLE).join(&shown);
            let icon = item_icon(&it);
            if let Ok(pidl) = SHGetIDListFromObject(&it) {
                pidls.push((path.clone(), PortablePidl(pidl)));
            }
            devices.push(PortableDevice { name: shown, path, icon });
        }
        (devices, pidls)
    }
}


pub use super::portable_worker::{
    PortablePidl, PortableScan, enter_portable,
    fetch_portable_devices, hydrate_portable_items, marshal_portable, marshal_portable_dir,
    portable_rows_worker,
};

/// Connected portable (MTP/WPD) devices under This PC with their display names, virtual paths and Shell icon indices.
fn portable_device_list() -> Vec<PortableDevice> {
    let (devices, pidls) = unsafe { enumerate_portable_devices() };
    hydrate_portable_items(pidls, Some(&devices));
    devices
}



/// The devices under This PC that are not drives (no file-system path): phones, cameras, media players.
pub fn portable_devices() -> Vec<String> {
    portable_device_list().into_iter().map(|d| d.name).collect()
}

const PKEY_SIZE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid: 12 }; // System.Size

pub(super) unsafe fn item_size(it: &IShellItem) -> Option<u64> {
    let it2: IShellItem2 = it.cast().ok()?;
    unsafe { it2.GetUInt64(&PKEY_SIZE).ok() }
}

/// The rows of a portable-device folder: (name, is folder, size in bytes when reported). None when the device is gone.
pub fn portable_rows(dir: &PathBuf) -> Option<Vec<(String, bool, Option<u64>)>> {
    if dir.as_os_str() == PORTABLE {
        return Some(portable_devices().into_iter().map(|n| (n, true, None)).collect());
    }
    let it = ITEMS.with_borrow(|m| m.get(dir).cloned()).or_else(|| { portable_devices(); ITEMS.with_borrow(|m| m.get(dir).cloned()) })?;
    unsafe {
        Some(children(&it)?.iter().filter_map(|c| {
            let shown = name_of(c, SIGDN_NORMALDISPLAY)?;
            use windows::Win32::System::SystemServices::SFGAO_FOLDER;
            let folder = c.GetAttributes(SFGAO_FOLDER).is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0);
            let size = if folder { None } else { item_size(c) };
            ITEMS.with_borrow_mut(|m| m.insert(dir.join(&shown), c.clone()));
            Some((shown, folder, size))
        }).collect())
    }
}

#[test]
fn item_size_reads_system_size_for_files() {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    unsafe { OleInitialize(None).unwrap() };
    let path = std::env::temp_dir().join(format!("winrust-portable-size-{}.bin", std::process::id()));
    std::fs::write(&path, [0u8; 345]).unwrap();
    let got = super::fileop::item(&path).ok().and_then(|it| unsafe { item_size(&it) });
    let _ = std::fs::remove_file(&path);
    unsafe { OleUninitialize() };
    assert_eq!(got, Some(345));
}


/// Opens the Windows Shell Properties dialog for a portable (MTP) device or item.
pub fn portable_properties(h: *mut c_void, p: &PathBuf) -> Result<()> {
    let it = ITEMS.with_borrow(|m| m.get(p).cloned())
        .or_else(|| { portable_device_list(); ITEMS.with_borrow(|m| m.get(p).cloned()) })
        .ok_or_else(Error::empty)?;
    unsafe {
        let pidl = SHGetIDListFromObject(&it)?;
        let mut ei = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST,
            hwnd: HWND(h),
            lpVerb: w!("properties"),
            lpIDList: pidl as *mut c_void,
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let r = ShellExecuteExW(&mut ei);
        CoTaskMemFree(Some(pidl as *const c_void));
        r
    }
}

#[test]
fn a_listed_portable_pidl_maps_back_to_its_path() {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    unsafe { OleInitialize(None).unwrap() };
    let exe = std::env::current_exe().unwrap();
    let item = super::fileop::item(&exe).unwrap();
    let path = PathBuf::from(PORTABLE).join("pidl-probe");
    ITEMS.with_borrow_mut(|m| { m.insert(path.clone(), item.clone()); });
    let pidl = unsafe { SHGetIDListFromObject(&item).unwrap() };
    let got = path_for_pidl(pidl);
    unsafe { CoTaskMemFree(Some(pidl as *const c_void)) };
    ITEMS.with_borrow_mut(|m| { m.remove(&path); });
    unsafe { OleUninitialize() };
    assert_eq!(got.as_ref(), Some(&path));
}

/// Opens a file on a device with its default app (the shell copies it out first, as Explorer does).
pub fn open_portable(h: *mut c_void, p: &PathBuf) -> Result<()> {
    let it = ITEMS.with_borrow(|m| m.get(p).cloned()).ok_or(Error::empty())?;
    unsafe {
        let pidl = SHGetIDListFromObject(&it)?;
        let mut ei = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_IDLIST, hwnd: HWND(h), lpIDList: pidl as *mut c_void, nShow: SW_SHOWNORMAL.0, ..Default::default() };
        let r = ShellExecuteExW(&mut ei);
        CoTaskMemFree(Some(pidl as *const c_void));
        r
    }
}

