use std::{ffi::c_void, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock}, Ole::*}, UI::Shell::{Common::ITEMIDLIST, *}}};
use super::{decode::{DecodeSlot, stale_gate}, fileop::{wide, item}, drop_util::hdrop_paths};

/// Background thumbnail loaders: GetImage for each (era, row, path) asked for, result handed to `pictures`.
/// Bounded concurrency (2..=4 workers) keeps thumbnails responsive without thrashing Shell COM caches against icon workers.
pub fn start_thumbs(main: isize) {
    use crate::thumbq::{Ask, THUMBS};
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 4));
    for _ in 0..threads {
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            loop {
                // The decode slot comes FIRST (#4267): a worker waiting for it holds no ask, so when it
                // wakes `next` still picks nearest-first among everything queued by then — popping first
                // would strand a high-priority ask in this worker's hands behind later prefetch work.
                // `next` counts the popped ask in flight; every path below either releases that slot or
                // transfers it to the follow-up ask, so queued + in flight never exceeds the queue cap.
                let t = crate::thumb();
                let _slot = DecodeSlot::take(t); // bounded concurrent decodes; dropped at iteration end
                let Ask { era, cgen, row, path, make, time, size } = THUMBS.next(|| crate::wm::LISTING.current());
                if cgen != crate::listing::pictures::cache_gen() {
                    // No completion is enqueued on this path, so wake the drain explicitly: its retry
                    // admits rows this release just made room for (#4267).
                    THUMBS.release();
                    crate::listing::pictures::wake_drain(main);
                    continue;
                }
                if stale_gate(t) {
                    // The size flipped while this worker waited: hand the ask's slot back counted and
                    // let the next iteration decode at the current size (#4267).
                    transfer_or_retry(main, era, cgen, row, path, make, time, size);
                    continue;
                }
                match super::later::picture(&path, t, make.then_some((main, era))) {
                    super::later::ThumbFetch::Image(bmp) => {
                        let padded = super::pad::pad(bmp.0, t, 0, path.is_dir());
                        windows_sys::Win32::Graphics::Gdi::DeleteObject(bmp.0 as _);
                        if padded.is_null() {
                            crate::listing::pictures::enqueue_retry(main, era, cgen, row, path, time, size);
                        } else {
                            crate::listing::pictures::enqueue(main, era, cgen, row, path, time, size, t, padded as isize);
                        }
                        THUMBS.release();
                    }
                    super::later::ThumbFetch::Pending => {
                        // As above: nothing is enqueued for a pending thumbnail, so free-with-wake here
                        // or refused visible rows wait for an incidental repaint (#4267).
                        THUMBS.release();
                        crate::listing::pictures::wake_drain(main);
                    }
                    super::later::ThumbFetch::NoThumb => {
                        if !make {
                            // cache miss: the real decode follows in this ask's slot, still under the cap
                            transfer_or_retry(main, era, cgen, row, path, true, time, size);
                        } else {
                            crate::listing::pictures::enqueue_no_thumb(main, era, cgen, row, path, time, size, t);
                            THUMBS.release();
                        }
                    }
                    super::later::ThumbFetch::Transient => {
                        if !make {
                            transfer_or_retry(main, era, cgen, row, path, true, time, size);
                        } else {
                            crate::listing::pictures::enqueue_retry(main, era, cgen, row, path, time, size);
                            THUMBS.release();
                        }
                    }
                }
            }
        });
    }
}

/// Hands a finished ask's slot to its follow-up, or answers the UI with a retry if turned away (#4267).
fn transfer_or_retry(main: isize, era: u32, cgen: u32, row: usize, path: PathBuf, make: bool, time: u64, size: u64) {
    use crate::thumbq::{Ask, THUMBS};
    if !THUMBS.transfer(Ask { era, cgen, row, path: path.clone(), make, time, size }, || crate::wm::LISTING.current()) {
        crate::listing::pictures::enqueue_retry(main, era, cgen, row, path, time, size);
    }
}

