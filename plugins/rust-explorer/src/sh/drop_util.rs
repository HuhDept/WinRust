use std::{ffi::c_void, os::windows::fs::MetadataExt, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*, SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS}}, UI::{Shell::*, WindowsAndMessaging::*}}};
use super::clip::ui;
pub use super::drop_menu::{create_shortcut, open_with_files, takes_files, write_shortcut};
pub(super) use super::drop_menu::{DropAt, ask, handle_right_drop, set_drop_description, take_drop_description};
#[cfg(test)]
pub(super) use super::drop_menu::{DropDesc, drop_args};

/// 桌面拖动不走 `SHDoDragDrop` 的默认拖拽图合成，避免在 Windows 11 上出现白底大图标覆盖桌面吸附预览。
#[implement(IDropSource)]
struct PlainDropSource;

impl IDropSource_Impl for PlainDropSource_Impl {
    fn QueryContinueDrag(&self, escape_pressed: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape_pressed.as_bool() { DRAGDROP_S_CANCEL }
        else if !keys.contains(MK_LBUTTON) && !keys.contains(MK_RBUTTON) { DRAGDROP_S_DROP }
        else { S_OK }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT { DRAGDROP_S_USEDEFAULTCURSORS }
}

/// A drag of archive extracts is copy-only: the files are a temporary extraction, not the user's originals.
fn drag_effects(copy_only: bool) -> DROPEFFECT {
    if copy_only { DROPEFFECT_COPY | DROPEFFECT_LINK } else { DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK }
}

fn ci_eq(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
    let (x, y) = (a.to_string_lossy(), b.to_string_lossy());
    x.to_lowercase() == y.to_lowercase() // Unicode case folding, not just ASCII
}

/// The first path component below `root`, when `path` is strictly inside `root`.
fn first_below(root: &Path, path: &Path) -> Option<std::ffi::OsString> {
    let mut root = root.components();
    let mut path = path.components();
    loop {
        match root.next() {
            Some(expected) => {
                let part = path.next()?;
                if !ci_eq(expected.as_os_str(), part.as_os_str()) { return None; }
            }
            None => return path.next().map(|c| c.as_os_str().to_os_string()),
        }
    }
}

/// `p` in long or 8.3 form: drag sources report `%TEMP%` under its 8.3 alias (`USUARIO~1`) or its long name.
/// A stack buffer covers the usual paths; a long one falls back to the heap.
fn resolved_path(p: &Path, long: bool) -> Option<PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let ask = |buf: &mut [u16]| unsafe {
        if long {
            windows_sys::Win32::Storage::FileSystem::GetLongPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
        } else {
            windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
        }
    };
    let mut stack = [0u16; 512];
    let n = ask(&mut stack);
    if n > 0 && (n as usize) < stack.len() {
        return Some(PathBuf::from(std::ffi::OsString::from_wide(&stack[..n as usize])));
    }
    let mut heap = vec![0u16; 32768];
    let n = ask(&mut heap);
    (n > 0 && (n as usize) < heap.len()).then(|| PathBuf::from(std::ffi::OsString::from_wide(&heap[..n as usize])))
}

/// Archive viewers' own extraction folders directly under `%TEMP%` (7-Zip's `7z...`, WinRAR's
/// `Rar$...`, Bandizip's `Temp1_...`, WinRust's `WinRust-zip`). Those files belong to the source and
/// disappear as soon as the drag ends, unlike ordinary user files that happen to live under `%TEMP%`.
fn extraction_folder_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    name.starts_with("winrust-zip") || name.starts_with("7z") || name.starts_with("rar$") || name.starts_with("temp1_")
}

