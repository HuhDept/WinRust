use std::{ffi::c_void, path::PathBuf};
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

/// Starts an OLE drag of `paths`. A non-null `list` attaches an Explorer-style translucent drag preview
/// bitmap (with multi-item stack & count badge and drop-description text), falling back to the list
/// window only if bitmap creation fails; desktop icon drags pass null and draw their own live, snapped preview.
pub fn drag(h: *mut c_void, list: *mut c_void, paths: &[PathBuf]) -> Result<()> {
    let hwnd = HWND(h);
    let data = drag_data(hwnd, paths)?;
    let has_image = !list.is_null() && unsafe { super::drag_image::attach(&data, paths) };
    drag_object_inner(hwnd, list, &data, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK, has_image)
}

pub(super) fn drag_object(hwnd: HWND, list: *mut c_void, data: &IDataObject, allowed: DROPEFFECT) -> Result<()> {
    drag_object_inner(hwnd, list, data, allowed, false)
}

fn drag_object_inner(hwnd: HWND, list: *mut c_void, data: &IDataObject, allowed: DROPEFFECT, image_attached: bool) -> Result<()> {
    unsafe {
        if list.is_null() {
            let src: IDropSource = PlainDropSource.into();
            let mut eff = DROPEFFECT_NONE;
            DoDragDrop(data, &src, allowed, &mut eff).ok()?;
            return Ok(());
        }
        if !image_attached
            && let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)
        {
            if let Ok(helper2) = helper.cast::<IDragSourceHelper2>() {
                let _ = helper2.SetFlags(DSH_ALLOWDROPDESCRIPTIONTEXT.0 as u32);
            }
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
pub(super) fn drag_data_for_test(hwnd: HWND, paths: &[PathBuf]) -> Result<IDataObject> {
    drag_data(hwnd, paths)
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