/// Puts `paths` on the system clipboard like Explorer: the shell's own data object plus the "Preferred DropEffect"
/// marker (copy or cut), so Ctrl+V works in a real Explorer window and in other file managers.
pub fn clip_set(h: *mut c_void, paths: &[PathBuf], cut: bool) -> Result<()> {
    unsafe {
        let data: IDataObject = ui(HWND(h), paths)?;
        set_preference(&data, if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 })?;
        when_free(|| OleSetClipboard(&data))
    }
}

/// Runs `set` again for up to 0.2 s while another program has the clipboard open (a clipboard history reads every change):
/// without that a copy was lost (#2816).
pub fn when_free(mut set: impl FnMut() -> Result<()>) -> Result<()> {
    let mut tries = 0;
    loop {
        match set() {
            Err(e) if e.code() == CLIPBRD_E_CANT_OPEN && tries < 10 => tries += 1,
            r => return r,
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

pub(super) fn set_preference(data: &IDataObject, effect: u32) -> Result<()> {
    unsafe {
        let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let hg = GlobalAlloc(GMEM_MOVEABLE, 4)?;
        let mut med = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
        let ptr = GlobalLock(hg) as *mut u32;
        if ptr.is_null() {
            ReleaseStgMedium(&mut med);
            return Err(E_OUTOFMEMORY.into());
        }
        *ptr = effect;
        let _ = GlobalUnlock(hg);
        let result = data.SetData(&fmt, &med, true);
        if result.is_err() { ReleaseStgMedium(&mut med); }
        result
    }
}

fn has_clipboard_format(name: PCWSTR) -> bool {
    unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok() }
}

/// Reads the block of memory `o` gives for `format`. The answer can come from any program: a medium of another kind is
/// released unread, and `read` gets no more bytes than the block has.
fn read_block<R>(o: &IDataObject, format: PCWSTR, read: impl FnOnce(&[u8]) -> Option<R>) -> Option<R> {
    unsafe {
        let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(format) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let mut med = o.GetData(&fmt).ok()?;
        let mut out = None;
        if med.tymed == TYMED_HGLOBAL.0 as u32 {
            let p = GlobalLock(med.u.hGlobal) as *const u8;
            if !p.is_null() {
                out = read(std::slice::from_raw_parts(p, GlobalSize(med.u.hGlobal)));
                let _ = GlobalUnlock(med.u.hGlobal);
            }
        }
        ReleaseStgMedium(&mut med);
        out
    }
}

pub(super) fn preferred_drop_effect(o: &IDataObject) -> Option<u32> {
    read_block(o, w!("Preferred DropEffect"), |block| Some(u32::from_ne_bytes(block.get(..4)?.try_into().ok()?)))
}

/// What is on the system clipboard as files: (paths, cut?). None = no files there.
/// Something Paste can take: files, shell items such as a phone's (#160), or virtual files such as RDP's (#617).
/// Without any of them it is greyed out (#438).
pub fn can_paste() -> bool { has_files() || crate::clipboard_file::available() }

pub fn has_files() -> bool {
    unsafe {
        IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok()
            || has_clipboard_format(w!("Shell IDList Array"))
            || has_clipboard_format(w!("FileGroupDescriptorW"))
            || has_clipboard_format(w!("FileGroupDescriptor"))
    }
}

/// Files or folders with paths on the clipboard: what "Paste shortcut" can point shortcuts at. Shell items and virtual
/// files (a phone's, RDP's) have no path for a `.lnk`, so they leave it greyed out.
pub fn can_paste_link() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
}

pub fn clip_get() -> Option<(Vec<PathBuf>, bool)> {
    unsafe {
        let o = OleGetClipboard().ok()?;
        let paths = hdrop_paths(&o).ok().filter(|p| !p.is_empty())?;
        let cut = preferred_drop_effect(&o).is_some_and(|v| v & DROPEFFECT_MOVE.0 != 0);
        Some((paths, cut))
    }
}

/// True when the clipboard asks for a move: a cut in this program or in another file manager.
pub fn clip_wants_move() -> bool {
    unsafe { OleGetClipboard().ok().and_then(|o| preferred_drop_effect(&o)).is_some_and(|v| v & DROPEFFECT_MOVE.0 != 0) }
}

/// Portable-device items on the clipboard, as the `Portable devices\...` paths this window listed.
/// They have no `CF_HDROP`, so the cut cue and a later paste cannot use filesystem paths.
pub fn clip_portable() -> Option<(Vec<PathBuf>, bool)> {
    unsafe {
        let o = OleGetClipboard().ok()?;
        let paths = idlist_paths(&o)?;
        if paths.is_empty() { return None; }
        let cut = preferred_drop_effect(&o).is_some_and(|v| v & DROPEFFECT_MOVE.0 != 0);
        Some((paths, cut))
    }
}

/// Absolute PIDLs from `Shell IDList Array`, mapped back to listed portable paths.
fn idlist_paths(o: &IDataObject) -> Option<Vec<PathBuf>> {
    read_block(o, w!("Shell IDList Array"), idlist_paths_from)
}

fn idlist_paths_from(block: &[u8]) -> Option<Vec<PathBuf>> {
    let (parent, children) = super::idlist::ranges(block)?;
    let parent = block[parent].as_ptr() as *const ITEMIDLIST;
    let mut out = Vec::with_capacity(children.len());
    for child in children {
        unsafe {
            let abs = ILCombine(Some(parent), Some(block[child].as_ptr() as *const ITEMIDLIST));
            if abs.is_null() { continue; }
            if let Some(path) = super::portable::path_for_pidl(abs) { out.push(path); }
            CoTaskMemFree(Some(abs as *const c_void));
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn clip_clear() { unsafe { let _ = OleSetClipboard(None); } }

/// Plain text on the clipboard ("Copy as path").
pub fn clip_text(h: *mut c_void, text: &str) -> Result<()> {
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(Some(HWND(h)))?;
        let put = (|| {
            EmptyClipboard()?;
            let hg = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let p = GlobalLock(hg) as *mut u16;
            if p.is_null() {
                let _ = GlobalFree(Some(hg));
                return Err(E_OUTOFMEMORY.into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(hg);
            if let Err(e) = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hg.0))) {
                let _ = GlobalFree(Some(hg));
                return Err(e);
            } // the clipboard owns the memory from here
            Ok(())
        })();
        let _ = CloseClipboard();
        put
    }
}

/// The text on the clipboard. Waits for a program that holds the clipboard or is slow to give the text: for worker threads.
pub fn clip_text_get() -> Option<String> {
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).ok()?;
        let mut tries = 0;
        while OpenClipboard(None).is_err() {
            tries += 1;
            if tries == 10 { return None; }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|data| {
            let hg = HGLOBAL(data.0);
            let p = GlobalLock(hg) as *const u16;
            if p.is_null() { return None; }
            let units = std::slice::from_raw_parts(p, GlobalSize(hg) / 2);
            let text = units.split(|&c| c == 0).next().map(String::from_utf16_lossy);
            let _ = GlobalUnlock(hg);
            text
        });
        let _ = CloseClipboard();
        text
    }
}