/// Drops the verbatim prefix (`\\?\C:\...` -> `C:\...`, `\\?\UNC\server\...` -> `\\server\...`)
/// so component comparison sees the same path the drag source spells either way.
fn plain(p: &Path) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let w: Vec<u16> = p.as_os_str().encode_wide().collect();
    if w.len() >= 4 && w[0] == '\\' as u16 && w[1] == '\\' as u16 && w[2] == '?' as u16 && w[3] == '\\' as u16 {
        let is_unc = w.len() >= 8
            && ['U' as u16, 'N' as u16, 'C' as u16, '\\' as u16].iter().zip(&w[4..8]).all(|(want, got)| *got == *want || *got == want + 32);
        if is_unc {
            let mut out = vec!['\\' as u16, '\\' as u16];
            out.extend_from_slice(&w[8..]);
            return PathBuf::from(std::ffi::OsString::from_wide(&out));
        }
        return PathBuf::from(std::ffi::OsString::from_wide(&w[4..]));
    }
    p.to_path_buf()
}

fn is_extraction_under(root: &Path, path: &Path) -> bool {
    let root = plain(root);
    let path = plain(path);
    let Some(name) = first_below(&root, &path).filter(|n| extraction_folder_name(n)) else { return false };
    // The first level must be a real folder: an ordinary file directly in temp whose name starts
    // like a viewer's folder, or a junction reusing that name, is not an extraction.
    match std::fs::symlink_metadata(root.join(&name)) {
        Ok(m) => m.is_dir() && m.file_attributes() & 0x400 == 0,
        Err(_) => false,
    }
}

/// Whether `p` lies in an archive viewer's extraction folder under the user's temporary folder.
pub(super) fn is_extraction_temp(p: &Path) -> bool {
    let temp = std::env::temp_dir();
    if is_extraction_under(&temp, p) { return true; }
    // The source may name the same folder through its 8.3 alias. The alias is resolved on the temp
    // folder itself, so a `p` that does not exist yet (or is unreadable) is still recognised.
    if let Some(short) = resolved_path(&temp, false) {
        if is_extraction_under(&short, p) { return true; }
    }
    if let Some(long) = resolved_path(&temp, true) {
        if let Some(lp) = resolved_path(p, true) { return is_extraction_under(&long, &lp); }
    }
    false
}

/// Starts an OLE drag of `paths`. `copy_only` withholds MOVE for files that are only archive extracts.
/// A non-null `list` supplies the shell's default drag image; desktop icon drags pass null and draw
/// their own live, snapped target preview.
pub fn drag(h: *mut c_void, list: *mut c_void, paths: &[PathBuf], copy_only: bool) -> Result<()> {
    let hwnd = HWND(h);
    let data = drag_data(hwnd, paths)?;
    let allowed = drag_effects(copy_only);
    drag_object(hwnd, list, &data, allowed)
}

pub(super) fn drag_object(hwnd: HWND, list: *mut c_void, data: &IDataObject, allowed: DROPEFFECT) -> Result<()> {
    unsafe {
        if list.is_null() {
            let src: IDropSource = PlainDropSource.into();
            let mut eff = DROPEFFECT_NONE;
            DoDragDrop(data, &src, allowed, &mut eff).ok()?;
            return Ok(());
        }
        if let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) {
            let mut pt = POINT::default();
            let ppt = if GetCursorPos(&mut pt).is_ok() {
                let mut c = windows_sys::Win32::Foundation::POINT { x: pt.x, y: pt.y };
                let _ = windows_sys::Win32::Graphics::Gdi::ScreenToClient(list, &mut c);
                pt.x = c.x;
                pt.y = c.y;
                Some(&pt as *const POINT)
            } else {
                None
            };
            let _ = helper.InitializeFromWindow(Some(HWND(list)), ppt, data);
        }
        SHDoDragDrop(Some(hwnd), data, None, allowed)?;
        Ok(())
    }
}

pub(super) fn has_hdrop_format(data: &IDataObject) -> bool {
    unsafe {
        let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        data.QueryGetData(&fmt) == S_OK
    }
}

pub(super) fn virtual_drop_effect(allowed: DROPEFFECT) -> DROPEFFECT {
    let copy = DROPEFFECT(DROPEFFECT_COPY.0 & allowed.0);
    if copy != DROPEFFECT_NONE { copy } else { DROPEFFECT(DROPEFFECT_MOVE.0 & allowed.0) }
}

