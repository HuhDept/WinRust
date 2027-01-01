use std::{cell::RefCell, collections::HashMap, ffi::c_void, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*}, UI::Shell::*}};

thread_local! {
    static ASYNC_DROPS: RefCell<HashMap<u64, (IDataObjectAsyncCapability, DROPEFFECT)>> = RefCell::new(HashMap::new());
}
static NEXT_ASYNC_DROP: AtomicU64 = AtomicU64::new(1);

/// Effect returned synchronously from `IDropTarget::Drop` once the transfer has been queued for background execution.
/// Copies report `DROPEFFECT_COPY`; moves report `DROPEFFECT_NONE` (optimized move) so no drag source prematurely deletes
/// source files while the background move is still running or if the user cancels it.
pub(crate) fn drop_return_effect(copy: bool, eff: DROPEFFECT) -> DROPEFFECT {
    if copy { eff } else { DROPEFFECT_NONE }
}

/// Whether the drag source advertises OLE's async drop handshake (`IDataObjectAsyncCapability`).
pub(crate) fn async_capable(o: &IDataObject) -> bool {
    let Ok(cap) = o.cast::<IDataObjectAsyncCapability>() else { return false };
    unsafe { cap.GetAsyncMode().is_ok_and(|b| b.as_bool()) }
}

/// A drag whose files only exist while `IDropTarget::Drop` runs: the source extracted them into its own
/// temp folder and did not opt into the async handshake, so it deletes that folder the moment Drop
/// returns. Such a drag must be copied (never moved), and its files are staged before Drop returns.
pub(crate) fn ephemeral_source(async_ok: bool, paths: &[PathBuf]) -> bool {
    !async_ok && paths.iter().any(|p| super::drop_util::is_extraction_temp(p))
}

