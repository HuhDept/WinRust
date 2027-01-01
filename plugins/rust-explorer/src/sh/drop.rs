use std::{ffi::c_void, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*, SystemServices::{MK_RBUTTON, MODIFIERKEYS_FLAGS}}, UI::{Shell::*, WindowsAndMessaging::*}}};
use super::{fileop::has_virtual_files, drop_util::{DropAt, drop_virtual_folder, handle_right_drop, has_hdrop_format, hdrop_paths, takes_files, open_with_files, create_shortcut, virtual_drop_effect}};

mod background;
pub(super) mod lifetime;

#[implement(IDropTarget)]
struct DropT { main: isize, own: isize, dragged: std::cell::RefCell<Vec<PathBuf>>, pin: std::cell::Cell<bool>, pin_ok: std::cell::Cell<bool>, lit: std::cell::Cell<isize>, right: std::cell::Cell<bool>, async_ok: std::cell::Cell<bool>, helper: Option<IDropTargetHelper>, helper_active: std::cell::Cell<bool>, virtual_files: std::cell::Cell<bool>, data: std::cell::RefCell<Option<IDataObject>>, orig_desc: std::cell::RefCell<Option<Vec<u8>>>, desc_set: std::cell::Cell<bool> }

/// 桌面图标拖回桌面列表时禁用 `IDropTargetHelper`，只保留桌面自绘的半透明吸附预览，避免叠加白底浮动图。
fn should_use_drop_helper(desk_dragging: bool, on_desk_list: bool) -> bool { !(desk_dragging && on_desk_list) }

/// `ephemeral`: the dragged files come from an archive viewer's temp extraction that disappears when the
/// drag ends (and the source has no async drop handshake), so a drag from there is always a copy.
pub(super) fn transfer(keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT, paths: &[PathBuf], to: &std::path::Path, ephemeral: bool) -> DROPEFFECT {
    // Even a move-only drag (or Shift) from a temp extraction must copy: staging always copies, so
    // report COPY consistently instead of a MOVE the source would delete its files for.
    if ephemeral { return DROPEFFECT_COPY; }
    DROPEFFECT(crate::drop_effect::choose(keys.0, allowed.0, paths, to))
}

/// What a drop onto `to` really has to do: nothing for a folder onto itself, or a move into the folder it is in.
pub(super) fn to_do(paths: Vec<PathBuf>, to: &std::path::Path, copy: bool) -> Vec<PathBuf> {
    paths.into_iter().filter(|p| !to.starts_with(p) && (copy || p.parent() != Some(to))).collect()
}

pub(super) struct DropPreview<'a> {
    helper: Option<&'a IDropTargetHelper>,
    data: Option<&'a IDataObject>,
    point: POINT,
}

impl<'a> DropPreview<'a> {
    pub(super) fn new(helper: Option<&'a IDropTargetHelper>, active: &std::cell::Cell<bool>, data: Option<&'a IDataObject>, pt: &POINTL) -> Self {
        let helper = if active.replace(false) { helper } else { None };
        Self { helper, data, point: POINT { x: pt.x, y: pt.y } }
    }

    pub(super) fn finish(&mut self, eff: DROPEFFECT) {
        if let Some(helper) = self.helper.take() {
            unsafe {
                match self.data {
                    Some(data) => { let _ = helper.Drop(data, &self.point, eff); }
                    None => { let _ = helper.DragLeave(); }
                }
            }
        }
    }
}

impl Drop for DropPreview<'_> {
    // OLE does not send DragLeave after Drop, even when Drop returns an error.
    fn drop(&mut self) { self.finish(DROPEFFECT_NONE); }
}

pub(super) fn warn_virtual_drop(main: isize, data: &IDataObject, error: &Error) {
    use crate::actions::{AfterTransfer, cancel_external, external_done, register_external};
    if main == 0 { return; }
    let super::Outcome::Failed(text) = super::failed(error.clone()) else { return; };
    // The Shell shows its own error dialog for sources that offer virtual files.
    if has_virtual_files(data) { return; }
    // Let OLE return to the drag source before showing a modal warning.
    let id = register_external(AfterTransfer::Refresh, None);
    let done = external_done(id, false, false, Some(text));
    if crate::wm::SHELL_TRANSFER.post(main, done).is_err() {
        cancel_external(id);
    }
}