/// Delegates a delayed/empty-`CF_HDROP` drag (e.g. Bandizip Fast Drag & Drop) to the folder's own Shell
/// `IDropTarget` so registered `Directory\shellex\DragDropHandlers` receive the destination folder directly.
pub(super) fn drop_onto_folder_at(h: HWND, data: &IDataObject, to: &PathBuf, pt: POINTL, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT) -> Result<DROPEFFECT> {
    unsafe {
        let dest = super::fileop::item(to)?;
        let folder: IShellFolder = dest.BindToHandler(None, &BHID_SFObject)?;
        let target: IDropTarget = folder.CreateViewObject(h)?;
        drop_onto_target(&target, data, pt, keys, allowed)
    }
}

fn drop_onto_target(target: &IDropTarget, data: &IDataObject, pt: POINTL, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT) -> Result<DROPEFFECT> {
    unsafe {
        let mut eff = allowed;
        target.DragEnter(data, MK_LBUTTON | keys, pt, &mut eff)?;
        if eff == DROPEFFECT_NONE { let _ = target.DragLeave(); return Ok(DROPEFFECT_NONE); }
        let mut drop_eff = allowed;
        if let Err(err) = target.Drop(data, keys, pt, &mut drop_eff) { let _ = target.DragLeave(); return Err(err); }
        Ok(drop_eff)
    }
}

fn drop_virtual_folder_sync(h: HWND, data: &IDataObject, dir: &PathBuf, pt: POINTL, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT) -> Result<DROPEFFECT> {
    if has_hdrop_format(data) {
        drop_onto_folder_at(h, data, dir, pt, keys, allowed)
    } else if super::fileop::paste_data_object(h, data, dir)? {
        Ok(DROPEFFECT(DROPEFFECT_COPY.0 & allowed.0))
    } else {
        Ok(DROPEFFECT_NONE)
    }
}

struct VirtualDropJob {
    id: u64,
    main: isize,
    marshaled: super::drop_async::MarshaledDataObject,
    dir: PathBuf,
    pt: POINTL,
    keys: MODIFIERKEYS_FLAGS,
    allowed: DROPEFFECT,
    pidls: Vec<(PathBuf, super::portable::PortablePidl)>,
}

fn run_virtual_drop_worker(job: VirtualDropJob) -> crate::actions::ShellTransferDone {
    if let Err(e) = unsafe { OleInitialize(None) } {
        // Avoid calling COM Release / CoReleaseMarshalData on a thread without COM initialized.
        std::mem::forget(job.marshaled);
        return crate::actions::external_done(job.id, false, false, Some(e.to_string()));
    }
    let res = {
        let _portable = super::portable::enter_portable(job.pidls);
        unsafe { job.marshaled.unmarshal() }.and_then(|data| {
            drop_virtual_folder_sync(HWND(job.main as *mut c_void), &data, &job.dir, job.pt, job.keys, job.allowed)
        })
    };
    unsafe { OleUninitialize() };
    match res {
        Ok(eff) => {
            let ok = eff != DROPEFFECT_NONE;
            crate::actions::external_done(job.id, ok, ok, None)
        }
        Err(e) => {
            let msg = match super::failed(e) {
                super::Outcome::Failed(s) => Some(s),
                super::Outcome::Done | super::Outcome::Cancelled => None,
            };
            crate::actions::external_done(job.id, false, false, msg)
        }
    }
}

