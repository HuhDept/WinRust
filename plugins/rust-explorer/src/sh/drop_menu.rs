//! Right-button drop menus, non-folder drop actions, shortcuts, and drag DropDescription helpers.
use std::{ffi::c_void, os::windows::ffi::OsStrExt, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, DataExchange::RegisterClipboardFormatW, Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE}, Ole::*, SystemServices::{MK_RBUTTON, MODIFIERKEYS_FLAGS}}, UI::{Shell::*, WindowsAndMessaging::*}}};
use winrust_common::tr;

struct MenuGuard(windows_sys::Win32::UI::WindowsAndMessaging::HMENU);
impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyMenu(self.0); }
        }
    }
}

fn portable_right_drop_menu(main: isize, pt: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{AppendMenuW, CreatePopupMenu, MF_SEPARATOR, MF_STRING, PostMessageW as SysPostMsg, SetForegroundWindow as SysSetFg, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL};
    let can_copy = allowed.0 & DROPEFFECT_COPY.0 != 0;
    let can_move = allowed.0 & DROPEFFECT_MOVE.0 != 0;
    if !can_copy && !can_move { return DROPEFFECT_NONE; }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let copy = tr!("rust_explorer.copy_here");
    let mov = tr!("rust_explorer.move_here");
    let cancel = tr!("rust_explorer.cancel_4");
    unsafe {
        let menu = MenuGuard(CreatePopupMenu());
        if menu.0.is_null() { return DROPEFFECT_NONE; }
        if can_copy { AppendMenuW(menu.0, MF_STRING, 1, wide(copy).as_ptr()); }
        if can_move { AppendMenuW(menu.0, MF_STRING, 2, wide(mov).as_ptr()); }
        AppendMenuW(menu.0, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu.0, MF_STRING, 0, wide(cancel).as_ptr());
        SysSetFg(main as _);
        let cmd = TrackPopupMenu(menu.0, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, main as _, std::ptr::null());
        let _ = SysPostMsg(main as _, WM_NULL, 0, 0);
        match cmd {
            1 => DROPEFFECT_COPY,
            2 => DROPEFFECT_MOVE,
            _ => DROPEFFECT_NONE,
        }
    }
}

/// A drag with the right button: the folder's own drop target shows Explorer's menu (copy, move or link here, and what other
/// programs add, such as "Extract here") and does what is chosen there. Portable (MTP) targets use a direct async popup.
pub(super) fn ask(main: isize, o: &IDataObject, paths: &[PathBuf], pt: &POINTL, allowed: DROPEFFECT, to: &Path) -> Result<DROPEFFECT> {
    let dest_buf = to.to_path_buf();
    if super::portable::is_portable(&dest_buf) && !paths.is_empty() {
        // A source without OLE's async handshake deletes its extraction when the drag ends: those files
        // are never moved, not even by choice.
        let ephemeral = super::drop_async::ephemeral_source(super::drop_async::async_capable(o), paths);
        let allowed = if ephemeral { DROPEFFECT(allowed.0 & !DROPEFFECT_MOVE.0) } else { allowed };
        let choice = portable_right_drop_menu(main, pt, allowed);
        if choice == DROPEFFECT_NONE { return Ok(DROPEFFECT_NONE); }
        let cut = choice == DROPEFFECT_MOVE;
        let paths = super::drop::to_do(paths.to_vec(), &dest_buf, !cut);
        if paths.is_empty() { return Ok(DROPEFFECT_NONE); }
        return Ok(super::drop_async::dispatch_drop(
            main,
            Some(o),
            paths,
            dest_buf,
            cut,
            choice,
            crate::actions::AfterTransfer::Refresh,
            ephemeral,
        ));
    }
    let h = HWND(main as *mut c_void);
    let mut eff = allowed;
    unsafe {
        let item: IShellItem = super::fileop::item(&dest_buf)?;
        let folder: IShellFolder = item.BindToHandler(None, &BHID_SFObject)?;
        let target: IDropTarget = folder.CreateViewObject(h)?;
        target.DragEnter(o, MK_RBUTTON, *pt, &mut eff)?;
        let _ = SetForegroundWindow(h); // a menu of a window in the background does not close by itself
        eff = allowed;
        if let Err(err) = target.Drop(o, MODIFIERKEYS_FLAGS(0), *pt, &mut eff) {
            let _ = target.DragLeave();
            return Err(err);
        }
        // a move within a drive answers "none", like Cancel: there the files are gone from their place
        if eff != DROPEFFECT_NONE || paths.iter().any(|p| p.symlink_metadata().is_err()) { crate::undo::record_unsupported(); }
        let _ = PostMessageW(Some(h), crate::WM_APP, WPARAM(0), LPARAM(0));
    }
    Ok(eff)
}