pub(super) fn begin_async_drop(o: Option<&IDataObject>, eff: DROPEFFECT) -> Option<u64> {
    let cap: IDataObjectAsyncCapability = o?.cast().ok()?;
    let async_mode = unsafe { cap.GetAsyncMode().ok()?.as_bool() };
    if !async_mode { return None; }
    unsafe { cap.StartOperation(None).ok()? };
    let id = NEXT_ASYNC_DROP.fetch_add(1, Ordering::Relaxed);
    ASYNC_DROPS.with_borrow_mut(|m| { m.insert(id, (cap, eff)); });
    Some(id)
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoMarshalInterThreadInterfaceInStream(riid: *const GUID, punk: *mut c_void, ppstm: *mut *mut c_void) -> HRESULT;
    fn CoGetInterfaceAndReleaseStream(pstm: *mut c_void, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT;
    fn CoReleaseMarshalData(pstm: *mut c_void) -> HRESULT;
}

/// Cross-STA marshaled `IDataObject` stream. Releases marshal data and the `IStream` on drop if never unmarshaled.
pub(super) struct MarshaledDataObject(*mut c_void);
// SAFETY: A stream returned by CoMarshalInterThreadInterfaceInStream is specifically designed to be transferred
// across COM apartments once and consumed via CoGetInterfaceAndReleaseStream on the destination STA thread.
unsafe impl Send for MarshaledDataObject {}

impl MarshaledDataObject {
    pub(super) fn marshal(data: &IDataObject) -> Result<Self> {
        let mut stream: *mut c_void = std::ptr::null_mut();
        unsafe { CoMarshalInterThreadInterfaceInStream(&IDataObject::IID, data.as_raw(), &mut stream).ok()? };
        if stream.is_null() { return Err(E_POINTER.into()); }
        Ok(Self(stream))
    }

    // SAFETY: Must be called on a COM/OLE-initialized thread.
    pub(super) unsafe fn unmarshal(mut self) -> Result<IDataObject> {
        let raw = std::mem::replace(&mut self.0, std::ptr::null_mut());
        if raw.is_null() { return Err(E_POINTER.into()); }
        let mut proxy: *mut c_void = std::ptr::null_mut();
        // CoGetInterfaceAndReleaseStream always releases `raw`, even on failure.
        unsafe { CoGetInterfaceAndReleaseStream(raw, &IDataObject::IID, &mut proxy).ok()? };
        if proxy.is_null() { return Err(E_POINTER.into()); }
        Ok(unsafe { IDataObject::from_raw(proxy) })
    }
}

impl Drop for MarshaledDataObject {
    fn drop(&mut self) {
        let raw = std::mem::replace(&mut self.0, std::ptr::null_mut());
        if !raw.is_null() {
            unsafe {
                let _ = CoReleaseMarshalData(raw);
                let _ = IStream::from_raw(raw);
            }
        }
    }
}

/// Completes a drag source's `IDataObjectAsyncCapability` on the UI thread once the background transfer ends.
pub fn end_async_drop(id: Option<u64>, ok: bool) {
    let Some(id) = id else { return };
    let Some((cap, eff)) = ASYNC_DROPS.with_borrow_mut(|m| m.remove(&id)) else { return };
    let (hr, done_eff) = if ok { (S_OK, eff.0) } else { (E_FAIL, DROPEFFECT_NONE.0) };
    unsafe { let _ = cap.EndOperation(hr, None, done_eff); }
}

/// Hands a dropped file transfer to `target`'s UI loop and returns immediately so neither the drag source (`SHDoDragDrop`)
/// nor the drop target (`IDropTarget::Drop`) blocks on file I/O.
///
/// An `ephemeral` drop cannot wait for the UI loop: its source deletes the files as soon as Drop returns.
/// Those are copied first into our own staging folder (`%TEMP%\WinRust-drop`), and the regular transfer
/// asks its conflict prompts later on staged paths that outlive the drag.
pub(crate) fn dispatch_drop(
    target: isize,
    o: Option<&IDataObject>,
    paths: Vec<PathBuf>,
    dir: PathBuf,
    cut: bool,
    eff: DROPEFFECT,
    after: crate::actions::AfterTransfer,
    ephemeral: bool,
) -> DROPEFFECT {
    let extraction = paths.iter().any(|p| super::drop_util::is_extraction_temp(p));
    // A source that advertises async support is only safe if StartOperation actually succeeds:
    // if the handshake fails, an extraction temp still disappears when Drop returns.
    let async_drop = if ephemeral { None } else { begin_async_drop(o, eff) };
    if ephemeral || (async_drop.is_none() && extraction) {
        if let Some(id) = async_drop { end_async_drop(Some(id), false); }
        return stage_copy(target, &paths, dir, after);
    }
    let transfer = crate::actions::DropTransfer { paths, dir, cut, async_drop, after, cleanup: None };
    if crate::wm::DROP_TRANSFER.post(target, transfer).is_ok() {
        drop_return_effect(!cut, eff)
    } else {
        end_async_drop(async_drop, false);
        DROPEFFECT_NONE
    }
}

/// Copies the drop into our staging folder before returning: the source deletes its extraction as
/// soon as Drop returns, so the staged copy is always a copy (never a move) and reports COPY.
fn stage_copy(target: isize, paths: &[PathBuf], dir: PathBuf, after: crate::actions::AfterTransfer) -> DROPEFFECT {
    match crate::actions::stage(paths) {
        Ok(staged) => {
            let transfer = crate::actions::DropTransfer { paths: staged.paths, dir, cut: false, async_drop: None, after, cleanup: Some(staged.cleanup) };
            match crate::wm::DROP_TRANSFER.post(target, transfer) {
                Ok(()) => DROPEFFECT_COPY,
                Err(transfer) => {
                    crate::actions::cleanup_stage(transfer.cleanup);
                    DROPEFFECT_NONE
                }
            }
        }
        Err(e) => {
            let id = crate::actions::register_external(crate::actions::AfterTransfer::Refresh, None);
            let done = crate::actions::external_done(id, false, false, Some(e));
            if crate::wm::SHELL_TRANSFER.post(target, done).is_err() {
                crate::actions::cancel_external(id);
            }
            DROPEFFECT_NONE
        }
    }
}

#[cfg(test)]
mod async_drop_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[implement(IDataObject, IDataObjectAsyncCapability)]
    struct MockAsyncData {
        async_mode: bool,
        start_fails: bool,
        started: Arc<Mutex<u32>>,
        ended: Arc<Mutex<Vec<(HRESULT, u32)>>>,
    }

    impl IDataObject_Impl for MockAsyncData_Impl {
        fn GetData(&self, _: *const FORMATETC) -> Result<STGMEDIUM> { Err(E_NOTIMPL.into()) }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn QueryGetData(&self, _: *const FORMATETC) -> HRESULT { DV_E_FORMATETC }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT { E_NOTIMPL }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> { Err(E_NOTIMPL.into()) }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    }

    impl IDataObjectAsyncCapability_Impl for MockAsyncData_Impl {
        fn SetAsyncMode(&self, _: BOOL) -> Result<()> { Ok(()) }
        fn GetAsyncMode(&self) -> Result<BOOL> { Ok(BOOL::from(self.async_mode)) }
        fn StartOperation(&self, _: Ref<'_, IBindCtx>) -> Result<()> {
            *self.started.lock().unwrap() += 1;
            if self.start_fails { Err(E_FAIL.into()) } else { Ok(()) }
        }
        fn InOperation(&self) -> Result<BOOL> { Ok(BOOL::from(true)) }
        fn EndOperation(&self, hresult: HRESULT, _: Ref<'_, IBindCtx>, dweffects: u32) -> Result<()> {
            self.ended.lock().unwrap().push((hresult, dweffects));
            Ok(())
        }
    }

    #[test]
    fn drop_return_effect_uses_optimized_move_and_preserves_copy() {
        assert_eq!(drop_return_effect(true, DROPEFFECT_COPY), DROPEFFECT_COPY);
        assert_eq!(drop_return_effect(false, DROPEFFECT_MOVE), DROPEFFECT_NONE);
    }

    #[test]
    fn dispatch_drop_starts_and_finishes_async_capability_without_blocking() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        let started = Arc::new(Mutex::new(0u32));
        let ended = Arc::new(Mutex::new(Vec::new()));
        let obj: IDataObject = MockAsyncData { async_mode: true, start_fails: false, started: started.clone(), ended: ended.clone() }.into();

        // Failed post (null HWND) immediately ends the async operation with E_FAIL and returns NONE.
        let eff = dispatch_drop(0, Some(&obj), vec![PathBuf::from(r"C:\a.txt")], PathBuf::from(r"C:\dst"), false, DROPEFFECT_COPY, crate::actions::AfterTransfer::Refresh, false);
        assert_eq!(eff, DROPEFFECT_NONE);
        assert_eq!(*started.lock().unwrap(), 1);
        assert_eq!(*ended.lock().unwrap(), vec![(E_FAIL, DROPEFFECT_NONE.0)]);

        // Valid HWND posts WM_DROP_TRANSFER immediately and defers EndOperation until transfer completion.
        let cls = crate::w("RxDispatchDropTestWnd");
        let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            });
        }
        let hwnd = unsafe {
            CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null())
        };
        assert!(!hwnd.is_null());

        let eff = dispatch_drop(hwnd as isize, Some(&obj), vec![PathBuf::from(r"C:\a.txt")], PathBuf::from(r"C:\dst"), true, DROPEFFECT_MOVE, crate::actions::AfterTransfer::Refresh, false);
        assert_eq!(eff, DROPEFFECT_NONE, "move drop reports NONE (optimized move)");
        assert_eq!(*started.lock().unwrap(), 2);
        assert_eq!(ended.lock().unwrap().len(), 1, "EndOperation waits for background transfer completion");

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        assert_ne!(unsafe { PeekMessageW(&mut msg, hwnd, crate::wm::WM_DROP_TRANSFER, crate::wm::WM_DROP_TRANSFER, PM_REMOVE) }, 0);
        let drop_req = unsafe { crate::wm::DROP_TRANSFER.take(msg.wParam) };
        assert!(drop_req.cut);
        assert!(drop_req.async_drop.is_some());
        assert!(drop_req.cleanup.is_none());
        end_async_drop(drop_req.async_drop, true);
        assert_eq!(ended.lock().unwrap().last().copied(), Some((S_OK, DROPEFFECT_MOVE.0)));
        unsafe { DestroyWindow(hwnd) };
    }

    #[test]
    fn ephemeral_sources_are_extraction_temps_without_async_support() {
        let dir = std::env::temp_dir().join(format!("WinRust-zip-test{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let extract = dir.join("a.txt");
        std::fs::write(&extract, b"x").unwrap();
        let ordinary = PathBuf::from(r"C:\Users\me\note.txt");
        assert!(ephemeral_source(false, std::slice::from_ref(&extract)));
        assert!(!ephemeral_source(true, std::slice::from_ref(&extract)), "async sources keep their files until EndOperation");
        assert!(!ephemeral_source(false, std::slice::from_ref(&ordinary)));
        assert!(!ephemeral_source(false, &[]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ephemeral_drop_stages_before_returning_and_cleans_up() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        let cls = crate::w("RxEphemeralDropTestWnd");
        let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            });
        }
        let hwnd = unsafe {
            CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null())
        };
        assert!(!hwnd.is_null());

        let base = std::env::temp_dir().join(format!("rx-ephemeral-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("from archive.txt");
        std::fs::write(&src, b"staged payload").unwrap();

        let eff = dispatch_drop(hwnd as isize, None, vec![src.clone()], PathBuf::from(r"C:\dst"), false, DROPEFFECT_COPY, crate::actions::AfterTransfer::Refresh, true);
        assert_eq!(eff, DROPEFFECT_COPY, "an ephemeral copy reports COPY so the source keeps its own copy");
        // The source removes its temp folder right after Drop returns.
        std::fs::remove_dir_all(&base).unwrap();

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        assert_ne!(unsafe { PeekMessageW(&mut msg, hwnd, crate::wm::WM_DROP_TRANSFER, crate::wm::WM_DROP_TRANSFER, PM_REMOVE) }, 0);
        let drop_req = unsafe { crate::wm::DROP_TRANSFER.take(msg.wParam) };
        assert!(!drop_req.cut);
        assert!(drop_req.async_drop.is_none(), "no async handshake for a source that does not honour it");
        assert!(drop_req.cleanup.is_some());
        assert_eq!(drop_req.paths.len(), 1);
        assert_ne!(drop_req.paths[0], src);
        assert_eq!(std::fs::read(&drop_req.paths[0]).unwrap(), b"staged payload");
        let staged = drop_req.paths[0].clone();
        crate::actions::cleanup_stage(drop_req.cleanup);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while staged.exists() && std::time::Instant::now() < deadline { std::thread::sleep(std::time::Duration::from_millis(20)); }
        assert!(!staged.exists(), "staging folder is removed once the transfer is done");
        unsafe { DestroyWindow(hwnd) };
    }

    #[test]
    fn failed_start_operation_on_an_extraction_temp_stages_a_copy() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        let started = Arc::new(Mutex::new(0u32));
        let ended = Arc::new(Mutex::new(Vec::new()));
        let obj: IDataObject = MockAsyncData { async_mode: true, start_fails: true, started: started.clone(), ended: ended.clone() }.into();
        assert!(async_capable(&obj), "the source advertises async support");

        let cls = crate::w("RxFailedAsyncDropTestWnd");
        let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            });
        }
        let hwnd = unsafe {
            CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null())
        };
        assert!(!hwnd.is_null());

        let dir = std::env::temp_dir().join(format!("7zFAILED{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("payload.bin");
        std::fs::write(&src, b"must survive").unwrap();
        // Even when the caller resolved MOVE (cut=true) or a move-only drag arrives, staging always copies.
        let eff = dispatch_drop(hwnd as isize, Some(&obj), vec![src.clone()], PathBuf::from(r"C:\dst"), true, DROPEFFECT_MOVE, crate::actions::AfterTransfer::Refresh, false);
        assert_eq!(eff, DROPEFFECT_COPY, "a failed async handshake falls back to a staged copy");
        assert_eq!(*started.lock().unwrap(), 1);
        assert!(ended.lock().unwrap().is_empty(), "StartOperation failed, so there is nothing to end");

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        assert_ne!(unsafe { PeekMessageW(&mut msg, hwnd, crate::wm::WM_DROP_TRANSFER, crate::wm::WM_DROP_TRANSFER, PM_REMOVE) }, 0);
        let drop_req = unsafe { crate::wm::DROP_TRANSFER.take(msg.wParam) };
        assert!(!drop_req.cut, "staged data is never moved out of the staging folder");
        assert!(drop_req.async_drop.is_none());
        assert!(drop_req.cleanup.is_some());
        assert_eq!(std::fs::read(&drop_req.paths[0]).unwrap(), b"must survive");
        let staged = drop_req.paths[0].clone();
        crate::actions::cleanup_stage(drop_req.cleanup);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while staged.exists() && std::time::Instant::now() < deadline { std::thread::sleep(std::time::Duration::from_millis(20)); }
        assert!(!staged.exists());
        let _ = std::fs::remove_dir_all(&dir);
        unsafe { DestroyWindow(hwnd) };
    }
}
