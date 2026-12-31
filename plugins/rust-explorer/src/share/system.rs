//! Native Windows 11 Share Sheet (ModernSharing COM + IOleWindow site).
use std::{mem::size_of, path::PathBuf, ptr};
use windows_sys::Win32::Foundation::HWND;
use winrust_common::tr;
use crate::sh;

pub(super) fn show_system_share(h: HWND, paths: &[PathBuf]) -> std::result::Result<(), String> {
    use windows::{
        Win32::{
            Foundation::{E_NOINTERFACE, E_POINTER, HWND as WinHwnd, POINT},
            System::{Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IServiceProvider, IServiceProvider_Impl}, Ole::{IObjectWithSite, IOleWindow, IOleWindow_Impl}},
            UI::{
                Shell::{CMF_NORMAL, CMIC_MASK_PTINVOKE, CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, IContextMenu, IShellExtInit},
                WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, GetCursorPos, GetMenuItemCount, GetMenuItemID, SW_SHOWNORMAL, SetForegroundWindow},
            },
        },
        core::{GUID, IUnknown, IUnknownImpl, Interface, PCSTR, Result as WinResult, implement},
    };

    #[implement(IOleWindow, IServiceProvider)]
    struct ShareSite(WinHwnd);
    impl IOleWindow_Impl for ShareSite_Impl {
        fn GetWindow(&self) -> WinResult<WinHwnd> { Ok(self.0) }
        fn ContextSensitiveHelp(&self, _: windows_core::BOOL) -> WinResult<()> { Ok(()) }
    }
    impl IServiceProvider_Impl for ShareSite_Impl {
        fn QueryService(&self, _: *const GUID, riid: *const GUID, ppv: *mut *mut std::ffi::c_void) -> WinResult<()> {
            unsafe {
                if ppv.is_null() { return Err(E_POINTER.into()); }
                *ppv = ptr::null_mut();
                if !riid.is_null() && *riid == IOleWindow::IID {
                    let w: IOleWindow = self.to_interface();
                    *ppv = w.into_raw();
                    return Ok(());
                }
                Err(E_NOINTERFACE.into())
            }
        }
    }

    const CLSID_MODERN_SHARING: GUID = GUID::from_u128(0xe2bf9676_5f8f_435c_97eb_11607a5bedf7);
    unsafe {
        let data = sh::data_object_for(h, paths).map_err(|e| e.message())?;
        let cm: IContextMenu = CoCreateInstance(&CLSID_MODERN_SHARING, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let ows = cm.cast::<IObjectWithSite>().ok();
        if let Some(ref s) = ows {
            let site: IUnknown = ShareSite(WinHwnd(h)).into();
            let _ = s.SetSite(&site);
        }
        let res = (|| -> std::result::Result<(), String> {
            let init: IShellExtInit = cm.cast().map_err(|e| e.message())?;
            init.Initialize(None, &data, None).map_err(|e| e.message())?;
            let menu = CreatePopupMenu().map_err(|e| e.message())?;
            let q = cm.QueryContextMenu(menu, 0, 1, 16, CMF_NORMAL);
            if q.is_err() || GetMenuItemCount(Some(menu)) <= 0 {
                let _ = DestroyMenu(menu);
                return Err(tr!("rust_explorer.windows_share_is_not_available_for_this").into());
            }
            let cmd_offset = (0..GetMenuItemCount(Some(menu)))
                .map(|i| GetMenuItemID(menu, i))
                .find(|id| (1..=16).contains(id))
                .map_or(0, |id| (id - 1) as usize);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(WinHwnd(h));
            let ci = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: CMIC_MASK_PTINVOKE,
                hwnd: WinHwnd(h),
                lpVerb: PCSTR(cmd_offset as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: pt,
                ..Default::default()
            };
            let inv = cm.InvokeCommand(&ci as *const _ as *const CMINVOKECOMMANDINFO);
            let _ = DestroyMenu(menu);
            inv.map_err(|e| e.message())
        })();
        if let Some(s) = ows { let _ = s.SetSite(None); }
        res
    }
}
