use std::{cell::RefCell, ffi::c_void, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, System::{Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject}, Ole::*, SystemServices::{MK_RBUTTON, MODIFIERKEYS_FLAGS}}, UI::{Shell::{CLSID_DragDropHelper, IDropTargetHelper}, WindowsAndMessaging::*}}};
use super::{drop_util::{ask, create_shortcut, drop_virtual_folder, has_hdrop_format, hdrop_paths, virtual_drop_effect}, fileop::has_virtual_files, drop::{DropPreview, from_bin, restore_dropped, to_do, transfer, warn_virtual_drop}};

/// Files dropped onto a tab or an address-bar breadcrumb go into that folder; holding over another tab
/// switches to it after a short hover so files can be dropped into its list instead.
#[implement(IDropTarget)]
struct TabDrop {
    main: isize,
    chrome: isize,
    dragged: RefCell<Vec<PathBuf>>,
    right: std::cell::Cell<bool>,
    async_ok: std::cell::Cell<bool>,
    virtual_files: std::cell::Cell<bool>,
    helper: Option<IDropTargetHelper>,
    helper_active: std::cell::Cell<bool>,
}

enum ChromeDrop {
    Tab(usize, PathBuf),
    Crumb(usize, PathBuf),
}

impl ChromeDrop {
    fn dir(&self) -> &PathBuf {
        match self { ChromeDrop::Tab(_, d) | ChromeDrop::Crumb(_, d) => d }
    }
}

thread_local! { static OVER: std::cell::Cell<Option<(usize, std::time::Instant)>> = const { std::cell::Cell::new(None) }; }

fn writable_target_dir(dir: &PathBuf) -> bool {
    if crate::no_folder(dir) || crate::zipx::split_zip(dir).is_some() { return false; }
    dir.is_dir() || (crate::sh::is_portable(dir) && dir.as_os_str() != crate::sh::PORTABLE)
}

impl TabDrop {
    /// The tab or breadcrumb folder under screen point `pt`, when something can be dropped there.
    fn target(&self, pt: &POINTL) -> Option<ChromeDrop> {
        let mut p = windows_sys::Win32::Foundation::POINT { x: pt.x, y: pt.y };
        unsafe { windows_sys::Win32::Graphics::Gdi::ScreenToClient(self.chrome as _, &mut p) };
        if let Some(i) = unsafe { crate::ui::tab_at(self.chrome as _, p.x, p.y) } {
            let dir = crate::ST.with(|c| c.try_borrow().ok().and_then(|s| s.tabs.get(i).map(|t| t.dir.clone())))?;
            return writable_target_dir(&dir).then_some(ChromeDrop::Tab(i, dir));
        }
        if !crate::ui::searching()
            && let Some(i) = crate::ui::crumb_at_client(p.x, p.y) {
                let dir = crate::ui::crumb_path(i)?;
                return writable_target_dir(&dir).then_some(ChromeDrop::Crumb(i, dir));
            }
        None
    }

    fn over(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
        let Some(dest) = self.target(pt) else {
            OVER.set(None);
            crate::ui::set_drop_crumb(self.chrome as _, None);
            return DROPEFFECT_NONE;
        };
        let to = dest.dir().clone();
        match &dest {
            ChromeDrop::Tab(i, _) => {
                crate::ui::set_drop_crumb(self.chrome as _, None);
                let i = *i;
                let active = crate::ST.with(|c| c.try_borrow().map_or(i, |s| s.active));
                match OVER.get() {
                    Some((j, since)) if j == i => {
                        if i != active && since.elapsed().as_millis() > 700 {
                            unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::wm::WM_UI, WPARAM(1), LPARAM(i as isize)); }
                            OVER.set(None);
                        }
                    }
                    _ => OVER.set(Some((i, std::time::Instant::now()))),
                }
            }
            ChromeDrop::Crumb(seg, _) => {
                OVER.set(None);
                crate::ui::set_drop_crumb(self.chrome as _, Some(*seg));
            }
        }
        let link = DROPEFFECT(crate::drop_effect::shortcut(k.0, allowed.0));
        let eff = if self.virtual_files.get() {
            virtual_drop_effect(allowed)
        } else if link != DROPEFFECT_NONE {
            link
        } else {
            let dragged = self.dragged.borrow();
            let ephemeral = super::drop_async::ephemeral_source(self.async_ok.get(), &dragged);
            let eff = transfer(k, allowed, &dragged, &to, ephemeral);
            if eff != DROPEFFECT_NONE && !dragged.is_empty() && !self.right.get() && to_do(dragged.clone(), &to, eff == DROPEFFECT_COPY).is_empty() {
                DROPEFFECT_NONE
            } else {
                eff
            }
        };
        if eff == DROPEFFECT_NONE {
            crate::ui::set_drop_crumb(self.chrome as _, None);
        }
        eff
    }
}