impl DropT {
    /// The folder a drop at screen point `pt` goes into, lighting what the pointer is over (#187): a folder of the
    /// left pane, a folder row (or desktop icon), else the folder shown.
    fn target(&self, pt: &POINTL) -> Option<DropAt> {
        use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient};
        let mut p = POINT { x: pt.x, y: pt.y };
        let nav = crate::ui::nav_window();
        if self.own == nav {
            unsafe { ScreenToClient(nav as _, &mut p) };
            // a folder dropped on an empty part of the pane is pinned to Quick access, like Explorer
            if let Some(h) = crate::ui::nav_at(p.y).filter(|(_, path)| !crate::ui::command_row(path)) {
                self.pin.set(false);
                crate::ui::nav_pin_hot(false);
                crate::ui::nav_hot(h.0 as i32);
                return (!crate::no_folder(&h.1)).then_some(DropAt::Folder(h.1));
            }
            let pin = self.pin_ok.get() && crate::ui::nav_pin_zone(p.y);
            self.pin.set(pin);
            crate::ui::nav_hot(-1);
            crate::ui::nav_pin_hot(pin);
            return None;
        }
        self.pin.set(false);
        let list = crate::ST.with_borrow(|st| st.list);
        let i = if self.own == self.main && !crate::desk() {
            if !background::over_list(self.main as _, list, p) { return None; }
            -1 // card margins belong to the folder, not the nearest item
        } else {
            unsafe { ScreenToClient(list, &mut p); crate::desk_alpha::drop_row(list, p) }
        };
        let row = crate::ST.with_borrow(|st| {
            let r = usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| !r.hdr && (r.dir || r.name == crate::BIN || takes_files(Path::new(&r.name))))?;
            let p = crate::exact::row_path(&st.dir, &r.name);
            Some(if r.name == crate::BIN { DropAt::Bin(p) } else if r.dir { DropAt::Folder(p) } else { DropAt::File(p) })
        });
        // an item that is being dragged is no target for itself
        let row = row.filter(|d| !self.dragged.borrow().iter().any(|p| p == d.path()));
        self.light(if row.is_some() { i } else { -1 });
        // nothing can be dropped into an archive, nor beside search hits: they are in many folders
        if crate::in_zip() || (row.is_none() && crate::ui::searching()) { return None; }
        row.or_else(|| {
            let dir = crate::cur_dir();
            (!crate::no_folder(&dir)).then_some(DropAt::Folder(dir))
        })
    }

    fn light(&self, i: isize) {
        let old = self.lit.replace(i);
        if old == i { return; }
        let list = crate::ST.with_borrow(|st| st.list);
        for (row, state) in [(old, 0), (i, crate::LVIS_DROPHILITED)] {
            if row < 0 { continue; }
            let mut it: crate::LVITEMW = unsafe { std::mem::zeroed() };
            it.stateMask = crate::LVIS_DROPHILITED;
            it.state = state;
            crate::put(list, crate::LVM_SETITEMSTATE, row as usize, &it as *const _ as isize);
            crate::put(list, crate::LVM_REDRAWITEMS, row as usize, row);
        }
        if crate::desk() { unsafe { crate::desk_alpha::request_render(list) }; }
    }

    fn unlight(&self) {
        if self.own == crate::ui::nav_window() { crate::ui::nav_hot(-1); crate::ui::nav_pin_hot(false); } else { self.light(-1); }
    }

    fn sync_drop_hint(&self) {
        let ins = crate::desk::inserting();
        if ins == self.desc_set.get() { return; }
        if let Some(o) = self.data.borrow().as_ref() {
            super::drop_util::set_drop_description(o, ins, self.orig_desc.borrow().as_deref());
            self.desc_set.set(ins);
        }
    }

    unsafe fn offer(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) {
        let to = self.target(pt);
        unsafe {
            *e = if self.pin.get() {
                DROPEFFECT_LINK
            } else {
            match to {
                None => DROPEFFECT_NONE,
                Some(DropAt::Bin(_)) => {
                    if self.dragged.borrow().is_empty() { DROPEFFECT_NONE } else { DROPEFFECT(DROPEFFECT_MOVE.0 & (*e).0) }
                }
                Some(DropAt::File(_)) => {
                    if self.dragged.borrow().is_empty() { DROPEFFECT_NONE }
                    else if (*e).0 & DROPEFFECT_LINK.0 != 0 { DROPEFFECT_LINK }
                    else { DROPEFFECT(DROPEFFECT_COPY.0 & (*e).0) }
                }
                Some(DropAt::Folder(to)) => {
                    let link = DROPEFFECT(crate::drop_effect::shortcut(k.0, (*e).0));
                    if self.virtual_files.get() { virtual_drop_effect(*e) }
                    else if link != DROPEFFECT_NONE { link }
                    else {
                        let dragged = self.dragged.borrow();
                        let ephemeral = super::drop_async::ephemeral_source(self.async_ok.get(), &dragged);
                        transfer(k, *e, &dragged, &to, ephemeral)
                    }
                }
                }
            }
        };
    }
}