pub(super) fn drop_virtual_folder(main: isize, data: &IDataObject, dir: &PathBuf, pt: POINTL, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT) -> Result<DROPEFFECT> {
    let eff_hint = virtual_drop_effect(allowed);
    if main != 0 && eff_hint != DROPEFFECT_NONE
        && let Some(async_id) = super::drop_async::begin_async_drop(Some(data), eff_hint) {
            match super::drop_async::MarshaledDataObject::marshal(data) {
                Ok(marshaled) => {
                    let pidls = super::portable::marshal_portable(&[], dir);
                    let transfer_id = crate::actions::register_external(crate::actions::AfterTransfer::Refresh, Some(async_id));
                    let job = VirtualDropJob { id: transfer_id, main, marshaled, dir: dir.clone(), pt, keys, allowed, pidls };
                    let spawned = std::thread::Builder::new().name("virtual-drop".into()).spawn(move || {
                        let done = run_virtual_drop_worker(job);
                        let _ = crate::wm::SHELL_TRANSFER.post(main, done);
                    });
                    if spawned.is_ok() {
                        return Ok(super::drop_async::drop_return_effect(eff_hint == DROPEFFECT_COPY, eff_hint));
                    }
                    crate::actions::cancel_external(transfer_id);
                    return Ok(DROPEFFECT_NONE);
                }
                Err(_) => super::drop_async::end_async_drop(Some(async_id), false),
            }
        }
    let h = HWND(main as *mut c_void);
    let eff = drop_virtual_folder_sync(h, data, dir, pt, keys, allowed)?;
    if eff != DROPEFFECT_NONE { crate::undo::record_unsupported(); }
    unsafe { let _ = PostMessageW(Some(h), crate::WM_APP, WPARAM(0), LPARAM(0)); }
    Ok(eff)
}

pub(super) fn hdrop_paths(o: &IDataObject) -> Result<Vec<PathBuf>> {
    unsafe {
        let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let mut med = o.GetData(&fmt)?;
        let hd = HDROP(med.u.hGlobal.0);
        let mut out = vec![];
        for i in 0..DragQueryFileW(hd, u32::MAX, None) {
            let mut buf = vec![0u16; DragQueryFileW(hd, i, None) as usize + 1];
            let n = DragQueryFileW(hd, i, Some(&mut buf)) as usize;
            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        }
        ReleaseStgMedium(&mut med);
        Ok(out)
    }
}

