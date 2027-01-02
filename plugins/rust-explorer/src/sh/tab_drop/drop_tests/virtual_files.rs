use std::{cell::RefCell, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, DataExchange::RegisterClipboardFormatW, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock}, Ole::*}, UI::Shell::*}};

fn encode_descriptor_name(name: &str) -> [u16; 260] {
    let mut buf = [0u16; 260];
    for (dst, src) in buf[..259].iter_mut().zip(name.encode_utf16()) {
        *dst = src;
    }
    buf
}

#[test]
fn encode_descriptor_name_always_nul_terminates() {
    let long_name = "a".repeat(300);
    let out = encode_descriptor_name(&long_name);
    assert_eq!(out[259], 0);
    assert_eq!(out[258], b'a' as u16);
}

#[implement(IDataObject)]
struct VirtualFiles {
    cf_desc: u16,
    cf_contents: u16,
    cf_effect: u16,
    items: Vec<(String, bool, Vec<u8>)>,
    remove_on_hdrop: RefCell<Option<PathBuf>>,
}

impl IDataObject_Impl for VirtualFiles_Impl {
    fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
        unsafe {
            let f = &*f;
            if f.cfFormat == CF_HDROP.0 {
                // The tab must still pass its directory check before the late CF_HDROP probe.
                if let Some(dir) = self.remove_on_hdrop.take() {
                    let _ = std::fs::remove_dir(dir);
                }
                return Err(DV_E_FORMATETC.into());
            }
            if f.cfFormat == self.cf_desc && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
                let header = size_of::<u32>();
                let elem = size_of::<FILEDESCRIPTORW>();
                let hg = GlobalAlloc(GMEM_MOVEABLE, header + elem * self.items.len())?;
                let base = GlobalLock(hg) as *mut u8;
                if base.is_null() {
                    let _ = GlobalFree(Some(hg));
                    return Err(E_OUTOFMEMORY.into());
                }
                std::ptr::write_unaligned(base as *mut u32, self.items.len() as u32);
                for (i, (name, is_dir, data)) in self.items.iter().enumerate() {
                    let mut fd: FILEDESCRIPTORW = std::mem::zeroed();
                    fd.dwFlags = (FD_ATTRIBUTES.0 | FD_FILESIZE.0) as u32;
                    fd.dwFileAttributes = if *is_dir { 0x10 } else { 0x80 };
                    fd.nFileSizeLow = data.len() as u32;
                    fd.cFileName = encode_descriptor_name(name);
                    std::ptr::write_unaligned(base.add(header + i * elem) as *mut FILEDESCRIPTORW, fd);
                }
                let _ = GlobalUnlock(hg);
                return Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: hg },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                });
            }
            if f.cfFormat == self.cf_contents && (f.tymed & TYMED_ISTREAM.0 as u32) != 0 {
                let idx = usize::try_from(f.lindex).map_err(|_| Error::from(DV_E_LINDEX))?;
                let (_, _, data) = self.items.get(idx).ok_or_else(|| Error::from(DV_E_LINDEX))?;
                let stm = SHCreateMemStream(Some(data)).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
                return Ok(STGMEDIUM {
                    tymed: TYMED_ISTREAM.0 as u32,
                    u: STGMEDIUM_0 { pstm: std::mem::ManuallyDrop::new(Some(stm)) },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                });
            }
            if f.cfFormat == self.cf_effect && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
                let hg = GlobalAlloc(GMEM_MOVEABLE, 4)?;
                let ptr = GlobalLock(hg) as *mut u32;
                if ptr.is_null() {
                    let _ = GlobalFree(Some(hg));
                    return Err(E_OUTOFMEMORY.into());
                }
                *ptr = DROPEFFECT_COPY.0;
                let _ = GlobalUnlock(hg);
                return Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: hg },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                });
            }
            Err(DV_E_FORMATETC.into())
        }
    }
    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
        unsafe {
            let f = &*f;
            let ok = (f.cfFormat == self.cf_desc && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0)
                || (f.cfFormat == self.cf_contents && (f.tymed & TYMED_ISTREAM.0 as u32) != 0 && (f.lindex == -1 || (f.lindex >= 0 && (f.lindex as usize) < self.items.len())))
                || (f.cfFormat == self.cf_effect && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0);
            if ok { S_OK } else { DV_E_FORMATETC }
        }
    }
    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        unsafe { if !out.is_null() { (*out).ptd = std::ptr::null_mut(); } }
        DATA_S_SAMEFORMATETC
    }
    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Ok(()) }
    fn EnumFormatEtc(&self, dir: u32) -> Result<IEnumFORMATETC> {
        if dir != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let fmts = [
            FORMATETC { cfFormat: self.cf_desc, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 },
            FORMATETC { cfFormat: self.cf_contents, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_ISTREAM.0 as u32 },
            FORMATETC { cfFormat: self.cf_effect, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 },
        ];
        unsafe { SHCreateStdEnumFmtEtc(&fmts) }
    }
    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
}

pub(super) fn data_object(items: Vec<(String, bool, Vec<u8>)>, remove_on_hdrop: Option<PathBuf>) -> IDataObject {
    unsafe {
        VirtualFiles {
            cf_desc: RegisterClipboardFormatW(w!("FileGroupDescriptorW")) as u16,
            cf_contents: RegisterClipboardFormatW(w!("FileContents")) as u16,
            cf_effect: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16,
            items,
            remove_on_hdrop: RefCell::new(remove_on_hdrop),
        }.into()
    }
}

#[test]
fn paste_data_object_transfers_virtual_rdp_files() {
    unsafe { let _ = OleInitialize(None); }
    let dir = std::env::temp_dir().join(format!("rust-explorer-rdp-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let data = data_object(vec![
        ("hello.txt".into(), false, b"from rdp".to_vec()),
        ("sub".into(), true, vec![]),
        (r"sub\nested.txt".into(), false, b"nested payload".to_vec()),
    ], None);

    // Verify IFileOperation::CopyItems alone rejects virtual FileGroupDescriptorW data (reproduces #617)
    let copy_items_hr = unsafe {
        let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
        let dest = crate::sh::fileop::item(&dir).unwrap();
        fo.CopyItems(&data, &dest)
    };
    assert!(copy_items_hr.is_err(), "expected IFileOperation::CopyItems to reject virtual FileGroupDescriptorW data");

    // Verify paste_data_object succeeds and materializes both files and subdirectories
    crate::sh::fileop::paste_data_object(HWND::default(), &data, &dir).expect("paste_data_object should transfer virtual files");
    assert_eq!(std::fs::read(dir.join("hello.txt")).unwrap(), b"from rdp");
    assert_eq!(std::fs::read(dir.join("sub").join("nested.txt")).unwrap(), b"nested payload");

    // Verify non-file virtual data objects (e.g. plain text / URLs) are not pasted as files
    let empty_data: IDataObject = VirtualFiles {
        cf_desc: 0,
        cf_contents: 0,
        cf_effect: 0,
        items: vec![],
        remove_on_hdrop: Default::default(),
    }.into();
    assert!(!crate::sh::fileop::has_virtual_files(&empty_data));
    assert!(crate::sh::fileop::paste_data_object(HWND::default(), &empty_data, &dir).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}