pub(super) struct Pidls(pub(super) Vec<*mut ITEMIDLIST>);
impl Drop for Pidls { fn drop(&mut self) { for p in &self.0 { unsafe { CoTaskMemFree(Some(*p as *const c_void)) }; } } }

/// Shell menus, clipboard and drag data all use the same item binding.
pub(super) fn ui<T: Interface>(h: HWND, paths: &[PathBuf]) -> Result<T> {
    selection_ui(h, paths, crate::desk())
}

pub fn data_object_for(h: *mut c_void, paths: &[PathBuf]) -> Result<IDataObject> {
    ui(HWND(h), paths)
}

unsafe fn mixed_context_menu<T: Interface>(h: HWND, abs: &mut [*mut ITEMIDLIST], cb: Option<IContextMenuCB>) -> Result<T> {
    use std::mem::ManuallyDrop;
    unsafe {
        let mut root = ITEMIDLIST::default();
        let desktop_folder: IShellFolder = SHGetDesktopFolder()?;
        let ids: Vec<*const ITEMIDLIST> = abs.iter().map(|p| p.cast_const()).collect();
        // IShellItemArray::BindToHandler(BHID_SFUIObject) returns E_FAIL across different folders,
        // so pass the array's association info to SHCreateDefaultContextMenu with Desktop-relative full PIDLs.
        let assoc: Option<IUnknown> = SHCreateShellItemArrayFromIDLists(&ids)
            .and_then(|a| a.BindToHandler::<_, IQueryAssociations>(None, &BHID_AssociationArray)).ok().map(Into::into);
        let dcm = DEFCONTEXTMENU {
            hwnd: h, pcmcb: ManuallyDrop::new(cb), pidlFolder: &mut root, psf: ManuallyDrop::new(Some(desktop_folder)),
            cidl: abs.len() as u32, apidl: abs.as_mut_ptr(), punkAssociationInfo: ManuallyDrop::new(assoc), cKeys: 0, aKeys: std::ptr::null(),
        };
        let result = SHCreateDefaultContextMenu(&dcm);
        let _ = (ManuallyDrop::into_inner(dcm.pcmcb), ManuallyDrop::into_inner(dcm.psf), ManuallyDrop::into_inner(dcm.punkAssociationInfo));
        result
    }
}

