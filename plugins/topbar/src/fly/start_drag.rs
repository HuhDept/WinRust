//! Copy-only shortcut drags from Start.

use super::*;
use crate::start_pins::{PinLayout, StartItem};
use std::{fs::{self, File, OpenOptions}, io::{self, Write}, os::windows::{ffi::OsStrExt, fs::{MetadataExt, OpenOptionsExt}}, path::Path};
use windows::{
    Win32::{
        Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK},
        System::{
            Com::{CoCreateGuid, CoTaskMemFree, IDataObject, IPersistStream, STREAM_SEEK_CUR, STREAM_SEEK_SET},
            Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource, IDropSource_Impl},
            SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHCreateMemStream, SHGetIDListFromObject},
    },
    core::{BOOL, HRESULT, implement},
};
use windows_sys::Win32::{
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ},
    UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
};

#[derive(Debug, PartialEq, Eq)]
pub(in crate::fly) enum Payload { Link, File, AppsFolder }

pub(in crate::fly) fn payload(path: &str, is_file: impl FnOnce(&Path) -> bool) -> Option<Payload> {
    if path.contains('\0') {
        return None;
    }
    if let Some(id) = strip_apps_folder_prefix(path) {
        return winrust_common::apps::is_app_id(id).then_some(Payload::AppsFolder);
    }
    let file = Path::new(path);
    if !file.is_absolute() { return None; }
    let kind = match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "lnk" => Payload::Link,
        "exe" | "com" | "bat" | "cmd" | "scr" | "msc" | "cpl" | "appref-ms" | "url" | "pif" | "vbs" | "wsf" => Payload::File,
        _ => return None,
    };
    is_file(file).then_some(kind)
}

fn entry(a: Act) -> Option<(String, String)> {
    let ai = match a {
        Act::App(i) => *filtered().get(i)?,
        Act::Fav(ai) => ai,
        Act::PinItem(i) => {
            let path = match lock_pins().items.get(i)? {
                StartItem::App(p) => p.clone(),
                _ => return None,
            };
            let name = app_name_for_path(&lock_apps(), &path);
            return Some((path, name));
        }
        _ => return None,
    };
    let apps = lock_apps();
    let app = apps.get(ai).filter(|a| !a.is_group)?;
    Some((app.path_str.clone(), app.name.clone()))
}

struct Press {
    act: Act,
    path: String,
    name: String,
    payload: Payload,
    down: (i32, i32),
    limit: (i32, i32),
    moved: bool,
    original_pin: Option<usize>,
}

impl Press {
    fn crossed(&self, at: (i32, i32)) -> bool {
        if self.original_pin.is_some() {
            drag_crossed(self.down, at, None)
        } else {
            self.moved || drag_crossed(self.down, at, Some(self.limit))
        }
    }

    fn ready(&mut self, at: (i32, i32), outside: bool) -> bool {
        self.moved |= drag_crossed(self.down, at, Some(self.limit));
        self.moved && (outside || self.original_pin.is_none())
    }
}

thread_local! {
    static PRESS: Cell<Option<Press>> = const { Cell::new(None) };
    static ACTIVE: Cell<Option<HWND>> = const { Cell::new(None) };
}

pub(super) fn active(hw: HWND) -> bool { ACTIVE.get() == Some(hw) }

pub(super) unsafe fn primary_button_held() -> bool {
    let button = if GetSystemMetrics(SM_SWAPBUTTON) == 0 { VK_LBUTTON } else { VK_RBUTTON };
    GetAsyncKeyState(button as i32) < 0
}

pub(super) fn forget() { PRESS.take(); }

unsafe fn end_press(hw: HWND, p: &Press) {
    if p.original_pin.is_some() { cancel_pin_drag(hw, false); }
    if GetCapture() == hw { ReleaseCapture(); }
}

pub(super) unsafe fn cancel(hw: HWND) {
    if let Some(p) = PRESS.take() { end_press(hw, &p); }
}

fn pin_drag_source(act: Act, fav_pin_index: impl FnOnce(usize) -> Option<usize>) -> Option<(PinDragSrc, usize)> {
    match act {
        Act::PinItem(idx) => Some((PinDragSrc::Top(idx), idx)),
        Act::Fav(ai) => fav_pin_index(ai).map(|pin_idx| (PinDragSrc::MacFav { ai, pin_idx }, pin_idx)),
        _ => None,
    }
}

