//! Background STA worker enumeration and PIDL marshaling for portable (MTP/WPD) devices.
use std::{ffi::c_void, path::PathBuf};
use windows::{core::*, Win32::{System::Com::*, UI::Shell::{Common::ITEMIDLIST, *}}};
use super::portable::{ITEMS, PORTABLE, PortableDevice, children, enumerate_portable_devices, is_portable, item_size, name_of};

/// Result of a background portable-device scan: connected devices and their marshaled PIDLs.
pub type PortableScan = (Vec<PortableDevice>, Vec<(PathBuf, PortablePidl)>);


/// Enumerates connected portable devices on a background STA worker thread and delivers the result to `send`
/// while OLE is still initialized so any unposted PIDLs drop before `OleUninitialize`.
pub fn fetch_portable_devices(send: impl FnOnce(Option<PortableScan>)) {
    let Ok(_ole) = StaOleGuard::init() else {
        send(None);
        return;
    };
    send(Some(unsafe { enumerate_portable_devices() }));
}


#[test]
fn portable_worker_marshals_and_rehydrates_folder_entries() {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    unsafe { OleInitialize(None).unwrap() };
    let root = std::env::temp_dir().join(format!("winrust-portable-worker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("clip.bin"), [1u8; 42]).unwrap();

    let vdir = PathBuf::from(PORTABLE).join("TestPhone").join("Internal");
    let obj = super::fileop::item(&root).unwrap();
    ITEMS.with_borrow_mut(|m| { m.insert(vdir.clone(), obj); });

    assert!(marshal_portable_dir(&root).is_none());
    assert!(marshal_portable_dir(&PathBuf::from(PORTABLE)).is_none());
    let pidl = marshal_portable_dir(&vdir).expect("cached portable dir marshals to PIDL");

    let dir_clone = vdir.clone();
    let listing = std::thread::spawn(move || portable_rows_worker(&dir_clone, Some(pidl)))
        .join().unwrap().expect("worker enumerates folder");
    assert_eq!(listing.rows.len(), 2);
    assert!(listing.rows.iter().any(|(n, d, _)| n == "sub" && *d));
    assert!(listing.rows.iter().any(|(n, d, sz)| n == "clip.bin" && !*d && *sz == Some(42)));

    hydrate_portable_items(listing.items, None);
    assert!(ITEMS.with_borrow(|m| m.contains_key(&vdir.join("clip.bin"))));
    ITEMS.with_borrow_mut(|m| { m.retain(|k, _| !k.starts_with(&vdir)); });
    let _ = std::fs::remove_dir_all(&root);
    unsafe { OleUninitialize() };
}

/// Result of reading a portable (MTP) folder on a background STA worker.
pub struct PortableListing {
    pub rows: Vec<(String, bool, Option<u64>)>,
    pub items: Vec<(PathBuf, PortablePidl)>,
    pub devices: Option<Vec<PortableDevice>>,
}

struct StaOleGuard;
impl StaOleGuard {
    fn init() -> Result<Self> {
        unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
        Ok(Self)
    }
}
impl Drop for StaOleGuard {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Ole::OleUninitialize() };
    }
}

/// Captures the UI-thread PIDL for a portable folder so a background STA worker can enumerate it.
pub fn marshal_portable_dir(dir: &PathBuf) -> Option<PortablePidl> {
    if !is_portable(dir) || dir.as_os_str() == PORTABLE { return None; }
    let it = ITEMS.with_borrow(|m| m.get(dir).cloned())?;
    unsafe { SHGetIDListFromObject(&it).ok().map(PortablePidl) }
}

/// Rehydrates PIDLs collected on a background STA worker into the calling UI thread's `ITEMS` map.
pub fn hydrate_portable_items(items: Vec<(PathBuf, PortablePidl)>, devices: Option<&[PortableDevice]>) {
    ITEMS.with_borrow_mut(|m| {
        for (path, pidl) in items {
            if let Ok(item) = unsafe { SHCreateItemFromIDList::<IShellItem>(pidl.0) } {
                m.insert(path, item);
            }
        }
        if let Some(devices) = devices {
            m.retain(|k, _| !k.starts_with(PORTABLE) || devices.iter().any(|d| k.starts_with(&d.path)));
        }
    });
}

