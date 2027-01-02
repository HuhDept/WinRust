use std::{cell::Cell, path::PathBuf, rc::Rc};
use windows::{core::*, Win32::{Foundation::*, System::{Com::IDataObject, Ole::*, SystemServices::MODIFIERKEYS_FLAGS}, UI::Shell::{IDropTargetHelper, IDropTargetHelper_Impl}}};

mod virtual_files;
pub(in crate::sh) mod rejected_images;

#[test]
fn only_programs_take_dropped_files() {
    assert!(super::super::drop_util::takes_files(&PathBuf::from(r"C:\a\tool.EXE")));
    for name in ["notes.txt", "page.hta", "run.vbs", "setup.msi", "noext"] {
        assert!(!super::super::drop_util::takes_files(&PathBuf::from(name)), "{name}");
    }
}

#[test]
fn dropped_files_become_quoted_arguments() {
    let paths = [PathBuf::from(r"C:\a b\one.txt"), PathBuf::from(r"D:\two.txt")];
    assert_eq!(super::super::drop_util::drop_args(&paths), r#""C:\a b\one.txt" "D:\two.txt""#);
}

#[test]
fn alt_drop_creates_a_shortcut_with_a_free_name() {
    use windows::{core::{PCWSTR, Interface}, Win32::{System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, IPersistFile, COINIT_APARTMENTTHREADED, STGM_READ}, UI::Shell::{IShellLinkW, ShellLink}}};
    use std::ptr;
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let base = std::env::temp_dir().join(format!("rx-shortcut-{}", std::process::id()));
    let (dest, src) = (base.join("dest"), base.join("src dir"));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    let file = src.join("a file.txt");
    std::fs::write(&file, "x").unwrap();
    let a = super::super::drop_util::create_shortcut(&file, &dest).unwrap();
    assert_eq!(a.file_name().unwrap(), "a file.txt - Shortcut.lnk");
    let b = super::super::drop_util::create_shortcut(&file, &dest).unwrap();
    assert_eq!(b.file_name().unwrap(), "a file.txt - Shortcut (2).lnk");
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        l.cast::<IPersistFile>().unwrap().Load(PCWSTR(super::super::fileop::wide(&a).as_ptr()), STGM_READ).unwrap();
        let mut buf = [0u16; 1024];
        l.GetPath(&mut buf, ptr::null_mut(), 0).unwrap();
        let n = buf.iter().position(|&c| c == 0).unwrap();
        // GetPath can return the 8.3 short form (RUNNER~1), so compare resolved paths.
        let got = std::fs::canonicalize(String::from_utf16_lossy(&buf[..n])).unwrap();
        let want = std::fs::canonicalize(&file).unwrap();
        assert_eq!(got, want);
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_drop_that_changes_nothing_is_skipped() {
    let p = |s: &str| PathBuf::from(s);
    let to = p(r"C:\a");
    assert!(super::super::drop::to_do(vec![p(r"C:\a")], &p(r"C:\a\child"), true).is_empty());
    let list = || vec![p(r"C:\a"), p(r"C:\a\x.txt"), p(r"C:\b\y.txt")];
    assert_eq!(super::super::drop::to_do(list(), &to, false), [p(r"C:\b\y.txt")]);
    assert_eq!(super::super::drop::to_do(list(), &to, true), [p(r"C:\a\x.txt"), p(r"C:\b\y.txt")]); // Ctrl: a copy next to it
}

#[test]
fn ctrl_copies_and_shift_moves_like_explorer() {
    let (c, d) = (PathBuf::from(r"C:\a\x.txt"), PathBuf::from(r"D:\b"));
    let any = windows::Win32::System::Ole::DROPEFFECT(windows::Win32::System::Ole::DROPEFFECT_COPY.0 | windows::Win32::System::Ole::DROPEFFECT_MOVE.0);
    let effect = |keys, to: &PathBuf| super::super::drop::transfer(windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS(keys), any, std::slice::from_ref(&c), to);
    let copies = |keys, to: &PathBuf| effect(keys, to) == windows::Win32::System::Ole::DROPEFFECT_COPY;
    assert!(copies(0, &d)); // another drive copies
    assert!(!copies(0, &PathBuf::from(r"C:\b"))); // the same drive moves
    assert!(copies(8, &PathBuf::from(r"C:\b"))); // Ctrl
    assert!(!copies(4, &d)); // Shift
    assert!(effect(12, &d) == windows::Win32::System::Ole::DROPEFFECT_NONE); // both ask for a shortcut: never a transfer
}

#[derive(Default)]
struct PreviewCalls {
    enters: Cell<u32>,
    ends: Cell<u32>,
}

#[implement(IDropTargetHelper)]
struct MockDropHelper(Rc<PreviewCalls>);

impl IDropTargetHelper_Impl for MockDropHelper_Impl {
    fn DragEnter(&self, _: HWND, _: Ref<'_, IDataObject>, _: *const POINT, _: DROPEFFECT) -> Result<()> {
        self.0.enters.set(self.0.enters.get() + 1);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.0.ends.set(self.0.ends.get() + 1);
        Ok(())
    }
    fn DragOver(&self, _: *const POINT, _: DROPEFFECT) -> Result<()> { Ok(()) }
    fn Drop(&self, _: Ref<'_, IDataObject>, _: *const POINT, _: DROPEFFECT) -> Result<()> { self.DragLeave() }
    fn Show(&self, _: BOOL) -> Result<()> { Ok(()) }
}

pub(in crate::sh) fn assert_failed_virtual_drop(
    dest: &PathBuf, remove_on_hdrop: bool, pt: POINTL,
    make_target: impl FnOnce(IDropTargetHelper) -> IDropTarget,
) {
    struct Ole;
    impl Drop for Ole { fn drop(&mut self) { unsafe { OleUninitialize(); } } }
    unsafe { OleInitialize(None).unwrap(); }
    let _ole = Ole;
    let data = virtual_files::data_object(
        vec![("download.txt".into(), false, b"download".to_vec())],
        remove_on_hdrop.then(|| dest.clone()),
    );
    let calls = Rc::new(PreviewCalls::default());
    let target = make_target(MockDropHelper(calls.clone()).into());
    let keys = MODIFIERKEYS_FLAGS(0);
    let mut effect = DROPEFFECT_COPY;
    unsafe { target.DragEnter(&data, keys, pt, &mut effect).unwrap(); }
    assert_eq!(effect, DROPEFFECT_COPY);
    assert_eq!(calls.enters.get(), 1, "DragEnter must start the drag preview");
    assert_eq!(calls.ends.get(), 0, "the drag preview must still be active");

    let result = unsafe { target.Drop(&data, keys, pt, &mut effect) };
    assert!(!dest.exists(), "the drop destination must be missing");
    assert!(result.is_err(), "the synchronous virtual-file drop must fail");
    assert_eq!(calls.ends.get(), 1, "the helper must receive exactly one Drop or DragLeave");
}

#[test]
fn tab_drop_clears_preview_when_virtual_file_drop_fails() {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{HWND as RawHwnd, POINT as RawPoint}, Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP},
    };

    struct TempDir(PathBuf);
    impl Drop for TempDir { fn drop(&mut self) { let _ = std::fs::remove_dir(&self.0); } }
    struct HiddenChrome(RawHwnd);
    impl Drop for HiddenChrome { fn drop(&mut self) { unsafe { DestroyWindow(self.0); } } }

    let path = std::env::temp_dir().join(format!("rust-explorer-tab-drop-preview-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let dir = TempDir(path);
    crate::ST.with_borrow_mut(|st| st.tabs.push(crate::Tab::new(dir.0.clone())));

    const WIDTH: i32 = 320;
    let chrome = unsafe {
        CreateWindowExW(0, windows_sys::core::w!("STATIC"), null(), WS_POPUP,
            0, 0, WIDTH, 100, null_mut(), null_mut(), null_mut(), null())
    };
    assert!(!chrome.is_null());
    let _chrome = HiddenChrome(chrome);
    let tab = crate::ui::layout(WIDTH, 1).tabs[0];
    let mut pt = RawPoint { x: (tab.left + tab.right) / 2, y: (tab.top + tab.bottom) / 2 };
    assert_ne!(unsafe { ClientToScreen(chrome, &mut pt) }, 0);
    assert_failed_virtual_drop(&dir.0, true, POINTL { x: pt.x, y: pt.y }, |helper| {
        super::TabDrop { main: 0, chrome: chrome as isize, dragged: Default::default(), right: Default::default(),
            virtual_files: Default::default(), helper: Some(helper), helper_active: Default::default() }.into()
    });
}

#[test]
fn empty_hdrop_delegates_to_shell_folder_drop_target() {
    use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock}, Ole::*, SystemServices::MODIFIERKEYS_FLAGS}, UI::Shell::*}};

    #[implement(IDataObject)]
    struct EmptyHdrop;

    impl IDataObject_Impl for EmptyHdrop_Impl {
        fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
            unsafe {
                let f = &*f;
                if f.cfFormat != CF_HDROP.0 || (f.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
                    return Err(DV_E_FORMATETC.into());
                }
                let hg = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size_of::<DROPFILES>() + 4)?;
                let p = GlobalLock(hg) as *mut DROPFILES;
                if p.is_null() { let _ = GlobalFree(Some(hg)); return Err(E_OUTOFMEMORY.into()); }
                (*p).pFiles = size_of::<DROPFILES>() as u32;
                (*p).fWide = TRUE;
                let _ = GlobalUnlock(hg);
                Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) })
            }
        }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
            unsafe { if (*f).cfFormat == CF_HDROP.0 && ((*f).tymed & TYMED_HGLOBAL.0 as u32) != 0 { S_OK } else { DV_E_FORMATETC } }
        }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
            unsafe { if !out.is_null() { (*out).ptd = std::ptr::null_mut(); } }
            DATA_S_SAMEFORMATETC
        }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn EnumFormatEtc(&self, dir: u32) -> Result<IEnumFORMATETC> {
            if dir != DATADIR_GET.0 as u32 { return Err(E_NOTIMPL.into()); }
            let fmts = [FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }];
            unsafe { SHCreateStdEnumFmtEtc(&fmts) }
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    }

    unsafe { let _ = OleInitialize(None); }
    let dir = std::env::temp_dir().join(format!("rust-explorer-empty-hdrop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let data: IDataObject = EmptyHdrop.into();
    assert!(super::super::drop_util::has_hdrop_format(&data));
    assert!(super::super::drop_util::hdrop_paths(&data).unwrap().is_empty());
    assert_eq!(super::super::drop_util::virtual_drop_effect(DROPEFFECT_COPY | DROPEFFECT_MOVE), DROPEFFECT_COPY);
    assert_eq!(super::super::drop_util::virtual_drop_effect(DROPEFFECT_MOVE), DROPEFFECT_MOVE);
    assert!(!super::super::drop::from_bin(&[]));

    let eff = super::super::drop_util::drop_onto_folder_at(
        HWND::default(),
        &data,
        &dir,
        POINTL { x: 100, y: 100 },
        MODIFIERKEYS_FLAGS(0),
        DROPEFFECT_COPY | DROPEFFECT_MOVE,
    ).expect("empty CF_HDROP should delegate cleanly to CFSFolder IDropTarget");
    assert_eq!(eff, DROPEFFECT_COPY);

    let _ = std::fs::remove_dir_all(&dir);
}