pub(super) fn selection_ui<T: Interface>(h: HWND, paths: &[PathBuf], desktop: bool) -> Result<T> {
    unsafe {
        if paths.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let mut abs = Pidls(vec![]);
        for p in paths {
            abs.0.push(SHGetIDListFromObject(&item(p)?)?);
        }
        let mixed = paths.windows(2).any(|p| p[0].parent() != p[1].parent());
        if !desktop && mixed {
            if T::IID == IDataObject::IID && paths.iter().all(|p| p.is_absolute()) {
                // An empty desktop PIDL lets CIDLData take absolute IDs from different search-result folders.
                let ids: Vec<_> = abs.0.iter().map(|p| p.cast_const()).collect();
                return CIDLData_CreateFromIDArray(&ITEMIDLIST::default(), Some(&ids))?.cast();
            }
            if matches!(T::IID, IContextMenu::IID | IContextMenu2::IID | IContextMenu3::IID) {
                return mixed_context_menu(h, &mut abs.0, None);
            }
        }
        if desktop && mixed {
            // User and Public Desktop files have different filesystem parents. Binding a Public Desktop
            // child ID to the first item's folder can target another file with the same name.
            // Parse each path through the Desktop folder so its PIDL is a real Desktop child on every Windows
            // build; full file-system PIDLs from another parent crashed the shell menu on Windows 11 26200 (#1042).
            let desktop_folder: IShellFolder = SHGetDesktopFolder()?;
            let mut ids: Vec<*const ITEMIDLIST> = Vec::with_capacity(paths.len());
            for p in paths {
                let mut name = wide(p);
                let mut pidl = std::ptr::null_mut();
                desktop_folder.ParseDisplayName(h, None::<&IBindCtx>, PWSTR(name.as_mut_ptr()), None, &mut pidl, std::ptr::null_mut())?;
                abs.0.push(pidl);
                ids.push(pidl.cast_const());
            }
            return desktop_folder.GetUIObjectOf(h, &ids, None);
        }
        let parent: IShellFolder = SHBindToParent(abs.0[0], None)?;
        let kids: Vec<*const ITEMIDLIST> = abs.0.iter().map(|&p| ILFindLastID(p) as *const _).collect();
        parent.GetUIObjectOf(h, &kids, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID};

    #[implement(IContextMenuCB)]
    struct CaptureDataPaths(std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>>);
    impl IContextMenuCB_Impl for CaptureDataPaths_Impl {
        fn CallBack(&self, _psf: Ref<IShellFolder>, _hwndowner: HWND, pdtobj: Ref<IDataObject>, umsg: u32, _wparam: WPARAM, _lparam: LPARAM) -> Result<()> {
            if let Ok(d) = pdtobj.ok()
                && let Ok(paths) = hdrop_paths(d)
            {
                *self.0.lock().unwrap() = paths;
            }
            if umsg == DFM_MERGECONTEXTMENU.0 as u32 { return Ok(()); }
            Err(E_NOTIMPL.into())
        }
    }

    fn canonical_sorted(paths: &[PathBuf]) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = paths.iter().map(|p| fs::canonicalize(p).unwrap()).collect();
        out.sort();
        out
    }

    unsafe fn menu_verbs(cm: &IContextMenu) -> (i32, Vec<String>) {
        unsafe {
            let menu = CreatePopupMenu().unwrap();
            let loaded = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let count = GetMenuItemCount(Some(menu));
            let mut verbs = vec![];
            for i in 0..count.max(0) {
                let id = GetMenuItemID(menu, i);
                if (1..=0x7FFF).contains(&id)
                    && let Some(v) = super::super::menu_util::command_verb(cm, id as i32)
                {
                    verbs.push(v);
                }
            }
            DestroyMenu(menu).unwrap();
            loaded.ok().unwrap();
            (count, verbs)
        }
    }

    #[test]
    fn a_busy_clipboard_is_tried_again_and_other_errors_are_not() {
        let run = |busy: u32, last: Result<()>| {
            let mut calls = 0;
            let r = when_free(|| { calls += 1; if calls <= busy { Err(CLIPBRD_E_CANT_OPEN.into()) } else { last.clone() } });
            (calls, r.map_err(|e| e.code()))
        };
        assert_eq!(run(2, Ok(())), (3, Ok(())));
        assert_eq!(run(0, Err(E_FAIL.into())), (1, Err(E_FAIL)));
        assert_eq!(run(u32::MAX, Ok(())), (11, Err(CLIPBRD_E_CANT_OPEN)));
    }

    /// Data of another program without `CF_HDROP`, like a camera's: `Shell IDList Array` as this block or, for None, as a
    /// stream nobody asked for, and a "Preferred DropEffect".
    #[implement(IDataObject)]
    struct Offer { idlist: Option<Vec<u8>>, effect: Vec<u8>, _alive: std::sync::Arc<()> }

    impl Offer {
        fn formats() -> [FORMATETC; 2] {
            [w!("Shell IDList Array"), w!("Preferred DropEffect")].map(|name| FORMATETC { cfFormat: unsafe { RegisterClipboardFormatW(name) } as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 })
        }
    }

    impl IDataObject_Impl for Offer_Impl {
        fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
            use std::mem::ManuallyDrop;
            unsafe {
                let block = match Offer::formats().iter().position(|k| k.cfFormat == (*f).cfFormat) {
                    Some(0) => self.idlist.as_ref(),
                    Some(_) => Some(&self.effect),
                    None => return Err(DV_E_FORMATETC.into()),
                };
                let Some(block) = block else {
                    // whoever gets this medium holds `self` until it is released
                    let owner: IDataObject = self.to_interface();
                    return Ok(STGMEDIUM { tymed: TYMED_ISTREAM.0 as u32, u: STGMEDIUM_0 { pstm: ManuallyDrop::new(SHCreateMemStream(Some(&[0; 64]))) }, pUnkForRelease: ManuallyDrop::new(Some(owner.into())) });
                };
                let hg = GlobalAlloc(GMEM_MOVEABLE, block.len())?;
                std::ptr::copy_nonoverlapping(block.as_ptr(), GlobalLock(hg) as *mut u8, block.len());
                let _ = GlobalUnlock(hg);
                Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: ManuallyDrop::new(None) })
            }
        }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
            if Offer::formats().iter().any(|k| k.cfFormat == unsafe { (*f).cfFormat }) { S_OK } else { DV_E_FORMATETC }
        }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
            unsafe { if !out.is_null() { (*out).ptd = std::ptr::null_mut(); } }
            DATA_S_SAMEFORMATETC
        }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
        fn EnumFormatEtc(&self, dir: u32) -> Result<IEnumFORMATETC> {
            if dir != DATADIR_GET.0 as u32 { return Err(E_NOTIMPL.into()); }
            unsafe { SHCreateStdEnumFmtEtc(&Offer::formats()) }
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    }

    #[test]
    fn malformed_shell_items_of_another_program_are_ignored() {
        super::super::init();
        let alive = std::sync::Arc::new(());
        let read = |idlist: Option<&[u8]>, effect: &[u8]| {
            let o: IDataObject = Offer { idlist: idlist.map(<[u8]>::to_vec), effect: effect.to_vec(), _alive: alive.clone() }.into();
            (idlist_paths(&o), preferred_drop_effect(&o))
        };
        assert_eq!(read(Some(&[1, 0, 0]), &[2, 0]), (None, None)); // shorter than the first number of each
        assert_eq!(read(Some(&[1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x7F, 12, 0, 0, 0, 0, 0]), &[2, 0, 0, 0]), (None, Some(2)));
        assert_eq!(read(None, &[2, 0, 0, 0]), (None, Some(2)));
        assert_eq!(std::sync::Arc::strong_count(&alive), 1, "the stream was not released");
    }

    #[test]
    fn cut_portable_items_are_recognised_and_moved() {
        use super::super::{fileop::paste_data_object, portable::{ITEMS, PORTABLE, portable_rows}};
        super::super::init();
        let root = std::env::temp_dir().join(format!("rx-portable-cut-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (camera, to) = (root.join("camera"), root.join("to"));
        fs::create_dir_all(&camera).unwrap();
        fs::create_dir_all(&to).unwrap();
        for name in ["one", "two"] { fs::write(camera.join(name), b"photo").unwrap(); }
        // a folder on disk stands in for the camera; it is listed and cut as a camera's folder is
        let dir = PathBuf::from(PORTABLE).join("Synthetic camera");
        let it = item(&camera).unwrap();
        ITEMS.with_borrow_mut(|m| m.insert(dir.clone(), it));
        assert_eq!(portable_rows(&dir).unwrap().len(), 2);
        let listed = ["one", "two"].map(|name| dir.join(name));
        let shell: IDataObject = ui(HWND::default(), &listed).unwrap();
        let idlist = read_block(&shell, w!("Shell IDList Array"), |block| Some(block.to_vec()));
        let o: IDataObject = Offer { idlist, effect: DROPEFFECT_MOVE.0.to_ne_bytes().to_vec(), _alive: Default::default() }.into();
        let seen = idlist_paths(&o);
        let pasted = paste_data_object(HWND::default(), &o, &to);
        ITEMS.with_borrow_mut(|m| m.retain(|path, _| !path.starts_with(&dir)));
        let places = ["one", "two"].map(|name| (camera.join(name).exists(), to.join(name).exists()));
        let _ = fs::remove_dir_all(&root);
        assert_eq!(pasted, Ok(true));
        assert_eq!(places, [(false, true); 2]);
        assert_eq!(seen.as_deref(), Some(&listed[..]));
    }

    #[test]
    fn empty_selection_returns_invalid_arg() {
        super::super::init();
        for desktop in [false, true] {
            let cm_err = selection_ui::<IContextMenu>(HWND::default(), &[], desktop).unwrap_err();
            assert_eq!(cm_err.code(), E_INVALIDARG);
            let do_err = selection_ui::<IDataObject>(HWND::default(), &[], desktop).unwrap_err();
            assert_eq!(do_err.code(), E_INVALIDARG);
        }
    }

    #[test]
    fn mixed_selection_context_menu_targets_actual_folders() {
        super::super::init();
        let root = std::env::temp_dir().join(format!("rx-mixed-cm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let a = root.join("DirA").join("a.txt");
        let b = root.join("DirB").join("notes.txt");
        let decoy = root.join("DirA").join("notes.txt");
        let sub = root.join("DirB").join("Sub");
        fs::create_dir_all(a.parent().unwrap()).unwrap();
        fs::create_dir_all(&sub).unwrap();
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();

        let check_mixed = |paths: &[PathBuf]| unsafe {
            let cm: IContextMenu = selection_ui(HWND::default(), paths, false).unwrap();
            assert!(cm.cast::<IContextMenu2>().is_ok());
            assert!(cm.cast::<IContextMenu3>().is_ok());
            let (count, verbs) = menu_verbs(&cm);
            assert!(count > 0);
            assert!(verbs.iter().any(|v| v == "copy"));
            assert!(verbs.iter().any(|v| v == "delete"));
            assert!(verbs.iter().any(|v| v == "properties"));
            assert!(!verbs.iter().any(|v| v == "manage"), "must not bind as This PC: {verbs:?}");

            // Verify the IDataObject constructed inside SHCreateDefaultContextMenu holds the exact paths.
            let mut abs = Pidls(vec![]);
            for p in paths { abs.0.push(SHGetIDListFromObject(&item(p).unwrap()).unwrap()); }
            let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
            let cb: IContextMenuCB = CaptureDataPaths(seen.clone()).into();
            let cm_cb: IContextMenu = mixed_context_menu(HWND::default(), &mut abs.0, Some(cb)).unwrap();
            drop(abs);
            let (cb_count, _) = menu_verbs(&cm_cb);
            assert!(cb_count > 0);
            let got = canonical_sorted(&seen.lock().unwrap());
            assert_eq!(got, canonical_sorted(paths));
        };

        // 1. DirA\notes.txt does not exist yet
        check_mixed(&[a.clone(), b.clone()]);
        // 2. DirA\notes.txt exists as an unselected decoy in paths[0]'s folder
        fs::write(&decoy, b"decoy").unwrap();
        check_mixed(&[a.clone(), b.clone()]);
        // 3. Same-named files across different folders remain distinct
        check_mixed(&[decoy.clone(), b.clone()]);
        // 4. Mixed file + folder across different directories
        check_mixed(&[a.clone(), sub.clone()]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn size_flip_while_gated_requeues_the_ask_at_the_new_size() {
        use crate::thumbq::{Ask, THUMBS};
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicI32, Ordering as AO};
        // Mirrors the worker loop's steps with the real gate and queue: slot first (stale category),
        // pop, stale re-read, counted hand-back (#4267).
        let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old_raw = crate::THUMB_PX.swap(256, AO::Relaxed);
        let era = crate::wm::LISTING.bump();
        let cg = crate::listing::pictures::cache_gen();
        THUMBS.prune_era(era);
        THUMBS.look_anywhere();
        assert!(THUMBS.push_admitted(Ask { era, cgen: cg, row: 5, path: PathBuf::new(), make: false, time: 0, size: 0 }, || crate::wm::LISTING.current()));
        let holder = DecodeSlot::take_with(1); // the one large-size slot on a 4-core box
        let at_gate = Arc::new(AtomicBool::new(false));
        let requeued = Arc::new(AtomicBool::new(false));
        let gate_px_seen = Arc::new(AtomicI32::new(0));
        let worker = {
            let (at_gate, requeued, gate_px_seen) = (at_gate.clone(), requeued.clone(), gate_px_seen.clone());
            std::thread::spawn(move || {
                let gate_px = crate::thumb();
                gate_px_seen.store(gate_px, AO::Release);
                at_gate.store(true, AO::Release);
                let _slot = DecodeSlot::take_with(super::super::decode::decode_limit(gate_px, 4));
                let Ask { era, cgen, row, path, make, time, size } = THUMBS.next(|| crate::wm::LISTING.current());
                if cgen != crate::listing::pictures::cache_gen() { THUMBS.release(); return; }
                if stale_gate(gate_px) {
                    let ok = THUMBS.transfer(Ask { era, cgen, row, path, make, time, size }, || crate::wm::LISTING.current());
                    requeued.store(ok, AO::Release);
                }
            })
        };
        while !at_gate.load(AO::Acquire) { std::thread::yield_now(); }
        std::thread::sleep(std::time::Duration::from_millis(50)); // the worker is spinning in the gate, holding no ask
        assert!(!stale_gate(crate::thumb()), "before the flip the gate category matches");
        crate::THUMB_PX.store(96, AO::Relaxed); // the view size flips while the worker waits
        let flipped = crate::thumb();
        drop(holder);
        worker.join().unwrap();
        assert_ne!(gate_px_seen.load(AO::Acquire), flipped, "the flip really changed the size mid-wait");
        assert!(requeued.load(AO::Acquire), "a stale-category slot hands the ask back counted instead of decoding it stale (#4267)");
        let again = THUMBS.next(|| crate::wm::LISTING.current());
        assert_eq!(again.row, 5, "the ask is queued again, to be taken at the new size");
        THUMBS.release();
        crate::THUMB_PX.store(old_raw, AO::Relaxed);
        THUMBS.prune_era(crate::wm::LISTING.bump());
    }
}
