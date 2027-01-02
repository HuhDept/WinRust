//! Thumbnail-toolbar buttons an app registers for its taskbar button (#1813): ITaskbarList3::ThumbBarAddButtons,
//! ThumbBarUpdateButtons, and ThumbBarSetImageList arrive on our task band (the window
//! TaskbandHWND names) as shared-memory blocks. We copy each icon synchronously before the caller destroys its own
//! handle, show the buttons under that window's preview, and post clicks back as WM_COMMAND / THBN_CLICKED.

mod transfer;
mod wire;
pub(crate) use transfer::Update;

use super::*;
use super::preview_state::PreviewCard;
use std::sync::Arc;

/// One marshaled THUMBBUTTON: dwMask@0, iId@4, iBitmap@8, hIcon@12, szTip (260 u16)@16, dwFlags@536, 540 bytes.
const BTN: usize = 540;
const MAX_BTNS: usize = 7; // the taskbar shows no more than seven thumbnail-toolbar buttons
const THB_BITMAP: u32 = 1;
const THB_ICON: u32 = 2;
const THB_FLAGS: u32 = 8;
const THBF_DISABLED: u32 = 1;
const THBF_DISMISSONCLICK: u32 = 2;
const THBF_NOBACKGROUND: u32 = 4;
const THBF_HIDDEN: u32 = 8;
const THBF_NONINTERACTIVE: u32 = 16;
const THBN_CLICKED: u32 = 0x1800;
const I_IMAGECALLBACK: u32 = (-1i32) as u32;
const I_IMAGENONE: u32 = (-2i32) as u32;

/// An `HICON` owned by `topbar`, destroyed automatically when no stored button or open preview references it.
// Process-owned USER handles are valid across threads. Only CopyIcon and
// ImageList_GetIcon results enter an Arc. Drop releases the last reference.
pub(crate) struct OwnedIcon(usize);

impl OwnedIcon {
    pub(crate) unsafe fn copy_from(raw: HICON) -> Option<Arc<Self>> {
        if raw.is_null() {
            return None;
        }
        let copy = CopyIcon(raw);
        (!copy.is_null()).then(|| Arc::new(Self(copy as usize)))
    }

    pub(crate) fn from_owned(icon: HICON) -> Option<Arc<Self>> {
        (!icon.is_null()).then(|| Arc::new(Self(icon as usize)))
    }

    pub(crate) fn handle(&self) -> HICON {
        self.0 as HICON
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        unsafe { DestroyIcon(self.handle()); }
    }
}

/// One parsed `THUMBBUTTON` entry before copying any `HICON` handles (kept pure for unit testing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawButton {
    pub(crate) id: u32,
    pub(crate) bitmap: Option<u32>,
    pub(crate) raw_icon: Option<isize>,
    pub(crate) flags: Option<u32>,
}

enum IconUpdate {
    Keep,
    Clear,
    Set(Arc<OwnedIcon>),
}

struct ButtonUpdate {
    id: u32,
    icon: IconUpdate,
    bitmap: Option<u32>,
    flags: Option<u32>,
}

struct StoredButton {
    id: u32,
    icon: Option<Arc<OwnedIcon>>, // explicit THB_ICON copy (overrides bitmap when Some)
    bitmap: Option<u32>,         // THB_BITMAP index into the window's image list
    flags: Option<u32>,          // THBF_*
}

struct WindowTb {
    hwnd: isize,
    buttons: Vec<StoredButton>,
    images: Vec<Option<Arc<OwnedIcon>>>,
}

/// Resolved thumbnail-toolbar button handed to the preview popup.
#[derive(Clone)]
pub(crate) struct TbButton {
    pub(crate) id: u32,
    pub(crate) icon: Arc<OwnedIcon>,
    pub(crate) flags: u32,
}

impl TbButton {
    pub(super) fn enabled(&self) -> bool {
        self.flags & THBF_DISABLED == 0
    }

    pub(super) fn interactive(&self) -> bool {
        self.flags & (THBF_DISABLED | THBF_NONINTERACTIVE) == 0
    }

    pub(super) fn dismiss_on_click(&self) -> bool {
        self.flags & THBF_DISMISSONCLICK != 0
    }

    pub(super) fn no_background(&self) -> bool {
        self.flags & THBF_NOBACKGROUND != 0
    }
}

thread_local! {
    static TB: RefCell<Vec<WindowTb>> = const { RefCell::new(Vec::new()) }; // per app window
}

