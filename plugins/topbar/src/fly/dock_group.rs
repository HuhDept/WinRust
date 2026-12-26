//! topbar flyouts: the open group of the Oxid dock, a small pane of glass over its icon. It is the card of Start's groups
//! (`start_pins_ui`) in a window of its own: the same title, rows, keys and dragging, on the dock's groups.
use super::*;
use crate::mac::groups;

thread_local! {
    static SHUT: Cell<(usize, u64)> = const { Cell::new((usize::MAX, 0)) }; // the group closed last, and when
    static PRESSED: Cell<u64> = const { Cell::new(0) }; // a press on the dock, before it closes what is open
}

pub(super) fn is_on() -> bool { FLY.get() == Some(Kind::Group) }

/// A button of the dock is pressed: a group that closes from now on is not opened again by the same click.
pub(crate) unsafe fn pressed() { PRESSED.set(now_ms()); }

pub(super) unsafe fn closing() {
    if let Some(og) = OPEN_PIN_GROUP.get().filter(|_| is_on()) {
        SHUT.set((og.idx, now_ms()));
    }
}

/// A click on the dock's group `idx`, its button at screen x `cx`: opens it, or leaves it closed when it was open.
pub(crate) unsafe fn click_dock_group(idx: usize, cx: i32) {
    let (last, at) = SHUT.get();
    if last != idx || at + 60 < PRESSED.get() || now_ms().saturating_sub(at) > 3000 {
        open_dock_group(idx, cx, false);
    }
}

/// Opens the dock's group `idx` over screen x `cx`; `rename`: with its name ready to be typed over.
pub(crate) unsafe fn open_dock_group(idx: usize, cx: i32, rename: bool) {
    if FLY.get().is_some() { close_now(); }
    crate::thumbs::hide_preview();
    MENU_X.set(cx);
    let apps = match groups::lock().items.get(idx) {
        Some(crate::start_pins::StartItem::Group { apps, .. }) => apps.len(),
        _ => return,
    };
    DOCK_GROUP.set((idx, apps));
    open_panel(Kind::Group, None);
    if let Some((_, name, _)) = open_group_snapshot().filter(|_| rename && is_on()) {
        begin_group_rename(FH.get(), name);
        InvalidateRect(FH.get(), null(), 0);
    }
}

thread_local! { pub(super) static DOCK_GROUP: Cell<(usize, usize)> = const { Cell::new((0, 2)) }; } // the open one, and how many apps it has

/// The pane's size: what the card of its apps needs.
pub(super) fn dock_group_size() -> (i32, i32) {
    let n = DOCK_GROUP.get().1; // asked for while the groups are locked
    (group_card_w(group_card_cols(n)), GROUP_TITLE_H + n.div_ceil(group_card_cols(n)).clamp(1, 4) as i32 * GRID_H + 12)
}

/// The groups the open card shows: the dock's or Start's.
pub(super) enum Groups { Dock(groups::Open), Start(std::sync::MutexGuard<'static, crate::start_pins::PinLayout>) }
impl std::ops::Deref for Groups {
    type Target = crate::start_pins::PinLayout;
    fn deref(&self) -> &Self::Target { match self { Groups::Dock(l) => l, Groups::Start(l) => l } }
}
impl std::ops::DerefMut for Groups {
    fn deref_mut(&mut self) -> &mut Self::Target { match self { Groups::Dock(l) => l, Groups::Start(l) => l } }
}

pub(super) fn lock_groups() -> Groups { if is_on() { Groups::Dock(groups::lock()) } else { Groups::Start(lock_pins()) } }

pub(super) fn save_groups(l: &crate::start_pins::PinLayout) { if is_on() { groups::save(l) } else { save_pins(l) } }

/// The size of what the open card is in.
pub(super) fn card_room() -> (i32, i32) { size(if is_on() { Kind::Group } else { Kind::Start }) }

/// An app of the open card was chosen: the panel closes, then it starts or comes to the front.
pub(super) unsafe fn choose_member(path: &str) {
    if is_on() {
        let cx = MENU_X.get();
        close_now();
        groups::activate(path, cx);
    } else {
        launch_path(path);
        close();
    }
}

/// The menu of app `m` of the open group, which it replaces.
pub(super) unsafe fn member_menu(m: usize) {
    if let Some(path) = open_group_snapshot().and_then(|(_, _, apps)| apps.get(m).cloned()) {
        commit_group_rename(FH.get());
        groups::menu_of(&path, MENU_X.get());
    }
}

/// An app dragged out of the pane is in hand over the dock from there on, beside its group.
pub(super) unsafe fn lift_to_dock(d: PinDrag, x: i32, y: i32) -> bool {
    let PinDragSrc::Member { group, member } = d.src else { return false };
    let (w, h) = (sc(size(Kind::Group).0), sc(size(Kind::Group).1));
    let m = sc(8);
    if !d.active || x >= -m && x < w + m && y >= -m && y < h + m {
        return false;
    }
    let bar = crate::BAR.load(Relaxed) as HWND;
    let mut at = POINT { x, y };
    ClientToScreen(FH.get(), &mut at);
    PIN_DRAG.set(None);
    close_now();
    let Some(button) = groups::lift(group, member) else { return true };
    ScreenToClient(bar, &mut at);
    let grab = crate::bar_layout(bar).bw / 2;
    crate::BUTTON_DRAG.set(Some(crate::ButtonDrag { button, new_instance: false, start_x: at.x, start_y: at.y, moved: true, grab, cur_x: at.x }));
    SetCapture(bar);
    InvalidateRect(bar, null(), 0);
    true
}