/// Enumerates a portable (MTP) folder on a background STA worker without touching UI-thread TLS.
pub fn portable_rows_worker(dir: &PathBuf, pidl: Option<PortablePidl>) -> Option<PortableListing> {
    let _ole = StaOleGuard::init().ok()?;
    unsafe {
        if dir.as_os_str() == PORTABLE {
            drop(pidl);
            let (devices, items) = enumerate_portable_devices();
            let rows = devices.iter().map(|d| (d.name.clone(), true, None)).collect();
            return Some(PortableListing { rows, items, devices: Some(devices) });
        }
        let (target, mut items, devices) = match pidl.and_then(|p| SHCreateItemFromIDList::<IShellItem>(p.0).ok()) {
            Some(it) => (it, Vec::new(), None),
            None => {
                let (devices, mut dev_items) = enumerate_portable_devices();
                let (mut cur_path, mut cur) = dev_items.iter()
                    .find(|(p, _)| dir.starts_with(p))
                    .and_then(|(p, pidl)| SHCreateItemFromIDList::<IShellItem>(pidl.0).ok().map(|it| (p.clone(), it)))?;
                if let Ok(rel) = dir.strip_prefix(&cur_path) {
                    for comp in rel.components() {
                        let want = comp.as_os_str();
                        let next = children(&cur)?.into_iter().find(|c| {
                            name_of(c, SIGDN_NORMALDISPLAY).is_some_and(|n| std::ffi::OsStr::new(&n) == want)
                        })?;
                        cur_path = cur_path.join(want);
                        if let Ok(child_pidl) = SHGetIDListFromObject(&next) {
                            dev_items.push((cur_path.clone(), PortablePidl(child_pidl)));
                        }
                        cur = next;
                    }
                }
                (cur, dev_items, Some(devices))
            }
        };
        let mut rows = Vec::new();
        for c in children(&target)? {
            let Some(shown) = name_of(&c, SIGDN_NORMALDISPLAY) else { continue };
            use windows::Win32::System::SystemServices::SFGAO_FOLDER;
            let folder = c.GetAttributes(SFGAO_FOLDER).is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0);
            let size = if folder { None } else { item_size(&c) };
            if let Ok(child_pidl) = SHGetIDListFromObject(&c) {
                items.push((dir.join(&shown), PortablePidl(child_pidl)));
            }
            rows.push((shown, folder, size));
        }
        Some(PortableListing { rows, items, devices })
    }
}

/// Apartment-agnostic shell item identifier for marshaling cached portable (MTP) items to a background STA worker.
pub struct PortablePidl(pub(super) *mut ITEMIDLIST);
unsafe impl Send for PortablePidl {}
impl Drop for PortablePidl {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) }; }
    }
}

/// Captures PIDLs on the UI thread for any portable paths in `paths` or `dest` so a background STA worker can bind them.
pub fn marshal_portable(paths: &[PathBuf], dest: &PathBuf) -> Vec<(PathBuf, PortablePidl)> {
    let mut out = Vec::new();
    for p in paths.iter().chain(std::iter::once(dest)) {
        if !is_portable(p) || out.iter().any(|(seen, _)| seen == p) { continue; }
        let Some(it) = ITEMS.with_borrow(|m| m.get(p).cloned()) else { continue };
        if let Ok(pidl) = unsafe { SHGetIDListFromObject(&it) } {
            out.push((p.clone(), PortablePidl(pidl)));
        }
    }
    out
}

/// Keeps worker-thread `IShellItem` entries alive for the duration of a background transfer and drops them before `OleUninitialize`.
pub struct PortableScope(Vec<PathBuf>);
impl Drop for PortableScope {
    fn drop(&mut self) {
        ITEMS.with_borrow_mut(|m| {
            for p in &self.0 { m.remove(p); }
        });
    }
}

/// Registers marshaled portable PIDLs in the calling STA thread's `ITEMS` map.
pub fn enter_portable(pidls: Vec<(PathBuf, PortablePidl)>) -> PortableScope {
    let mut keys = Vec::with_capacity(pidls.len());
    for (path, pidl) in pidls {
        if let Ok(item) = unsafe { SHCreateItemFromIDList::<IShellItem>(pidl.0) } {
            ITEMS.with_borrow_mut(|m| { m.insert(path.clone(), item); });
            keys.push(path);
        }
    }
    PortableScope(keys)
}

