use std::{ffi::c_void, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*, SystemServices::{MK_RBUTTON, MODIFIERKEYS_FLAGS}}, UI::{Shell::*, WindowsAndMessaging::*}}};
use super::{fileop::has_virtual_files, drop_util::{DropAt, drop_virtual_folder, handle_right_drop, has_hdrop_format, hdrop_paths, takes_files, open_with_files, create_shortcut, virtual_drop_effect}};

mod background;
pub(super) mod lifetime;

#[implement(IDropTarget)]
struct DropT { main: isize, own: isize, dragged: std::cell::RefCell<Vec<PathBuf>>, pin: std::cell::Cell<bool>, pin_ok: std::cell::Cell<bool>, lit: std::cell::Cell<isize>, right: std::cell::Cell<bool>, helper: Option<IDropTargetHelper>, helper_active: std::cell::Cell<bool>, virtual_files: std::cell::Cell<bool>, data: std::cell::RefCell<Option<IDataObject>>, orig_desc: std::cell::RefCell<Option<Vec<u8>>>, desc_set: std::cell::Cell<bool> }

/// 桌面图标拖回桌面列表时禁用 `IDropTargetHelper`，只保留桌面自绘的半透明吸附预览，避免叠加白底浮动图。
fn should_use_drop_helper(desk_dragging: bool, on_desk_list: bool) -> bool { !(desk_dragging && on_desk_list) }

/// The pane offers pinning while every dragged path can go into the Quick access list — files and folders alike.
fn all_pinnable(paths: &[PathBuf]) -> bool { !paths.is_empty() && paths.iter().all(|p| crate::pins::pinnable(p)) }

/// The effect a pin drop reports: a link when at least one path was really pinned, nothing otherwise.
fn pin_drop_effect(pinned: usize) -> DROPEFFECT { if pinned > 0 { DROPEFFECT_LINK } else { DROPEFFECT_NONE } }

pub(super) fn transfer(keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT, paths: &[PathBuf], to: &std::path::Path) -> DROPEFFECT {
    DROPEFFECT(crate::drop_effect::choose(keys.0, allowed.0, paths, to))
}

/// What a drop onto `to` really has to do: nothing for a folder onto itself, or a move into the folder it is in.
pub(super) fn to_do(paths: Vec<PathBuf>, to: &std::path::Path, copy: bool) -> Vec<PathBuf> {
    paths.into_iter().filter(|p| !to.starts_with(p) && (copy || p.parent() != Some(to))).collect()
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
            // the Quick access section wins over the row under the pointer: a file or folder dropped on its
            // heading, a pinned row (a gap between pins hit-tests as one) or the empty pane pins there, like
            // Explorer; every other row keeps its ordinary move/copy target
            let pin = self.pin_ok.get() && crate::ui::nav_pin_zone(p.y);
            if pin {
                self.pin.set(true);
                crate::ui::nav_hot(-1);
                crate::ui::nav_pin_hot(true);
                return None;
            }
            if let Some(h) = crate::ui::nav_at(p.y).filter(|(_, path)| !crate::ui::command_row(path)) {
                self.pin.set(false);
                crate::ui::nav_pin_hot(false);
                crate::ui::nav_hot(h.0 as i32);
                return (!crate::no_folder(&h.1)).then_some(DropAt::Folder(h.1));
            }
            self.pin.set(false);
            crate::ui::nav_hot(-1);
            crate::ui::nav_pin_hot(false);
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
                    else { transfer(k, *e, &self.dragged.borrow(), &to) }
                }
                }
            }
        };
    }
    fn notify_drop(&self, o: &Ref<'_, IDataObject>, pt: &POINTL, eff: DROPEFFECT) {
        if self.helper_active.replace(false) && let (Some(h), Ok(obj)) = (&self.helper, o.ok()) {
            let p = POINT { x: pt.x, y: pt.y };
            unsafe { let _ = h.Drop(obj, &p, eff); }
        }
    }
}