impl IDropTarget_Impl for TabDrop_Impl {
    fn DragEnter(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let has_hdrop = o.ok().is_ok_and(has_hdrop_format);
        let paths = if has_hdrop { o.ok().and_then(hdrop_paths).unwrap_or_default() } else { Vec::new() };
        self.async_ok.set(o.ok().is_ok_and(super::drop_async::async_capable));
        self.virtual_files.set(paths.is_empty() && (has_hdrop || o.ok().is_ok_and(has_virtual_files)));
        *self.dragged.borrow_mut() = paths;
        self.right.set(k.contains(MK_RBUTTON));
        unsafe {
            *e = self.over(k, pt, *e);
            self.helper_active.set(self.helper.is_some() && !o.is_null());
            if let (Some(h), Ok(obj)) = (&self.helper, o.ok()) {
                let p = POINT { x: pt.x, y: pt.y };
                let _ = h.DragEnter(HWND(self.chrome as *mut c_void), obj, &p, *e);
            }
        }
        Ok(())
    }
    fn DragOver(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *e = self.over(k, pt, *e);
            if self.helper_active.get() && let Some(h) = &self.helper {
                let p = POINT { x: pt.x, y: pt.y };
                let _ = h.DragOver(&p, *e);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        OVER.set(None);
        crate::ui::set_drop_crumb(self.chrome as _, None);
        if self.helper_active.replace(false) && let Some(h) = &self.helper { unsafe { let _ = h.DragLeave(); } }
        Ok(())
    }
    fn Drop(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let mut preview = DropPreview::new(self.helper.as_ref(), &self.helper_active, o.as_ref(), pt);
        OVER.set(None);
        crate::ui::set_drop_crumb(self.chrome as _, None);
        let allowed = unsafe { *e };
        unsafe { *e = DROPEFFECT_NONE };
        let Some(dest) = self.target(pt) else { return Ok(()); };
        let to = dest.dir().clone();
        if self.right.get() {
            preview.finish(DROPEFFECT_COPY);
            unsafe { *e = ask(self.main, o.ok()?, &self.dragged.borrow(), pt, allowed, &to)? };
            return Ok(());
        }
        let paths = if self.virtual_files.get() {
            let late_paths = o.ok().and_then(hdrop_paths).unwrap_or_default();
            if late_paths.is_empty() {
                preview.finish(virtual_drop_effect(allowed));
                let data = o.ok()?;
                let eff = drop_virtual_folder(self.main, data, &to, *pt, k, allowed)
                    .inspect_err(|error| warn_virtual_drop(self.main, data, error))?;
                unsafe { *e = eff };
                return Ok(());
            }
            late_paths
        } else {
            hdrop_paths(o.ok()?)?
        };
        if from_bin(&paths) {
            preview.finish(DROPEFFECT_NONE);
            return restore_dropped(self.main, &paths, &to);
        } // as in the list: `e` says none, the source deletes nothing
        if crate::drop_effect::shortcut(k.0, allowed.0) == DROPEFFECT_LINK.0 {
            let mut made = false;
            for p in &paths {
                match create_shortcut(p, &to) {
                    Ok(_) => made = true,
                    Err(e) => crate::warn(self.main as *mut c_void, &e),
                }
            }
            let eff = if made { DROPEFFECT_LINK } else { DROPEFFECT_NONE };
            unsafe { *e = eff };
            preview.finish(eff);
            if made {
                unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
            }
            return Ok(());
        }
        // a folder never goes into itself
        let ephemeral = super::drop_async::ephemeral_source(self.async_ok.get(), &paths);
        let eff = transfer(k, allowed, &paths, &to, ephemeral);
        let copy = eff == DROPEFFECT_COPY;
        let paths: Vec<PathBuf> = to_do(paths, &to, copy).into_iter().filter(|p| !to.starts_with(p)).collect();
        if paths.is_empty() || eff == DROPEFFECT_NONE {
            return Ok(());
        }
        preview.finish(eff);
        unsafe { *e = super::drop_async::dispatch_drop(self.main, o.ok().ok(), paths, to, !copy, eff, crate::actions::AfterTransfer::Refresh, ephemeral) };
        Ok(())
    }
}

pub fn register_tab_drop(chrome: *mut c_void, main: isize) -> Result<()> {
    let helper = unsafe { CoCreateInstance::<_, IDropTargetHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
    let t: IDropTarget = TabDrop { main, chrome: chrome as isize, dragged: Default::default(), right: Default::default(), async_ok: Default::default(), virtual_files: Default::default(), helper, helper_active: Default::default() }.into();
    super::drop::lifetime::register(HWND(chrome), &t)
}

#[cfg(test)]
pub(in crate::sh) mod drop_tests;