/// Handles a right-button drop: folders open the shell menu via `ask`, while Recycle Bin / program targets ask via a
/// small confirmation menu instead of deleting or launching silently. Returns `None` when the caller should proceed normally.
pub(super) fn handle_right_drop(main: isize, o: &IDataObject, dragged: &[PathBuf], pt: &POINTL, allowed: DROPEFFECT, to: &DropAt, before_menu: impl FnOnce(DROPEFFECT)) -> Option<Result<DROPEFFECT>> {
    match to {
        DropAt::Folder(dir) if dragged.is_empty() || !super::drop::from_bin(dragged) => {
            before_menu(DROPEFFECT_COPY); // clear the drag image before showing the menu
            Some(ask(main, o, dragged, pt, allowed, dir))
        }
        DropAt::Bin(_) => {
            before_menu(DROPEFFECT_MOVE);
            let act = winrust_common::tr!("rust_explorer.move_to_recycle_bin");
            (!confirm_drop_menu(main, pt, act)).then_some(Ok(DROPEFFECT_NONE))
        }
        DropAt::File(target) => {
            before_menu(DROPEFFECT_LINK);
            let name = target.file_name().unwrap_or_default().to_string_lossy();
            let act = winrust_common::trf!("rust_explorer.open_with_2", name = name);
            (!confirm_drop_menu(main, pt, &act)).then_some(Ok(DROPEFFECT_NONE))
        }
        _ => None,
    }
}

/// Shows a minimal right-drag action menu for non-folder targets (Recycle Bin, executables) so right-dragging never acts silently.
pub(super) fn confirm_drop_menu(main: isize, pt: &POINTL, action: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{AppendMenuW, CreatePopupMenu, DestroyMenu, MF_STRING, SetForegroundWindow as SysSetFg, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let cancel = winrust_common::tr!("rust_explorer.cancel_2");
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() { return false; }
        AppendMenuW(menu, MF_STRING, 1, wide(action).as_ptr());
        AppendMenuW(menu, MF_STRING, 0, wide(cancel).as_ptr());
        SysSetFg(main as _);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, main as _, std::ptr::null());
        DestroyMenu(menu);
        cmd == 1
    }
}

/// What lies under a drop: a folder (its folder), the Recycle Bin, or a file to run with the dropped files (#1055).
pub(super) enum DropAt { Folder(PathBuf), Bin(PathBuf), File(PathBuf) }

impl DropAt {
    pub(super) fn path(&self) -> &Path {
        match self { DropAt::Folder(p) | DropAt::Bin(p) | DropAt::File(p) => p }
    }
}