/// Parses one marshaled button block: a `u32` count followed by `cButtons` 540-byte `THUMBBUTTON` entries.
pub(crate) fn parse_buttons(b: &[u8]) -> Vec<RawButton> {
    if b.len() < 4 {
        return Vec::new();
    }
    let n = u32::from_le_bytes(b[0..4].try_into().unwrap()).min(MAX_BTNS as u32) as usize;
    (0..n)
        .filter_map(|i| {
            let o = 4 + i * BTN;
            let btn = b.get(o..o + BTN)?;
            let word = |k: usize| u32::from_le_bytes(btn[k..k + 4].try_into().unwrap());
            let mask = word(0);
            let bitmap = (mask & THB_BITMAP != 0).then(|| word(8));
            // 32-bit marshaled HICON is sign-extended to pointer width on x64 (LongToHandle).
            let raw_icon = (mask & THB_ICON != 0).then(|| word(12) as i32 as isize);
            let flags = (mask & THB_FLAGS != 0).then(|| word(536));
            (bitmap.is_some() || raw_icon.is_some() || flags.is_some()).then(|| RawButton { id: word(4), bitmap, raw_icon, flags })
        })
        .collect()
}

fn clean_bitmap(idx: u32) -> Option<u32> {
    (idx != I_IMAGECALLBACK && idx != I_IMAGENONE).then_some(idx)
}

fn materialize(raw: Vec<RawButton>, copy_icon: impl Fn(isize) -> Option<Arc<OwnedIcon>>) -> Vec<ButtonUpdate> {
    raw.into_iter()
        .map(|b| {
            let icon = match b.raw_icon {
                Some(0) => IconUpdate::Clear,
                Some(h) => copy_icon(h).map_or(IconUpdate::Keep, IconUpdate::Set),
                None if b.bitmap.is_some() => IconUpdate::Clear, // explicit THB_BITMAP without THB_ICON switches to image list
                None => IconUpdate::Keep,
            };
            ButtonUpdate { id: b.id, icon, bitmap: b.bitmap, flags: b.flags }
        })
        .collect()
}

fn from_updates(got: Vec<ButtonUpdate>) -> Vec<StoredButton> {
    got.into_iter()
        .map(|b| StoredButton {
            id: b.id,
            icon: match b.icon { IconUpdate::Set(ic) => Some(ic), IconUpdate::Keep | IconUpdate::Clear => None },
            bitmap: b.bitmap.and_then(clean_bitmap),
            flags: b.flags,
        })
        .collect()
}

/// An update changes only what it brings: Windows has no call to take a button away, so apps hide it with flags alone.
fn merge(have: &mut Vec<StoredButton>, got: Vec<ButtonUpdate>) {
    for b in got {
        let full = have.len() >= MAX_BTNS;
        match have.iter_mut().find(|x| x.id == b.id) {
            Some(x) => {
                match b.icon {
                    IconUpdate::Set(ic) => x.icon = Some(ic),
                    IconUpdate::Clear => x.icon = None,
                    IconUpdate::Keep => {}
                }
                if let Some(idx) = b.bitmap {
                    x.bitmap = clean_bitmap(idx);
                }
                x.flags = b.flags.or(x.flags);
            }
            None if full => {}
            None => have.push(StoredButton {
                id: b.id,
                icon: match b.icon { IconUpdate::Set(ic) => Some(ic), IconUpdate::Keep | IconUpdate::Clear => None },
                bitmap: b.bitmap.and_then(clean_bitmap),
                flags: b.flags,
            }),
        }
    }
}

fn shown(all: &[StoredButton], images: &[Option<Arc<OwnedIcon>>]) -> Vec<TbButton> {
    all.iter()
        .filter(|b| b.flags.unwrap_or(0) & THBF_HIDDEN == 0)
        .filter_map(|b| {
            let icon = b.icon.clone().or_else(|| b.bitmap.and_then(|i| images.get(i as usize).and_then(Option::as_ref).cloned()))?;
            Some(TbButton { id: b.id, icon, flags: b.flags.unwrap_or(0) })
        })
        .collect()
}

/// The visible buttons registered for a window; entries of windows that are gone are dropped.
pub(crate) fn buttons_of(w: HWND) -> Vec<TbButton> {
    TB.with_borrow_mut(|all| {
        all.retain(|e| unsafe { IsWindow(e.hwnd as HWND) != 0 });
        all.iter().find(|e| e.hwnd == w as isize).map_or_else(Vec::new, |e| shown(&e.buttons, &e.images))
    })
}

/// The buttons per card, in card order. A group card has none: only one window owns a thumbnail toolbar.
pub(super) fn for_cards(cards: &[PreviewCard]) -> Vec<Vec<TbButton>> {
    cards.iter().map(|c| c.window_hwnd().map_or_else(Vec::new, buttons_of)).collect()
}

unsafe fn notify_preview() {
    let pv = super::preview_state::PVWND.get(); // a preview already up takes the new buttons
    if !pv.is_null() && IsWindowVisible(pv) != 0 {
        PostMessageW(pv, super::PV_MEDIA_REFRESH, 0, 0);
    }
}

/// A click goes back to the app the way the taskbar sends it: WM_COMMAND with the button's id and THBN_CLICKED.
pub(crate) unsafe fn click(w: HWND, id: u32) {
    PostMessageW(w, WM_COMMAND, ((THBN_CLICKED << 16) | (id & 0xffff)) as usize, 0);
}

#[cfg(test)]
#[path = "../thumbbar_tests.rs"]
mod tests;