impl IDropTarget_Impl for DropT_Impl {
    fn DragEnter(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let has_hdrop = o.ok().is_ok_and(has_hdrop_format);
        let paths = if has_hdrop { o.ok().and_then(hdrop_paths).unwrap_or_default() } else { Vec::new() };
        let obj = o.ok().ok();
        self.async_ok.set(obj.is_some_and(super::drop_async::async_capable));
        *self.data.borrow_mut() = obj.cloned();
        *self.orig_desc.borrow_mut() = obj.and_then(super::drop_util::take_drop_description);
        self.desc_set.set(false);
        self.pin_ok.set(!paths.is_empty() && paths.iter().all(|p| p.is_dir()));
        // Accept both virtual-file drags (FileGroupDescriptorW: RDP, Outlook, 7-Zip) and delayed/empty CF_HDROP
        // drags (Bandizip Fast Drag & Drop, delayed archive extractors) instead of rejecting them with DROPEFFECT_NONE.
        self.virtual_files.set(paths.is_empty() && (has_hdrop || o.ok().is_ok_and(has_virtual_files)));
        *self.dragged.borrow_mut() = paths;
        self.right.set(k.contains(MK_RBUTTON));
        unsafe {
            self.offer(k, pt, e);
            let on_desk_list = self.own == crate::ST.with_borrow(|st| st.list as isize);
            let use_helper = should_use_drop_helper(crate::desk::dragging(), on_desk_list) && self.helper.is_some();
            self.helper_active.set(use_helper && obj.is_some());
            if use_helper && let (Some(h), Ok(obj)) = (&self.helper, o.ok()) {
                let p = POINT { x: pt.x, y: pt.y };
                let _ = h.DragEnter(HWND(self.own as *mut c_void), obj, &p, *e);
            }
        }
        Ok(())
    }
    fn DragOver(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        if crate::desk::dragging() && self.own == crate::ST.with_borrow(|st| st.list as isize) {
            crate::desk::drag_update_preview_at((pt.x, pt.y));
        }
        unsafe {
            self.offer(k, pt, e);
            self.sync_drop_hint();
            if self.helper_active.get() && let Some(h) = &self.helper { let p = POINT { x: pt.x, y: pt.y }; let _ = h.DragOver(&p, *e); }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.unlight();
        if crate::desk::dragging() {
            let list = crate::ST.with_borrow(|st| st.list);
            if self.own == list as isize { crate::desk::hide_preview_ghost(list); }
        }
        self.dragged.take();
        self.finish_input();
        if self.helper_active.replace(false) && let Some(h) = &self.helper { unsafe { let _ = h.DragLeave(); } }
        Ok(())
    }
    fn Drop(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let mut preview = DropPreview::new(self.helper.as_ref(), &self.helper_active, o.as_ref(), pt);
        let allowed = unsafe { *e };
        unsafe { *e = DROPEFFECT_NONE };
        let to = self.target(pt);
        let pin = self.pin.get();
        let dragged = self.dragged.take();
        self.unlight();
        self.finish_input();
        if pin {
            // dropped on the pane's empty part: pin the folders to Quick access, nothing is moved or copied
            let paths = hdrop_paths(o.ok()?)?;
            let hwnd = self.main as *mut c_void;
            for p in paths.iter().filter(|p| p.is_dir()) {
                crate::context_menus::edit_pin(hwnd, p, crate::pins::Action::Pin);
            }
            unsafe { *e = DROPEFFECT_LINK };
            preview.finish(DROPEFFECT_LINK);
            return Ok(());
        }
        if crate::desk::dragging() {
            // desktop icons dropped back on the desktop: a move of the icons, not of the files (the dragger finishes it)
            crate::desk::dropped_here((pt.x, pt.y));
            unsafe { *e = DROPEFFECT_NONE };
            return Ok(());
        }
        let Some(to) = to else {
            unsafe { *e = DROPEFFECT_NONE };
            return Ok(());
        };
        if self.right.get()
            && let Some(res) = handle_right_drop(self.main, o.ok()?, &dragged, pt, allowed, &to, |eff| preview.finish(eff))
        {
            unsafe { *e = res? };
            return Ok(());
        }
        let paths = if self.virtual_files.get() {
            // Re-check CF_HDROP once: delayed archivers may materialize temp paths in QueryContinueDrag right before Drop.
            let late_paths = o.ok().and_then(hdrop_paths).unwrap_or_default();
            if late_paths.is_empty()
                && let DropAt::Folder(dir) = &to
            {
                preview.finish(virtual_drop_effect(allowed));
                let data = o.ok()?;
                let eff = drop_virtual_folder(self.main, data, dir, *pt, k, allowed)
                    .inspect_err(|error| warn_virtual_drop(self.main, data, error))?;
                unsafe { *e = eff };
                return Ok(());
            }
            late_paths
        } else {
            hdrop_paths(o.ok()?)?
        };
        let (to, bin) = match to {
            DropAt::File(target) => {
                if !paths.is_empty() {
                    open_with_files(HWND(self.main as *mut c_void), &target, &paths);
                    let eff = DROPEFFECT(DROPEFFECT_LINK.0 & allowed.0);
                    unsafe { *e = eff };
                    preview.finish(eff);
                }
                return Ok(());
            }
            DropAt::Bin(p) => (p, true),
            DropAt::Folder(p) => (p, false),
        };
        if bin {
            // onto the Recycle Bin icon: into the bin, undoable, like Explorer
            if paths.is_empty() || allowed.0 & DROPEFFECT_MOVE.0 == 0 {
                return Ok(());
            }
            preview.finish(DROPEFFECT_MOVE);
            if crate::undo::delete_to_bin(self.main as *mut c_void, &paths, &to) {
                unsafe { *e = DROPEFFECT_MOVE }; // the source hears "moved" only when it was
            }
            unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
            return Ok(());
        }
        if from_bin(&paths) {
            unsafe { *e = DROPEFFECT_NONE }; // done here: the source must not delete anything
            preview.finish(DROPEFFECT_NONE);
            return restore_dropped(self.main, &paths, &to);
        }
        if crate::drop_effect::shortcut(k.0, allowed.0) == DROPEFFECT_LINK.0 {
            if paths.is_empty() {
                return Ok(());
            }
            let mut made = false;
            for p in &paths {
                match create_shortcut(p, &to) {
                    Ok(_) => made = true,
                    Err(e) => crate::warn(self.main as *mut c_void, &e),
                }
            }
            if made {
                unsafe { *e = DROPEFFECT_LINK };
                preview.finish(DROPEFFECT_LINK);
                unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
            }
            return Ok(());
        }
        let ephemeral = super::drop_async::ephemeral_source(self.async_ok.get(), &paths);
        let eff = transfer(k, allowed, &paths, &to, ephemeral);
        let copy = eff == DROPEFFECT_COPY;
        let paths = to_do(paths, &to, copy);
        if paths.is_empty() || eff == DROPEFFECT_NONE {
            unsafe { *e = DROPEFFECT_NONE };
            return Ok(());
        }
        preview.finish(eff);
        unsafe { *e = super::drop_async::dispatch_drop(self.main, o.ok().ok(), paths, to, !copy, eff, crate::actions::AfterTransfer::Refresh, ephemeral) };
        Ok(())
    }
}


/// The dragged files are items of the Recycle Bin.
pub(super) fn from_bin(paths: &[PathBuf]) -> bool { !paths.is_empty() && paths.iter().all(|p| crate::recycle::bin_item(p).is_some()) }

/// Puts the bin's items `paths` into `to` under their own names: a plain move would bring the raw "$R..." files.
pub(super) fn restore_dropped(main: isize, paths: &[PathBuf], to: &Path) -> Result<()> {
    let failed = paths.iter().filter(|p| crate::recycle::restore_into(p, to).is_err()).count();
    unsafe { let _ = PostMessageW(Some(HWND(main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
    if failed == 0 { Ok(()) } else { Err(E_FAIL.into()) }
}

pub fn register_drop(list: *mut c_void, main: isize) -> Result<()> {
    let helper = unsafe { CoCreateInstance::<_, IDropTargetHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
    let t: IDropTarget = DropT { main, own: list as isize, dragged: Default::default(), pin: Default::default(), pin_ok: Default::default(), lit: std::cell::Cell::new(-1), right: Default::default(), async_ok: Default::default(), helper, helper_active: std::cell::Cell::new(false), virtual_files: Default::default(), data: Default::default(), orig_desc: Default::default(), desc_set: Default::default() }.into();
    lifetime::register(HWND(list), &t)
}

#[cfg(test)]
mod drop_helper_tests {
    use super::{DropT, POINTL, should_use_drop_helper};
    use crate::sh::tab_drop::drop_tests::assert_failed_virtual_drop;

    #[test]
    fn desktop_drag_skips_drop_helper_only_on_desktop_list() {
        assert!(!should_use_drop_helper(true, true));
        assert!(should_use_drop_helper(true, false));
        assert!(should_use_drop_helper(false, true));
        assert!(should_use_drop_helper(false, false));
    }

    #[test]
    fn drop_t_clears_preview_when_virtual_file_drop_fails() {
        let dest = std::env::temp_dir().join(format!("rust-explorer-missing-drop-preview-{}", std::process::id()));
        assert!(!dest.exists());
        crate::ST.with_borrow_mut(|st| st.dir = dest.clone());
        assert_failed_virtual_drop(&dest, false, POINTL::default(), |helper| {
            // A nonzero owner skips the parent and navigation hit tests without needing a window.
            DropT { main: 0, own: 1, dragged: Default::default(), pin: Default::default(), pin_ok: Default::default(),
                lit: std::cell::Cell::new(-1), right: Default::default(), async_ok: Default::default(), helper: Some(helper), helper_active: Default::default(),
                virtual_files: Default::default(), data: Default::default(), orig_desc: Default::default(),
                desc_set: Default::default() }.into()
        });
    }
}

#[cfg(test)]
mod drop_effect_tests {
    use super::*;

    #[test]
    fn a_drag_out_of_a_temp_extraction_always_copies() {
        let allowed = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        let temp = std::env::temp_dir();
        let extract = temp.join("WinRust-zip").join("1-0").join("rx-extract.txt");
        let eff = transfer(MODIFIERKEYS_FLAGS(0), allowed, std::slice::from_ref(&extract), &temp, true);
        assert_eq!(eff.0, DROPEFFECT_COPY.0, "an ephemeral source's temp extract must be copied, not moved");
        let eff = transfer(MODIFIERKEYS_FLAGS(4), allowed, std::slice::from_ref(&extract), &temp, true);
        assert_eq!(eff.0, DROPEFFECT_COPY.0, "Shift must not turn an ephemeral extract into a move");
        let eff = transfer(MODIFIERKEYS_FLAGS(0), DROPEFFECT_MOVE, std::slice::from_ref(&extract), &temp, true);
        assert_eq!(eff.0, DROPEFFECT_COPY.0, "a move-only drag from an ephemeral extract still copies");

        // an async-capable source (WinRust's own zip view) keeps its extracts until EndOperation
        let eff = transfer(MODIFIERKEYS_FLAGS(0), allowed, std::slice::from_ref(&extract), &temp, false);
        assert_eq!(eff.0, DROPEFFECT_MOVE.0);

        let root = temp.components().next().unwrap().as_os_str().to_string_lossy().into_owned();
        let ordinary = PathBuf::from(format!("{root}\\Windows\\rx-ordinary.txt"));
        let eff = transfer(MODIFIERKEYS_FLAGS(0), allowed, &[ordinary], std::path::Path::new(&format!("{root}\\out")), false);
        assert_eq!(eff.0, DROPEFFECT_MOVE.0, "ordinary files on one drive still move by default");
    }
}