impl IDropTarget_Impl for DropT_Impl {
    fn DragEnter(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let has_hdrop = o.ok().is_ok_and(has_hdrop_format);
        let paths = if has_hdrop { o.ok().and_then(hdrop_paths).unwrap_or_default() } else { Vec::new() };
        let obj = o.ok().ok();
        *self.data.borrow_mut() = obj.cloned();
        *self.orig_desc.borrow_mut() = obj.and_then(super::drop_util::take_drop_description);
        self.desc_set.set(false);
        self.pin_ok.set(all_pinnable(&paths));
        // Accept both virtual-file drags (FileGroupDescriptorW: RDP, Outlook, 7-Zip) and delayed/empty CF_HDROP
        // drags (Bandizip Fast Drag & Drop, delayed archive extractors) instead of rejecting them with DROPEFFECT_NONE.
        self.virtual_files.set(paths.is_empty() && (has_hdrop || o.ok().is_ok_and(has_virtual_files)));
        *self.dragged.borrow_mut() = paths;
        self.right.set(k.contains(MK_RBUTTON));
        unsafe {
            self.offer(k, pt, e);
            let on_desk_list = self.own == crate::ST.with_borrow(|st| st.list as isize);
            let use_helper = should_use_drop_helper(crate::desk::dragging(), on_desk_list) && self.helper.is_some();
            self.helper_active.set(use_helper);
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
        let allowed = unsafe { *e };
        unsafe { *e = DROPEFFECT_NONE };
        let to = self.target(pt);
        let pin = self.pin.get();
        let dragged = self.dragged.take();
        self.unlight();
        self.finish_input();
        if pin {
            // dropped in the Quick access section: pin the files and folders there, nothing is moved or copied
            let paths = hdrop_paths(o.ok()?)?;
            let hwnd = self.main as *mut c_void;
            let batch: Vec<PathBuf> = paths.iter().filter(|p| crate::pins::pinnable(p)).cloned().collect();
            // one refresh for the whole batch; the source hears "link" only when a path was really pinned
            let eff = pin_drop_effect(crate::context_menus::edit_pins(hwnd, &batch, crate::pins::Action::Pin));
            unsafe { *e = eff };
            self.notify_drop(&o, pt, eff);
            return Ok(());
        }
        if crate::desk::dragging() {
            // desktop icons dropped back on the desktop: a move of the icons, not of the files (the dragger finishes it)
            crate::desk::dropped_here((pt.x, pt.y));
            unsafe { *e = DROPEFFECT_NONE };
            self.notify_drop(&o, pt, DROPEFFECT_NONE);
            return Ok(());
        }
        let Some(to) = to else {
            unsafe { *e = DROPEFFECT_NONE };
            self.notify_drop(&o, pt, DROPEFFECT_NONE);
            return Ok(());
        };
        if self.right.get() {
            if let Some(res) = handle_right_drop(self.main, o.ok()?, &dragged, pt, allowed, &to, |eff| self.notify_drop(&o, pt, eff)) {
                unsafe { *e = res? };
                return Ok(());
            }
        }
        let paths = if self.virtual_files.get() {
            // Re-check CF_HDROP once: delayed archivers may materialize temp paths in QueryContinueDrag right before Drop.
            let late_paths = o.ok().and_then(hdrop_paths).unwrap_or_default();
            if late_paths.is_empty() {
                if let DropAt::Folder(dir) = &to {
                    let eff = drop_virtual_folder(self.main, o.ok()?, dir, *pt, k, allowed)?;
                    unsafe { *e = eff };
                    self.notify_drop(&o, pt, eff);
                    return Ok(());
                }
            }
            late_paths
        } else {
            hdrop_paths(o.ok()?)?
        };
        let (to, bin) = match to {
            DropAt::File(target) => {
                if paths.is_empty() {
                    self.notify_drop(&o, pt, DROPEFFECT_NONE);
                } else {
                    open_with_files(HWND(self.main as *mut c_void), &target, &paths);
                    let eff = DROPEFFECT(DROPEFFECT_LINK.0 & allowed.0);
                    unsafe { *e = eff };
                    self.notify_drop(&o, pt, eff);
                }
                return Ok(());
            }
            DropAt::Bin(p) => (p, true),
            DropAt::Folder(p) => (p, false),
        };
        if bin {
            // onto the Recycle Bin icon: into the bin, undoable, like Explorer
            if paths.is_empty() || allowed.0 & DROPEFFECT_MOVE.0 == 0 {
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
                return Ok(());
            }
            self.notify_drop(&o, pt, DROPEFFECT_MOVE);
            if crate::undo::delete_to_bin(self.main as *mut c_void, &paths, &to) {
                unsafe { *e = DROPEFFECT_MOVE }; // the source hears "moved" only when it was
            }
            unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
            return Ok(());
        }
        if from_bin(&paths) {
            unsafe { *e = DROPEFFECT_NONE }; // done here: the source must not delete anything
            self.notify_drop(&o, pt, DROPEFFECT_NONE);
            return restore_dropped(self.main, &paths, &to);
        }
        if crate::drop_effect::shortcut(k.0, allowed.0) == DROPEFFECT_LINK.0 {
            if paths.is_empty() {
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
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
                self.notify_drop(&o, pt, DROPEFFECT_LINK);
                unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
            } else {
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
            }
            return Ok(());
        }
        let eff = transfer(k, allowed, &paths, &to);
        let copy = eff == DROPEFFECT_COPY;
        let paths = to_do(paths, &to, copy);
        if paths.is_empty() || eff == DROPEFFECT_NONE {
            unsafe { *e = DROPEFFECT_NONE };
            self.notify_drop(&o, pt, DROPEFFECT_NONE);
            return Ok(());
        }
        self.notify_drop(&o, pt, eff);
        unsafe { *e = super::drop_async::dispatch_drop(self.main, o.ok().ok(), paths, to, !copy, eff, crate::actions::AfterTransfer::Refresh) };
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
    let t: IDropTarget = DropT { main, own: list as isize, dragged: Default::default(), pin: Default::default(), pin_ok: Default::default(), lit: std::cell::Cell::new(-1), right: Default::default(), helper, helper_active: std::cell::Cell::new(false), virtual_files: Default::default(), data: Default::default(), orig_desc: Default::default(), desc_set: Default::default() }.into();
    lifetime::register(HWND(list), &t)
}

#[cfg(test)]
mod drop_helper_tests {
    use super::should_use_drop_helper;

    #[test]
    fn desktop_drag_skips_drop_helper_only_on_desktop_list() {
        assert!(!should_use_drop_helper(true, true));
        assert!(should_use_drop_helper(true, false));
        assert!(should_use_drop_helper(false, true));
        assert!(should_use_drop_helper(false, false));
    }
}

#[cfg(test)]
mod pin_drop_tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// The pane as `build_nav` lays it out — the Quick access heading, Home, two pins, a favourite, the bin,
    /// the drives heading and a drive — with the desktop window standing in for the pane so hit-testing has a height.
    fn pane() -> isize {
        let hwnd = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetDesktopWindow() } as isize;
        let row = |path: &str, sec: Option<crate::ui::Section>| crate::ui::NavItem {
            title: String::new(), path: path.into(), glyph: "", cap: None, sec, depth: 0,
        };
        crate::ui::NAVWND.set(hwnd);
        crate::ui::NAVSCROLL.set(0);
        crate::ui::PIN_COUNT.set(2);
        crate::ui::set_test_rows(vec![
            row("", Some(crate::ui::Section::Quick)),
            row(crate::HOME, None),
            row(r"C:\pin-a", None),
            row(r"C:\pin-b", None),
            row(r"C:\fav", None),
            row(crate::BIN, None),
            row("", Some(crate::ui::Section::Drives)),
            row(r"C:\", None),
        ]);
        hwnd
    }

    /// The height inside the pane row that opens `path`, as the pane's hit-testing sees it.
    fn row_y(path: &str) -> i32 {
        (0..60_000).find(|y| crate::ui::nav_at(*y).is_some_and(|(_, p)| p == Path::new(path)))
            .unwrap_or_else(|| panic!("no pane row opens {path}"))
    }

    fn drop_t(own: isize) -> DropT {
        DropT { main: 0, own, dragged: RefCell::new(Vec::new()), pin: Cell::new(false), pin_ok: Cell::new(false),
            lit: Cell::new(-1), right: Cell::new(false), helper: None, helper_active: Cell::new(false),
            virtual_files: Cell::new(false), data: RefCell::new(None), orig_desc: RefCell::new(None), desc_set: Cell::new(false) }
    }

    /// A height below every row but still inside the pane: its empty part.
    fn blank_y(hwnd: isize) -> i32 {
        let mut cr = windows_sys::Win32::Foundation::RECT::default();
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd as _, &mut cr) };
        let y = cr.bottom - 1;
        assert!(crate::ui::nav_at(y).is_none(), "the test rows must not fill the whole pane");
        y
    }

    /// A height over the Quick access heading (its path is empty, so `nav_at` never names it).
    fn heading_y() -> i32 {
        (0..60_000).find(|y| crate::ui::nav_at(*y).is_none() && crate::ui::nav_row_at(*y) == Some(0))
            .unwrap_or_else(|| panic!("no Quick access heading in the pane"))
    }

    /// A real folder with a real file in it: the pinning gate only offers paths that exist.
    fn real_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rx-pin-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.txt"), b"pin me").unwrap();
        dir
    }

    /// Where a drag of `paths` dropped at pane height `y` would go, and whether it pins instead.
    fn over(hwnd: isize, paths: &[PathBuf], y: i32) -> (Option<DropAt>, bool) {
        let t = drop_t(hwnd);
        t.pin_ok.set(all_pinnable(paths)); // the same gate DragEnter sets
        *t.dragged.borrow_mut() = paths.to_vec();
        let to = t.target(&POINTL { x: 4, y });
        (to, t.pin.get())
    }

    fn assert_pins(to: Option<DropAt>, pin: bool, what: &str) {
        assert!(pin && to.is_none(), "{what} must pin, got pin={pin}, target={:?}", to.as_ref().map(|d| d.path()));
    }

    #[test]
    fn a_folder_dropped_on_a_pinned_row_pins_instead_of_moving_into_it() {
        let dir = real_dir("folder");
        let hwnd = pane();
        let (to, pin) = over(hwnd, std::slice::from_ref(&dir), row_y(r"C:\pin-a"));
        assert_pins(to, pin, "a folder dropped on a pinned row");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_dropped_between_pins_pins_too() {
        let dir = real_dir("file");
        let hwnd = pane();
        // a gap between two pins hit-tests as one of the pin rows
        let (to, pin) = over(hwnd, &[dir.join("note.txt")], row_y(r"C:\pin-b"));
        assert_pins(to, pin, "a file dropped between pins");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_mixed_batch_dropped_on_the_pins_pins_every_path() {
        let dir = real_dir("mixed");
        let hwnd = pane();
        let (to, pin) = over(hwnd, &[dir.clone(), dir.join("note.txt")], row_y(r"C:\pin-a"));
        assert_pins(to, pin, "a mixed file/folder batch dropped on the pins");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_heading_and_the_empty_pane_still_pin() {
        let dir = real_dir("zone");
        let hwnd = pane();
        let (to, pin) = over(hwnd, std::slice::from_ref(&dir), heading_y());
        assert_pins(to, pin, "a drop on the Quick access heading");
        let (to, pin) = over(hwnd, std::slice::from_ref(&dir), blank_y(hwnd));
        assert_pins(to, pin, "a drop on the empty pane");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rows_outside_the_pins_keep_their_ordinary_drop_target() {
        let dir = real_dir("elsewhere");
        let hwnd = pane();
        let (to, pin) = over(hwnd, std::slice::from_ref(&dir), row_y(crate::HOME));
        assert!(!pin && to.is_none(), "Home is no folder: pin={pin}, target={:?}", to.as_ref().map(|d| d.path()));
        let (to, pin) = over(hwnd, std::slice::from_ref(&dir), row_y(r"C:\fav"));
        assert!(!pin && to.as_ref().is_some_and(|d| d.path() == Path::new(r"C:\fav")),
            "a favourite row keeps its folder target: pin={pin}, target={:?}", to.as_ref().map(|d| d.path()));
        let (to, pin) = over(hwnd, std::slice::from_ref(&dir), row_y(r"C:\"));
        assert!(!pin && to.as_ref().is_some_and(|d| d.path() == Path::new(r"C:\")),
            "a drive row keeps its folder target: pin={pin}, target={:?}", to.as_ref().map(|d| d.path()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_a_batch_of_existing_nameable_paths_is_pinnable() {
        let dir = real_dir("gate");
        let file = dir.join("note.txt");
        assert!(all_pinnable(&[dir.clone(), file.clone()])); // a mixed batch
        assert!(!all_pinnable(&[dir.clone(), dir.join("gone.txt")])); // one bad path spoils the batch
        assert!(!all_pinnable(&[])); // a virtual or delayed drag has no paths yet
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pin_drop_reports_a_link_only_when_a_path_was_really_pinned() {
        assert_eq!(pin_drop_effect(0), DROPEFFECT_NONE); // all filtered out or all failed
        assert_eq!(pin_drop_effect(1), DROPEFFECT_LINK);
        assert_eq!(pin_drop_effect(20), DROPEFFECT_LINK); // a big batch still reports one link
    }
}