/// Only programs take dropped files (Explorer's rule): a slip onto a document or a script must not open it.
pub fn takes_files(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["exe", "com", "bat", "cmd", "lnk"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub(super) fn drop_args(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" ")
}

/// Runs `target` with the dropped files as its command line, like Explorer's drop on a file (#1055).
pub fn open_with_files(h: HWND, target: &Path, paths: &[PathBuf]) {
    let params = drop_args(paths);
    let target = target.to_path_buf();
    let hw = h.0 as usize;
    std::thread::spawn(move || unsafe {
        let _com = crate::actions::ComGuard::init_sta();
        let run_as = crate::actions::link_runas(&target);
        crate::actions::shell_execute_path(hw as windows_sys::Win32::Foundation::HWND, &target, Some(&params), run_as);
    });
}

/// Creates a `.lnk` shortcut to `src` in folder `dest` and returns the file it made (#1017).
pub fn create_shortcut(src: &Path, dest: &Path) -> std::result::Result<PathBuf, String> {
    let name = src.file_name().ok_or_else(|| "no file name".to_string())?.to_string_lossy();
    write_shortcut(src, "", crate::jobs::free_name(dest, &format!("{name} - Shortcut.lnk"), false))
}

/// Writes the shortcut file `lnk` to `src`, started with `args`, and returns it.
pub fn write_shortcut(src: &Path, args: &str, lnk: PathBuf) -> std::result::Result<PathBuf, String> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let src_w = wide(src);
    let dir_w = src.parent().map(wide);
    let lnk_w = wide(&lnk);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        link.SetPath(PCWSTR(src_w.as_ptr())).map_err(|e| e.message())?;
        if let Some(d) = dir_w.as_ref() {
            let _ = link.SetWorkingDirectory(PCWSTR(d.as_ptr()));
        }
        if !args.is_empty() { link.SetArguments(&HSTRING::from(args)).map_err(|e| e.message())?; }
        link.cast::<IPersistFile>().map_err(|e| e.message())?.Save(PCWSTR(lnk_w.as_ptr()), true).map_err(|e| e.message())?;
    }
    Ok(lnk)
}


#[repr(C)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct DropDesc { pub(super) kind: i32, pub(super) message: [u16; 260], pub(super) insert: [u16; 260] }

fn drop_desc_format() -> FORMATETC {
    unsafe { FORMATETC { cfFormat: RegisterClipboardFormatW(w!("DropDescription")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 } }
}

/// Remember the source's own drag caption (for example 移动) so it can be restored after leaving an insertion gap.
pub(super) fn take_drop_description(o: &IDataObject) -> Option<Vec<u8>> {
    unsafe {
        let mut m = o.GetData(&drop_desc_format()).ok()?;
        let p = GlobalLock(m.u.hGlobal) as *const u8;
        if p.is_null() { ReleaseStgMedium(&mut m); return None; }
        let n = GlobalSize(m.u.hGlobal);
        let out = std::slice::from_raw_parts(p, n).to_vec();
        let _ = GlobalUnlock(m.u.hGlobal);
        ReleaseStgMedium(&mut m);
        Some(out)
    }
}

fn put_drop_desc(o: &IDataObject, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false; };
        let p = GlobalLock(hg) as *mut u8;
        if p.is_null() { let _ = GlobalFree(Some(hg)); return false; }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(hg);
        let mut med = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
        let ok = o.SetData(&drop_desc_format(), &med, true).is_ok();
        if !ok { ReleaseStgMedium(&mut med); }
        ok
    }
}

/// Set the shell's little drag caption to "插入" while the pointer is in an insertion gap; restore the original
/// caption elsewhere. Only the target has the live pointer position, so it updates this on the drag IDataObject.
pub(super) fn set_drop_description(o: &IDataObject, inserting: bool, original: Option<&[u8]>) -> bool {
    if !inserting
        && let Some(bytes) = original { return put_drop_desc(o, bytes); }
    let msg = if inserting {
        tr!("rust_explorer.insert")
    } else {
        tr!("rust_explorer.move")
    };
    let mut d = DropDesc { kind: 2, message: [0; 260], insert: [0; 260] };
    for (slot, ch) in d.message.iter_mut().zip(msg.encode_utf16()) { *slot = ch; }
    let bytes = unsafe { std::slice::from_raw_parts(&d as *const _ as *const u8, std::mem::size_of::<DropDesc>()) };
    put_drop_desc(o, bytes)
}