pub(super) unsafe fn press(hw: HWND, act: Act, down: (i32, i32)) -> bool {
    // Touch-generated mouse clicks coexist with WM_GESTURE panning.
    if GetMessageExtraInfo() as u32 & 0xFFFF_FF80 == 0xFF51_5780 || ACTIVE.get().is_some() {
        return false;
    }
    let Some((path, name)) = entry(act) else { return false };
    let Some(payload) = payload(&path, Path::is_file) else { return false };
    let dpi = GetDpiForWindow(hw);
    let limit = (GetSystemMetricsForDpi(SM_CXDRAG, dpi).max(1), GetSystemMetricsForDpi(SM_CYDRAG, dpi).max(1));
    let original_pin = pin_drag_source(act, mac_fav_pin_index).map(|(src, idx)| {
        PIN_DRAG.set(Some(PinDrag { src, down, cur: down, active: false, dirty: false, pending_reorder: None }));
        idx
    });
    PRESS.set(Some(Press { act, path, name, payload, down, limit, moved: false, original_pin }));
    SetCapture(hw);
    true
}

unsafe fn outside_start(hw: HWND, (x, y): (i32, i32)) -> bool {
    let mut r = RECT::default();
    GetClientRect(hw, &mut r) != 0 && (x < r.left || x >= r.right || y < r.top || y >= r.bottom)
}

fn restore_pin_order(layout: &mut PinLayout, src: PinDragSrc, original: usize, path: &str) -> bool {
    // Live reorder only moves this tile. Undo its move without replacing the other pins.
    let current = match src {
        PinDragSrc::Top(idx) | PinDragSrc::MacFav { pin_idx: idx, .. } => idx,
        PinDragSrc::Member { .. } => return false,
    };
    matches!(layout.items.get(current), Some(StartItem::App(pin))
        if pin == path || (matches!(src, PinDragSrc::MacFav { .. }) && same_start_app(pin, path)))
        && layout.reorder_top(current, original)
}

pub(super) unsafe fn mouse_move(hw: HWND, held: bool, at: (i32, i32)) -> bool {
    let Some(mut p) = PRESS.take() else { return false };
    if !held && p.original_pin.is_some() && PIN_DRAG.get().is_some_and(|d| d.active) {
        return false; // finish the internal pin drag as before
    }
    if !held || (p.original_pin.is_some() && PIN_DRAG.get().is_none()) {
        end_press(hw, &p);
        return true;
    }
    let outside = p.original_pin.is_some() && outside_start(hw, at);
    if p.ready(at, outside) {
        ACTIVE.set(Some(hw));
        if let Some(original) = p.original_pin
            && let Some(PinDrag { src, dirty: true, .. }) = PIN_DRAG.take()
            && restore_pin_order(&mut lock_pins(), src, original, &p.path)
        {
            PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
            if crate::start_win7() && let PinDragSrc::Top(current) = src && SEL.get() == current {
                SEL.set(original);
            }
        }
        end_press(hw, &p);
        OVER.set(None);
        InvalidateRect(hw, null(), 0);
        let dropped = drag(hw, &p);
        ACTIVE.set(None);
        if current_hwnd() == Some(hw) {
            OVER.set(None);
            if dropped {
                close_now();
            } else if GetForegroundWindow() != hw {
                close();
            } else {
                InvalidateRect(hw, null(), 0);
            }
        }
        return true;
    }
    PRESS.set(Some(p));
    outside
}

pub(super) unsafe fn release(hw: HWND, at: (i32, i32)) -> bool {
    let Some(p) = PRESS.take() else { return false };
    if p.original_pin.is_some() && PIN_DRAG.get().is_some_and(|d| d.active) && !outside_start(hw, at) {
        return false;
    }
    end_press(hw, &p);
    if !p.crossed(at) && current_hwnd() == Some(hw)
        && let Some((rc, a)) = act_at(Kind::Start, at.0, at.1)
        && a == p.act && entry(a).is_some_and(|(path, _)| path == p.path)
    {
        if matches!(a, Act::PinItem(_)) { launch_path(&p.path); } else { run_act(a, rc, at.0); }
    }
    true
}

