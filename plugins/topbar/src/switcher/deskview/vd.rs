//! Reads the virtual desktops from the registry and moves a window to another desktop through the shell.

use super::*;
use windows::Win32::{
    System::Com::{CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, IServiceProvider},
    UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager},
};

// Windows' internal virtual desktop interfaces, used to move a window owned by another process:
// the documented IVirtualDesktopManager::MoveWindowToDesktop refuses those with E_ACCESSDENIED.
// The IIDs and method order below are for Windows 11 24H2 (26100) and later.
const CLSID_IMMERSIVE_SHELL: windows::core::GUID = windows::core::GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);
const SID_APP_VIEW_COLLECTION: windows::core::GUID = windows::core::GUID::from_u128(0x1841c6d7_4f9d_42c0_af41_8747538f10e5);
const SID_VDM_INTERNAL: windows::core::GUID = windows::core::GUID::from_u128(0xc5e0cdca_7b6e_41b2_9fc4_d93975cc467b);

#[windows::core::interface("1841c6d7-4f9d-42c0-af41-8747538f10e5")]
unsafe trait IApplicationViewCollection: windows::core::IUnknown {
    fn unused_views(&self) -> windows::core::HRESULT;
    fn unused_views_zorder(&self) -> windows::core::HRESULT;
    fn unused_views_app(&self) -> windows::core::HRESULT;
    fn get_view_for_hwnd(&self, hwnd: *mut core::ffi::c_void, view: *mut core::ffi::c_void) -> windows::core::HRESULT;
}

#[windows::core::interface("53f5ca0b-158f-4124-900c-057158060b27")]
unsafe trait IVirtualDesktopManagerInternal: windows::core::IUnknown {
    fn unused_count(&self) -> windows::core::HRESULT;
    fn move_view_to_desktop(&self, view: *mut core::ffi::c_void, desktop: *mut core::ffi::c_void) -> windows::core::HRESULT;
    fn unused_can(&self) -> windows::core::HRESULT;
    fn unused_current(&self) -> windows::core::HRESULT;
    fn unused_desktops(&self) -> windows::core::HRESULT;
    fn unused_adjacent(&self) -> windows::core::HRESULT;
    fn unused_switch(&self) -> windows::core::HRESULT;
    fn unused_switch_fg(&self) -> windows::core::HRESULT;
    fn unused_create(&self) -> windows::core::HRESULT;
    fn unused_move(&self) -> windows::core::HRESULT;
    fn unused_remove(&self) -> windows::core::HRESULT;
    fn find_desktop(&self, id: *const windows::core::GUID, desktop: *mut core::ffi::c_void) -> windows::core::HRESULT;
}

unsafe fn release_com(p: *mut core::ffi::c_void) {
    if !p.is_null() {
        let vtbl = *(p as *const *const *const core::ffi::c_void);
        let release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
        let _ = release(p);
    }
}

/// Moves the window to `id` through the shell's internal manager (works for windows of other processes).
unsafe fn move_window_internal(w: HWND, guid: &windows::core::GUID) -> bool {
    let Ok(sp) = CoCreateInstance::<_, IServiceProvider>(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER) else { return false };
    let Ok(views) = sp.QueryService::<IApplicationViewCollection>(&SID_APP_VIEW_COLLECTION) else { return false };
    let Ok(mgr) = sp.QueryService::<IVirtualDesktopManagerInternal>(&SID_VDM_INTERNAL) else { return false };
    let mut view: *mut core::ffi::c_void = null_mut();
    if views.get_view_for_hwnd(w.cast(), (&mut view as *mut *mut core::ffi::c_void).cast()).is_err() || view.is_null() {
        return false;
    }
    let mut desktop: *mut core::ffi::c_void = null_mut();
    let moved = mgr.find_desktop(guid, (&mut desktop as *mut *mut core::ffi::c_void).cast()).is_ok()
        && !desktop.is_null()
        && mgr.move_view_to_desktop(view, desktop).is_ok();
    release_com(desktop);
    release_com(view);
    moved
}

