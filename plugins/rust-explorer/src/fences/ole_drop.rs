use super::*;
use windows::core::implement;

// ---------- drops: desktop icons land in the active sheet ----------

use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

#[implement(IDropTarget)]
pub(crate) struct FenceDrop { fence: usize, sheet_items: std::cell::RefCell<Vec<String>> }

/// The paths of an HDROP data object, exactly like sh.rs's own extractor.
pub(crate) fn dropped_paths(o: &IDataObject) -> windows::core::Result<Vec<PathBuf>> {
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

/// Names a drop would actually add to a sheet, preserving order and dropping duplicates against the sheet and within
/// the incoming batch.
pub(crate) fn new_names(existing: &[String], incoming: &[String]) -> Vec<String> {
    let mut fresh: Vec<String> = vec![];
    for name in incoming {
        if !existing.contains(name) && !fresh.contains(name) { fresh.push(name.clone()); }
    }
    fresh
}

/// The effect a fence reports for a desktop-item drag. Putting an icon in a fence only records its name in the sheet;
/// the file stays where it is. Report COPY (only if the drag source permits it) so the OLE source never believes its
/// files were moved and never removes them. Anything the fence will not accept is NONE; MOVE is never advertised.
pub(crate) fn fence_drop_effect(allowed: u32, accepted: bool) -> DROPEFFECT {
    if accepted { DROPEFFECT(allowed & DROPEFFECT_COPY.0) } else { DROPEFFECT_NONE }
}

impl FenceDrop {
    /// The names of the dropped paths that live on the desktop: the user's own desktop folder and the public
    /// desktop (the listing merges both), so a public icon like Steam's drops in as well as a private one.
    fn desktop_names(&self, o: &IDataObject) -> Vec<String> {
        let dirs: Vec<PathBuf> = sh::desktop_dirs();
        dropped_paths(o).unwrap_or_default().into_iter()
            .filter(|p| p.parent().is_some_and(|d| dirs.iter().any(|o| o == d)))
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect()
    }

    /// Names cached by DragEnter/DragOver that the active sheet of this fence would newly accept. A folder-mirror
    /// sheet, a missing fence or duplicates return an empty list.
    fn pending_names(&self) -> Vec<String> {
        let incoming = self.sheet_items.borrow();
        let existing = FENCES.lock().ok().and_then(|f| {
            let s = f.get(self.fence)?.sheets.get(f.get(self.fence)?.active)?;
            s.dir().is_none().then(|| s.items.clone())
        });
        existing.map_or_else(Vec::new, |items| new_names(&items, &incoming))
    }
}

impl IDropTarget_Impl for FenceDrop_Impl {
    fn DragEnter(&self, o: windows::core::Ref<'_, IDataObject>, _k: MODIFIERKEYS_FLAGS, _pt: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let allowed = unsafe { (*e).0 };
        unsafe { *e = DROPEFFECT_NONE };
        let names = self.desktop_names(o.ok()?);
        *self.sheet_items.borrow_mut() = names;
        let accepted = !self.pending_names().is_empty();
        unsafe { *e = fence_drop_effect(allowed, accepted) };
        Ok(())
    }
    fn DragOver(&self, _k: MODIFIERKEYS_FLAGS, _pt: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let allowed = unsafe { (*e).0 };
        let accepted = !self.pending_names().is_empty();
        unsafe { *e = fence_drop_effect(allowed, accepted) };
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> { *self.sheet_items.borrow_mut() = vec![]; Ok(()) }
    fn Drop(&self, o: windows::core::Ref<'_, IDataObject>, _k: MODIFIERKEYS_FLAGS, _pt: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let allowed = unsafe { (*e).0 };
        unsafe { *e = DROPEFFECT_NONE };
        let names = self.desktop_names(o.ok()?);
        // Only accept a drop the source offered as COPY. The sheet is an organizational reference: no file is moved,
        // copied or deleted, and an allowed MOVE-only drag is refused rather than accepted under a false effect.
        if names.is_empty() || allowed & DROPEFFECT_COPY.0 == 0 { self.sheet_items.borrow_mut().clear(); return Ok(()); }
        let mut took = false;
        let hwnd = FENCES.lock().ok().and_then(|f| f.get(self.fence).map(|f| f.hwnd.get()));
        if let Ok(mut f) = FENCES.lock() {
            if let Some(s) = f.get_mut(self.fence).and_then(|f| f.sheets.get_mut(f.active)).filter(|s| s.dir().is_none()) {
                for n in names { if !s.items.contains(&n) { s.items.push(n); took = true; } }
                if took { unsafe { *e = fence_drop_effect(allowed, true) }; }
            }
        }
        self.sheet_items.borrow_mut().clear();
        if took {
            save();
            // the fence shows the new items at once and the desktop hides them (the drop itself repaints nothing)
            if let Some(hwnd) = hwnd.filter(|h| *h != 0) {
                unsafe { InvalidateRect(hwnd as *mut _, ptr::null(), 0); reload_desktop(hwnd as *mut _); }
            }
        }
        Ok(())
    }
}

pub(crate) fn register_drop(hwnd: isize, i: usize) {
    let t: IDropTarget = FenceDrop { fence: i, sheet_items: Default::default() }.into();
    unsafe { let _ = RegisterDragDrop(windows::Win32::Foundation::HWND(hwnd as *mut _), &t); }
}

/// Modern Windows folder picker (IFileOpenDialog with FOS_PICKFOLDERS). Unlike SHBrowseForFolder it supports the
/// OneDrive / cloud sync-root namespace and returns the real filesystem path via SIGDN_FILESYSPATH. None = cancelled.
pub(crate) fn pick_folder(owner: HWND) -> Option<String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST).ok()?;
        dialog.Show(Some(windows::Win32::Foundation::HWND(owner as *mut _))).ok()?;
        let item = dialog.GetResult().ok()?;
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(crate::openwith::take(raw))
    }
}