fn shortcut_name(name: &str) -> String {
    let mut stem = String::new();
    let mut len = 0;
    for c in name.trim().chars() {
        len += c.len_utf16();
        if len > 120 { break; }
        stem.push(if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c });
    }
    let stem = stem.trim_end_matches([' ', '.']);
    if stem.is_empty() { return "App.lnk".to_string(); }
    let first = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || first.strip_prefix("COM").or_else(|| first.strip_prefix("LPT"))
            .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    if device { format!("_{stem}.lnk") } else { format!("{stem}.lnk") }
}

fn plain_dir(path: &Path) -> io::Result<File> {
    let dir = OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let meta = dir.metadata()?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(dir)
}

unsafe fn make_shortcut(p: &Press) -> Option<PathBuf> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let target = wide(&p.path);
    if p.payload == Payload::AppsFolder {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(target.as_ptr()), None).ok()?;
        let pidl = SHGetIDListFromObject(&item).ok()?;
        let set = link.SetIDList(pidl);
        CoTaskMemFree(Some(pidl as *const _));
        set.ok()?;
    } else {
        link.SetPath(PCWSTR(target.as_ptr())).ok()?;
    }
    // Serialize before dropping privileges so the only file write uses an exclusive create.
    let stream = SHCreateMemStream(None)?;
    link.cast::<IPersistStream>().ok()?.Save(&stream, true).ok()?;
    let mut len = 0;
    stream.Seek(0, STREAM_SEEK_CUR, Some(&mut len)).ok()?;
    let len = u32::try_from(len).ok()?;
    let mut bytes = vec![0u8; len as usize];
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut read = 0;
    stream.Read(bytes.as_mut_ptr().cast(), len, Some(&mut read)).ok().ok()?;
    if read != len { return None; }
    let temp = std::env::temp_dir();
    let dir = temp.join(format!("winrust-start-drag-{:?}", CoCreateGuid().ok()?));
    let file = dir.join(shortcut_name(&p.name));
    winrust_common::user_fs::run(|| {
        let _temp = plain_dir(&temp)?;
        fs::create_dir(&dir)?;
        let saved = plain_dir(&dir).and_then(|_dir| {
            let mut out = OpenOptions::new().write(true).create_new(true).share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(&file)?;
            let saved = out.write_all(&bytes);
            drop(out);
            if saved.is_err() { let _ = fs::remove_file(&file); }
            saved
        });
        if saved.is_err() { let _ = fs::remove_dir(&dir); }
        saved.map(|()| file)
    }).ok()
}

#[implement(IDropSource)]
struct ShortcutDropSource;

impl IDropSource_Impl for ShortcutDropSource_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || keys.contains(MK_RBUTTON) { return DRAGDROP_S_CANCEL; }
        if keys.contains(MK_LBUTTON) { return S_OK; }
        // Our bar can report MOVE over its Recycle Bin even for a copy-only source.
        let mut pt = POINT::default();
        if unsafe {
            GetPhysicalCursorPos(&mut pt) == 0
                || ACTIVE.get().is_some_and(|hw| wnd::point_in_window(hw, pt))
                || wnd::point_in_any_bar(pt)
        } {
            DRAGDROP_S_CANCEL
        } else {
            DRAGDROP_S_DROP
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT { DRAGDROP_S_USEDEFAULTCURSORS }
}

unsafe fn drag(hw: HWND, p: &Press) -> bool {
    if p.payload == Payload::Link { return drag_file(hw, Path::new(&p.path)); }
    let Some(file) = make_shortcut(p) else { return false };
    let dropped = drag_file(hw, &file);
    // A successful destination can keep reading this after DoDragDrop returns.
    if !dropped && let Some(dir) = file.parent() && let Some(temp) = dir.parent() {
        let _ = winrust_common::user_fs::run(|| {
            let _temp = plain_dir(temp)?;
            let held = plain_dir(dir)?;
            let removed = fs::remove_file(&file);
            drop(held);
            removed.and(fs::remove_dir(dir))
        });
    }
    dropped
}

unsafe fn drag_file(hw: HWND, file: &Path) -> bool {
    let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(path.as_ptr()), None) else { return false };
    let Ok(data) = item.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) else { return false };
    if current_hwnd() != Some(hw) || !primary_button_held() { return false; }
    let source: IDropSource = ShortcutDropSource.into();
    let mut effect = DROPEFFECT_NONE;
    DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect) == DRAGDROP_S_DROP && effect == DROPEFFECT_COPY
}

#[cfg(test)]
#[path = "start_drag_tests.rs"]
mod tests;