pub(super) const VD_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

pub(super) struct DeskInfo {
    pub(super) id: [u8; 16],
    pub(super) name: String,
    pub(super) current: bool,
}

pub(super) struct Snapshot {
    pub(super) desks: Vec<DeskInfo>,
    pub(super) wins: Vec<HWND>,
    pub(super) desk_of: Vec<usize>,
}

fn session_vd_key() -> Option<String> {
    let mut sid = 0u32;
    (unsafe { windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(std::process::id(), &mut sid) } != 0)
        .then(|| format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{sid}\VirtualDesktops"))
}

fn reg_binary(subkey: &str, value: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    let k = wide(subkey);
    let v = wide(value);
    let mut buf = vec![0u8; 1024];
    let mut len = buf.len() as u32;
    let mut r = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_BINARY, null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    if r == windows_sys::Win32::Foundation::ERROR_MORE_DATA && len > 0 && len <= 65_536 {
        buf.resize(len as usize, 0);
        r = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_BINARY, null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    }
    (r == 0).then(|| {
        buf.truncate(len as usize);
        buf
    })
}

pub(super) fn read_guid(subkey: &str, value: &str) -> Option<[u8; 16]> {
    reg_binary(subkey, value).and_then(|v| <[u8; 16]>::try_from(v.as_slice()).ok())
}

fn desktops() -> Vec<DeskInfo> {
    let session = session_vd_key();
    let ids = reg_binary(VD_KEY, "VirtualDesktopIDs")
        .or_else(|| session.as_deref().and_then(|k| reg_binary(k, "VirtualDesktopIDs")));
    let Some(ids) = ids else { return Vec::new() };
    let cur = read_guid(VD_KEY, "CurrentVirtualDesktop")
        .or_else(|| session.as_deref().and_then(|k| read_guid(k, "CurrentVirtualDesktop")));
    let mut out: Vec<DeskInfo> = ids
        .chunks_exact(16)
        .enumerate()
        .map(|(i, c)| {
            let id: [u8; 16] = c.try_into().unwrap();
            let name = crate::popups::read_custom_name(&id).unwrap_or_else(|| crate::run::default_desktop_name(i));
            DeskInfo { id, name, current: cur == Some(id) }
        })
        .collect();
    if !out.is_empty() && !out.iter().any(|d| d.current) {
        out[0].current = true;
    }
    out
}

pub(super) fn snapshot() -> Snapshot {
    let desks = desktops();
    if desks.is_empty() {
        return Snapshot { desks, wins: Vec::new(), desk_of: Vec::new() };
    }
    let raw = unsafe { crate::apps::all_desktop_windows() };
    let cur_i = desks.iter().position(|d| d.current).unwrap_or(0);
    // Only the current desktop's windows go in the grid above; the bottom strip is the desktops themselves.
    let mut wins = Vec::new();
    let mut desk_of = Vec::new();
    for (h, id) in raw {
        let di = id.and_then(|id| desks.iter().position(|d| d.id == id)).unwrap_or(cur_i);
        if di == cur_i {
            wins.push(h);
            desk_of.push(cur_i);
        }
    }
    Snapshot { desks, wins, desk_of }
}

pub(super) fn bytes_to_guid(b: &[u8; 16]) -> windows::core::GUID {
    windows::core::GUID {
        data1: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        data2: u16::from_le_bytes([b[4], b[5]]),
        data3: u16::from_le_bytes([b[6], b[7]]),
        data4: [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
    }
}

pub(super) unsafe fn move_window(w: HWND, id: &[u8; 16]) -> bool {
    let guid = bytes_to_guid(id);
    if move_window_internal(w, &guid) {
        return true;
    }
    // Fallback for builds without the internal interfaces: works for windows of this process.
    let mgr: windows::core::Result<IVirtualDesktopManager> = CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER);
    match mgr {
        Ok(mgr) => mgr.MoveWindowToDesktop(windows::Win32::Foundation::HWND(w), &guid).is_ok(),
        Err(_) => false,
    }
}