pub(super) fn drag_data(hwnd: HWND, paths: &[PathBuf]) -> Result<IDataObject> {
    let data: IDataObject = ui(hwnd, paths)?;
    // Advertise async drop capability so Shell targets (including right-drag CFSFolder) transfer off our UI thread.
    if let Ok(cap) = data.cast::<IDataObjectAsyncCapability>() {
        let _ = unsafe { cap.SetAsyncMode(true) };
    }
    // A preference, not a restriction. Shell targets can still negotiate a move or an explicit link.
    if !paths.is_empty() && paths.iter().all(|p| p.is_absolute()) {
        // A read-only shell provider can reject SetData. Keep its original drag usable.
        let _ = super::clip::set_preference(&data, DROPEFFECT_COPY.0);
    }
    Ok(data)
}
#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::tr;
    use super::super::{clip::preferred_drop_effect, fileop::{drop_onto_folder, item}};

    #[test]
    fn chat_drag_real_paths_and_copy_preference() {
        unsafe { OleInitialize(None).unwrap() };
        let root = std::env::temp_dir().join(format!("wr-drag-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let paths = [root.join("照片 測試.txt"), root.join("second.txt")];
        for p in &paths { std::fs::write(p, b"drag fixture").unwrap(); }
        let (actual, effect) = {
            let data = drag_data(HWND::default(), &paths).unwrap();
            (hdrop_paths(&data).unwrap(), preferred_drop_effect(&data))
        };
        let same = actual.len() == paths.len() && actual.iter().zip(&paths).all(|(a, b)| a.canonicalize().unwrap() == b.canonicalize().unwrap());
        for p in &paths { std::fs::remove_file(p).unwrap(); }
        std::fs::remove_dir(root).unwrap();
        unsafe { OleUninitialize() };
        assert!(same);
        assert_eq!(effect, Some(DROPEFFECT_COPY.0));
    }

    #[test]
    fn chat_drag_shell_receiver_keeps_sources_and_copies_exact_files() {
        unsafe { OleInitialize(None).unwrap() };
        let root = std::env::temp_dir().join(format!("wr-chat-copy-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let dest = root.join("收件區");
        std::fs::create_dir(&dest).unwrap();
        let paths = [root.join("測試 中文.txt"), root.join("second.bin")];
        for (i, p) in paths.iter().enumerate() { std::fs::write(p, [i as u8, 0, 255]).unwrap(); }
        {
            let data = drag_data(HWND::default(), &paths).unwrap();
            let folder = item(&dest).unwrap();
            drop_onto_folder(HWND::default(), &data, &folder).unwrap();
        }
        for _ in 0..100 {
            if paths.iter().all(|p| dest.join(p.file_name().unwrap()).is_file()) { break; }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 2);
        for (i, p) in paths.iter().enumerate() {
            let copy = dest.join(p.file_name().unwrap());
            assert_eq!(std::fs::read(p).unwrap(), [i as u8, 0, 255]);
            assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(p).unwrap());
            std::fs::remove_file(copy).unwrap();
            std::fs::remove_file(p).unwrap();
        }
        std::fs::remove_dir(dest).unwrap();
        std::fs::remove_dir(root).unwrap();
        unsafe { OleUninitialize() };
    }

    #[test]
    fn drop_description_turns_into_insert_and_restores() {
        unsafe { OleInitialize(None).unwrap() };
        let p = std::env::temp_dir().join(format!("wr-dropdesc-{}.txt", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        let data = drag_data(HWND::default(), std::slice::from_ref(&p)).unwrap();
        let orig = take_drop_description(&data);
        assert!(set_drop_description(&data, true, orig.as_deref()));
        let raw = take_drop_description(&data).unwrap();
        let d = unsafe { &*(raw.as_ptr() as *const DropDesc) };
        let want: Vec<u16> = tr!("rust_explorer.insert").encode_utf16().collect();
        assert_eq!(d.kind, 2);
        assert_eq!(&d.message[..want.len()], &want[..]);
        assert!(set_drop_description(&data, false, orig.as_deref()));
        let after = take_drop_description(&data).unwrap();
        assert!(orig.as_ref().is_none_or(|o| *o == after));
        let _ = std::fs::remove_file(&p);
        unsafe { OleUninitialize() };
    }

    #[test]
    fn declined_drop_preserves_none_instead_of_drag_enter_move() {
        #[implement(IDropTarget)]
        struct DeclineAtDrop;
        impl IDropTarget_Impl for DeclineAtDrop_Impl {
            fn DragEnter(&self, _: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, eff: *mut DROPEFFECT) -> Result<()> {
                unsafe { *eff = DROPEFFECT_MOVE; }
                Ok(())
            }
            fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, eff: *mut DROPEFFECT) -> Result<()> {
                unsafe { *eff = DROPEFFECT_MOVE; }
                Ok(())
            }
            fn DragLeave(&self) -> Result<()> { Ok(()) }
            fn Drop(&self, _: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, eff: *mut DROPEFFECT) -> Result<()> {
                unsafe { *eff = DROPEFFECT_NONE; }
                Ok(())
            }
        }
        unsafe { OleInitialize(None).unwrap() };
        let p = std::env::temp_dir().join(format!("wr-decline-{}.txt", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        let data = drag_data(HWND::default(), std::slice::from_ref(&p)).unwrap();
        let target: IDropTarget = DeclineAtDrop.into();
        let res = drop_onto_target(&target, &data, POINTL { x: 0, y: 0 }, MODIFIERKEYS_FLAGS(0), DROPEFFECT_MOVE).unwrap();
        let _ = std::fs::remove_file(&p);
        unsafe { OleUninitialize() };
        assert_eq!(res, DROPEFFECT_NONE);
    }

    #[test]
    fn archive_extract_drags_never_offer_move() {
        let all = drag_effects(false);
        assert_eq!(all.0 & DROPEFFECT_MOVE.0, DROPEFFECT_MOVE.0);
        let copy_only = drag_effects(true);
        assert_eq!(copy_only.0 & DROPEFFECT_COPY.0, DROPEFFECT_COPY.0);
        assert_eq!(copy_only.0 & DROPEFFECT_MOVE.0, 0);
    }

    #[test]
    fn only_known_extraction_folders_under_temp_are_recognised() {
        let temp = std::env::temp_dir();
        let root = temp.join(format!("7zTEST{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("inner.txt");
        std::fs::write(&file, b"x").unwrap();
        assert!(is_extraction_temp(&file));
        assert!(is_extraction_temp(&root));
        // verbatim spelling of the same extraction (what some shell paths hand over)
        let verbatim = PathBuf::from(format!(r"\\?\{}", file.display()));
        assert!(is_extraction_temp(&verbatim), "verbatim path {verbatim:?} is an extraction under temp");
        assert_eq!(plain(Path::new(r"\\?\UNC\server\share\temp\7z1\a.txt")), Path::new(r"\\server\share\temp\7z1\a.txt"));
        assert_eq!(plain(Path::new(r"\\?\unc\server\share\temp\7z1\a.txt")), Path::new(r"\\server\share\temp\7z1\a.txt"));
        assert_eq!(plain(Path::new(r"\\?\C:\Temp\7z1\a.txt")), Path::new(r"C:\Temp\7z1\a.txt"));
        if let Some(short) = resolved_path(&file, false) {
            assert!(is_extraction_temp(&short), "short path {short:?} is still an extraction under temp");
        }
        let mut made = Vec::new();
        for name in [format!("Rar$DIa0.{}", std::process::id()), format!("WinRust-zip-test{}", std::process::id()), format!("Temp1_abc{}", std::process::id())] {
            let dir = temp.join(&name);
            std::fs::create_dir_all(dir.join("123-0")).unwrap();
            std::fs::write(dir.join("123-0").join("a.txt"), b"x").unwrap();
            assert!(is_extraction_temp(&dir.join("123-0").join("a.txt")), "{name}");
            made.push(dir);
        }
        // under temp, but an ordinary file rather than a viewer's extraction folder
        assert!(!is_extraction_temp(&temp.join(format!("rx-temppath-{}", std::process::id())).join("inner.txt")));
        // a plain file directly in temp whose name starts like an extraction folder is not one
        let ordinary = temp.join(format!("7z-ordinary-{}.txt", std::process::id()));
        std::fs::write(&ordinary, b"x").unwrap();
        assert!(!is_extraction_temp(&ordinary), "ordinary file with a viewer prefix must not be staged");
        let _ = std::fs::remove_file(&ordinary);
        // the viewer's folder name outside temp is not an extraction
        assert!(!is_extraction_temp(&temp.parent().unwrap().join("WinRust-zip").join("a.txt")));
        // a junction under temp reusing a viewer's folder name is not an extraction either
        let target = temp.join(format!("rx-junc-target-{}", std::process::id()));
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("mine.txt"), b"x").unwrap();
        let junction = temp.join(format!("7zJUNC{}", std::process::id()));
        let linked = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if linked {
            assert!(!is_extraction_temp(&junction.join("mine.txt")), "junction named like an extraction");
            let _ = std::fs::remove_dir(&junction);
        }
        let _ = std::fs::remove_dir_all(&target);
        let _ = std::fs::remove_dir_all(&root);
        for dir in made { let _ = std::fs::remove_dir_all(dir); }
    }

    #[test]
    fn plain_drop_source_continues_drops_and_cancels_correctly() {
        let src: IDropSource = PlainDropSource.into();
        unsafe {
            assert_eq!(src.QueryContinueDrag(false, MK_LBUTTON), S_OK);
            assert_eq!(src.QueryContinueDrag(false, MK_RBUTTON), S_OK);
            assert_eq!(src.QueryContinueDrag(false, MODIFIERKEYS_FLAGS(0)), DRAGDROP_S_DROP);
            assert_eq!(src.QueryContinueDrag(true, MK_LBUTTON), DRAGDROP_S_CANCEL);
            assert_eq!(src.GiveFeedback(DROPEFFECT_MOVE), DRAGDROP_S_USEDEFAULTCURSORS);
        }
    }
}
