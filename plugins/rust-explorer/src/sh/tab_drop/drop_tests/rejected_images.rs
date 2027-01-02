use super::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateStdEnumFmtEtc;

// A browser-style image data object: bitmap format offered, but no file or file descriptor.
#[implement(IDataObject)]
struct ImageOnly { file_requests: Rc<Cell<u32>> }

impl IDataObject_Impl for ImageOnly_Impl {
    fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
        unsafe { if (*f).cfFormat == CF_DIB.0 && ((*f).tymed & TYMED_HGLOBAL.0 as u32) != 0 { S_OK } else { DV_E_FORMATETC } }
    }
    fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
        if unsafe { (*f).cfFormat == CF_HDROP.0 } { self.file_requests.set(self.file_requests.get() + 1); }
        if self.QueryGetData(f) != S_OK { return Err(DV_E_FORMATETC.into()); }
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        // 1x1 32-bit DIB: header and one pixel. No file contents or path.
        let mut dib = [0u8; 44];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[40..44].copy_from_slice(&[0x40, 0x80, 0xc0, 0xff]);
        unsafe {
            let hg = GlobalAlloc(GMEM_MOVEABLE, dib.len())?;
            let ptr = GlobalLock(hg) as *mut u8;
            if ptr.is_null() { let _ = GlobalFree(Some(hg)); return Err(E_OUTOFMEMORY.into()); }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr, dib.len());
            let _ = GlobalUnlock(hg);
            Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) })
        }
    }
    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT { DATA_S_SAMEFORMATETC }
    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> {
        unsafe { SHCreateStdEnumFmtEtc(&[FORMATETC { cfFormat: CF_DIB.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }]) }
    }
    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
}

// Models a native COM helper failure before its ghost is dismissed.
#[implement(IDropTargetHelper)]
struct FailingHelper { active: Rc<Cell<bool>>, drops: Rc<Cell<u32>>, leaves: Rc<Cell<u32>> }

impl IDropTargetHelper_Impl for FailingHelper_Impl {
    fn DragEnter(&self, _: HWND, _: Ref<'_, IDataObject>, _: *const POINT, _: DROPEFFECT) -> Result<()> {
        self.active.set(true);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> { self.leaves.set(self.leaves.get() + 1); self.active.set(false); Ok(()) }
    fn DragOver(&self, _: *const POINT, _: DROPEFFECT) -> Result<()> { Ok(()) }
    fn Drop(&self, _: Ref<'_, IDataObject>, _: *const POINT, _: DROPEFFECT) -> Result<()> {
        self.drops.set(self.drops.get() + 1); Err(E_FAIL.into())
    }
    fn Show(&self, _: BOOL) -> Result<()> { Ok(()) }
}

pub(in crate::sh) fn assert_rejected_image_drop(dest: &PathBuf, pt: POINTL, make_target: impl FnOnce(IDropTargetHelper) -> IDropTarget) {
    struct Ole;
    impl Drop for Ole { fn drop(&mut self) { unsafe { OleUninitialize(); } } }
    unsafe { OleInitialize(None).unwrap(); }
    let _ole = Ole;
    let file_requests = Rc::new(Cell::new(0));
    let data: IDataObject = ImageOnly { file_requests: file_requests.clone() }.into();
    let active = Rc::new(Cell::new(false));
    let drops = Rc::new(Cell::new(0));
    let leaves = Rc::new(Cell::new(0));
    let target = make_target(FailingHelper { active: active.clone(), drops: drops.clone(), leaves: leaves.clone() }.into());
    // Repeat plain, Alt-link and right-button drops with one native COM target.
    for keys in [MODIFIERKEYS_FLAGS(0), MODIFIERKEYS_FLAGS(32), MODIFIERKEYS_FLAGS(2)] {
        let allowed = DROPEFFECT_COPY | DROPEFFECT_LINK;
        let mut effect = allowed;
        unsafe { target.DragEnter(&data, keys, pt, &mut effect).unwrap(); }
        let offered = effect;
        effect = allowed;
        unsafe { target.DragOver(keys, pt, &mut effect).unwrap(); }
        assert_eq!(effect, DROPEFFECT_NONE);
        effect = allowed;
        let result = unsafe { target.Drop(&data, keys, pt, &mut effect) };
        assert_eq!((offered, result.is_ok(), effect, active.get(), file_requests.get(), dest.read_dir().unwrap().count()),
            (DROPEFFECT_NONE, true, DROPEFFECT_NONE, false, 0, 0),
            "unsupported image drop must cancel cleanly and dismiss its helper (keys={keys:?})");
        unsafe { target.DragLeave().unwrap(); }
    }
    assert_eq!(leaves.get(), 3);
    assert_eq!(drops.get(), 0, "a rejected image must use DragLeave, not Drop");
}

#[test]
fn failed_preview_drop_falls_back_to_drag_leave() {
    let active = Rc::new(Cell::new(true));
    let drops = Rc::new(Cell::new(0));
    let leaves = Rc::new(Cell::new(0));
    let helper: IDropTargetHelper = FailingHelper { active: active.clone(), drops: drops.clone(), leaves: leaves.clone() }.into();
    let data: IDataObject = ImageOnly { file_requests: Rc::new(Cell::new(0)) }.into();
    let started = Cell::new(true);
    let mut preview = crate::sh::drop::DropPreview::new(Some(&helper), &started, Some(&data), &POINTL::default());
    preview.finish(DROPEFFECT_COPY);
    drop(preview);
    assert_eq!((active.get(), started.get(), drops.get(), leaves.get()), (false, false, 1, 1));
}

#[test]
fn tab_image_only_drop_cancels_without_leaving_preview() {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::{HWND as RawHwnd, POINT as RawPoint}, Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP}};
    struct TempDir(PathBuf);
    impl Drop for TempDir { fn drop(&mut self) { let _ = std::fs::remove_dir(&self.0); } }
    struct HiddenChrome(RawHwnd);
    impl Drop for HiddenChrome { fn drop(&mut self) { unsafe { DestroyWindow(self.0); } } }
    let dir = TempDir(std::env::temp_dir().join(format!("rx-tab-image-only-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    crate::ST.with_borrow_mut(|st| st.tabs.push(crate::Tab::new(dir.0.clone())));
    let chrome = unsafe { CreateWindowExW(0, windows_sys::core::w!("STATIC"), null(), WS_POPUP,
        0, 0, 320, 100, null_mut(), null_mut(), null_mut(), null()) };
    assert!(!chrome.is_null());
    let _chrome = HiddenChrome(chrome);
    let tab = crate::ui::layout(320, 1).tabs[0];
    let mut pt = RawPoint { x: (tab.left + tab.right) / 2, y: (tab.top + tab.bottom) / 2 };
    assert_ne!(unsafe { ClientToScreen(chrome, &mut pt) }, 0);
    assert_rejected_image_drop(&dir.0, POINTL { x: pt.x, y: pt.y }, |helper| {
        super::super::TabDrop { main: 0, chrome: chrome as isize, dragged: Default::default(), right: Default::default(),
            virtual_files: Default::default(), helper: Some(helper), helper_active: Default::default() }.into()
    });
}
