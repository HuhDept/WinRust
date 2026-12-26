//! topbar: groups of apps in the Oxid dock. A group is a list of pins kept beside them (`topbar-dock-groups.txt`): the
//! pins themselves stay as they are, so every other style, and a dock without this file, shows each app on its own.
use super::*;
use crate::start_pins::{PinLayout, StartItem};
use std::sync::{Mutex, MutexGuard};

static LAYOUT: Mutex<Option<PinLayout>> = Mutex::new(None); // read at the first look

/// A group as the dock shows it.
#[derive(Clone, Default)]
pub(crate) struct Group {
    pub(crate) idx: usize, // its place in the file
    pub(crate) name: String,
    pub(crate) apps: Vec<App>,
}

#[derive(Clone)]
pub(crate) struct App {
    pub(crate) pin: usize,
    pub(crate) wins: Vec<HWND>,
}

thread_local! {
    static SHOWN: RefCell<Vec<Group>> = const { RefCell::new(Vec::new()) }; // as the buttons were last made
    static STALE: Cell<bool> = const { Cell::new(false) }; // the order in a group changed since
}

fn file() -> PathBuf { appdata_file("topbar-dock-groups.txt") }

/// Only groups: an app on its own is the dock's own pin.
fn only_groups(l: &mut PinLayout) { l.items.retain(|i| matches!(i, StartItem::Group { .. })); }

pub(crate) struct Open(MutexGuard<'static, Option<PinLayout>>);
impl std::ops::Deref for Open { type Target = PinLayout; fn deref(&self) -> &PinLayout { self.0.as_ref().unwrap() } }
impl std::ops::DerefMut for Open { fn deref_mut(&mut self) -> &mut PinLayout { self.0.as_mut().unwrap() } }

/// The groups, read from their file the first time.
pub(crate) fn lock() -> Open {
    let mut g = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(|| {
        let text = if cfg!(test) { String::new() } else { std::fs::read_to_string(file()).unwrap_or_default() };
        let mut l = PinLayout::parse_with_default(&text, crate::fly::default_group_name());
        only_groups(&mut l);
        l
    });
    Open(g)
}

/// Writes the groups down; the dock is made again at its next frame.
pub(crate) fn save(l: &PinLayout) {
    if !cfg!(test) {
        let _ = winrust_common::style::write_atomic_bytes(&file(), l.serialize().as_bytes()); // never half a list
    }
    STALE.set(true);
    unsafe {
        InvalidateRect(BAR.load(Relaxed) as HWND, null(), 0);
        second::invalidate();
    }
}

/// Before a frame: the buttons after a change made with the groups open.
pub(super) fn settle() {
    if !second::lent() && STALE.get() { refresh_buttons(); }
}

/// Changes the groups and makes the dock's buttons again. An app that is pinned no more leaves its group here.
fn change(f: impl FnOnce(&mut PinLayout) -> bool) -> bool {
    {
        let mut l = lock();
        if !f(&mut l) {
            return false;
        }
        let gone: Vec<String> = l.all_paths().into_iter().filter(|p| pin_at(p).is_none() && !std::path::Path::new(p).exists()).map(str::to_string).collect();
        gone.iter().for_each(|p| _ = l.unpin(p));
        only_groups(&mut l);
        save(&l);
    }
    refresh_buttons();
    true
}

/// Groups are the Oxid dock's: a row of icons, one for an app.
pub(crate) fn on() -> bool { mac_dock() && !uncombine() && !vert() }

fn path_of(key: &DragButton) -> Option<String> {
    if let DragButton::Pin(l) = key { Some(wstr_of(l)) } else { None }
}

fn pin_at(path: &str) -> Option<usize> {
    let low = path.to_lowercase();
    PINS.with_borrow(|p| p.iter().position(|p| wstr_of(&p.lnk).to_lowercase() == low))
}

/// The apps of each group that are pinned now, a group of one left out: (its place in the file, its name, the pins).
fn live() -> Vec<(usize, String, Vec<usize>)> {
    let l = lock();
    l.items.iter().enumerate().filter_map(|(i, it)| match it {
        StartItem::Group { name, apps } => Some((i, name.clone(), apps.iter().filter_map(|p| pin_at(p)).collect::<Vec<_>>())),
        _ => None,
    }).filter(|g| g.2.len() > 1).collect()
}

/// The apps of a group stand together in `order`, where the first of them is.
pub(crate) fn gather(order: &mut Vec<DragButton>) {
    if !on() { return; }
    for (.., pins) in live() {
        let keys: Vec<DragButton> = PINS.with_borrow(|p| pins.iter().map(|&i| DragButton::Pin(p[i].lnk.clone())).collect());
        let Some(at) = order.iter().position(|k| *k == keys[0]) else { continue };
        let at = at - order[..at].iter().filter(|k| keys.contains(k)).count();
        order.retain(|k| !keys.contains(k));
        order.splice(at..at, keys);
    }
}

/// Puts the buttons of each group into one: that of its first app, with the windows of all.
pub(crate) fn fold(btns: &mut Vec<Btn>) {
    STALE.set(false);
    let mut shown = vec![];
    for (idx, name, pins) in if on() { live() } else { vec![] } {
        let apps: Vec<App> = pins.iter().filter_map(|&p| btns.iter().find(|b| b.pin == Some(p)).map(|b| App { pin: p, wins: b.wins.clone() })).collect();
        if apps.len() < 2 { continue; }
        btns.retain(|b| b.pin.is_none_or(|p| p == apps[0].pin || !pins.contains(&p)));
        if let Some(b) = btns.iter_mut().find(|b| b.pin == Some(apps[0].pin)) {
            b.wins = apps.iter().flat_map(|a| a.wins.iter().copied()).collect();
        }
        shown.push(Group { idx, name, apps });
    }
    SHOWN.set(shown);
}

/// The group whose button is `b`.
pub(crate) fn of(b: &Btn) -> Option<Group> {
    let pin = b.pin?;
    SHOWN.with_borrow(|s| s.iter().find(|g| g.apps[0].pin == pin).cloned())
}

/// The group at button `h`.
pub(crate) fn at(h: i32) -> Option<Group> {
    if h < 1 { return None; }
    BTNS.with_borrow(|b| b.get(h as usize).cloned()).and_then(|b| of(&b))
}

/// What stands on a group's plate `s` large at `x`, `y`: up to nine of its apps' icons.
pub(super) unsafe fn tile(on: &mut zoom::Stage, g: &Group, [x, y, s]: [f32; 3], dark: f32) {
    for (at, rad, c, a) in folder::plate([x, y, s], dark) {
        on.fill(at, rad, c, a);
    }
    for (app, [cx, cy, q]) in g.apps.iter().zip(folder::cells(s, g.apps.len())) {
        let ic = PINS.with_borrow(|p| p.get(app.pin).map_or(null_mut(), |p| p.icon));
        let ic = second::icon_for(&Btn { pin: Some(app.pin), wins: vec![], icon: ic, mon: 0, title: String::new() }, ic);
        if !ic.is_null() {
            on.icon(ic, [x + cx, y + cy, q], dark);
        }
    }
}

/// The app at `path` for the open group: its name, its icon, and whether it runs.
pub(crate) unsafe fn face(path: &str) -> (String, HICON, bool) {
    let Some(i) = pin_at(path) else { return (stem(path), null_mut(), false) };
    let (icon, target, id) = PINS.with_borrow(|p| (p[i].icon, p[i].target.clone(), p[i].aumid.clone()));
    let runs = SHOWN.with_borrow(|s| s.iter().flat_map(|g| &g.apps).any(|a| a.pin == i && !a.wins.is_empty()));
    let name = real_name(&target, null_mut(), &id);
    (if name.is_empty() { stem(path) } else { name }, icon, runs)
}

fn stem(path: &str) -> String { std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned() }

/// A click on an app of the open group, which has closed: starts the app or goes to its window.
pub(crate) unsafe fn activate(path: &str, cx: i32) {
    let Some(pin) = pin_at(path) else { return };
    let (lead, wins) = SHOWN.with_borrow(|s| s.iter().find_map(|g| g.apps.iter().find(|a| a.pin == pin).map(|a| (g.apps[0].pin, a.wins.clone())))).unwrap_or((pin, vec![]));
    clear_toggle();
    match wins[..] {
        [] => {
            bounce(-(lead as isize) - 1, false);
            crate::launch_pin(pin);
        }
        [w] => bring(w),
        // several windows of it: pick which one
        _ => if !click_group(&wins) { menu_of(path, cx) },
    }
}

/// The dock's own menu for the app at `path` in a group.
pub(crate) unsafe fn menu_of(path: &str, cx: i32) {
    let Some(pin) = pin_at(path) else { return };
    let (icon, wins) = (PINS.with_borrow(|p| p[pin].icon), SHOWN.with_borrow(|s| s.iter().flat_map(|g| &g.apps).find(|a| a.pin == pin).map(|a| a.wins.clone())).unwrap_or_default());
    crate::appmenu::pin_menu(BAR.load(Relaxed) as HWND, wins, Some(pin), icon, cx, true);
}

/// Whether the app at `path` is in a group the dock shows.
pub(crate) fn holds(path: &str) -> bool {
    pin_at(path).is_some_and(|i| SHOWN.with_borrow(|s| s.iter().any(|g| g.apps.iter().any(|a| a.pin == i))))
}

/// The app at `path` stands beside its group from now on.
pub(crate) fn take_out(path: &str) {
    if change(|l| matches!(l.find(path), Some((g, Some(m))) if l.ungroup_item(g, m, None))) {
        save_button_order();
    }
}

/// The menu of the group `g` over screen x `cx`.
pub(crate) unsafe fn menu(g: Group, cx: i32) {
    use crate::fly::{MItem, folder_labels, menu};
    let [open, rename, ungroup] = folder_labels();
    let all = t!("Открыть все", "Open all", ar: "فتح الكل", ja: "すべて開く", pt: "Abrir todos", zh: "全部打开", cs: "Otevřít vše", es: "Abrir todo", de: "Alle öffnen", fr: "Tout ouvrir", tr: "Tümünü aç", tw: "全部開啟", ko: "모두 열기", uk: "Відкрити всі", pl: "Otwórz wszystkie");
    let items = vec![MItem::new(open).sym("\u{E8A7}"), MItem::new(rename).sym("\u{E8AC}"), MItem::new(all).sym("\u{E8F4}"), MItem::new(ungroup).sym("\u{E8E6}").sep()];
    thumbs::hide_preview();
    menu(cx, None, items, move |i| {
        match i {
            0 | 1 => crate::fly::open_dock_group(g.idx, cx, i == 1),
            2 => for a in &g.apps {
                match a.wins.first() { Some(&w) => bring(w), None => crate::launch_pin(a.pin) }
            },
            _ => if change(|l| l.ungroup(g.idx)) { save_button_order() },
        }
        InvalidateRect(BAR.load(Relaxed) as HWND, null(), 0);
        second::invalidate();
    });
}

/// The pin of `key`; an app that only runs gets one, where its button is.
unsafe fn pinned(key: &DragButton) -> Option<String> {
    let DragButton::Window(w) = *key else { return path_of(key) };
    let w = w as HWND;
    let (exe, had) = (exe_of(w), PINS.with_borrow(|p| p.len()));
    if let Some(r) = relaunch_of(w) {
        pin_relaunch(&r);
    } else if is_app_frame(&exe) {
        pin_store_app(&store_window_id(w)?);
    } else if !exe.is_empty() {
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        pin_exe(&exe, &proc_args(pid, &exe));
    }
    let lnk = PINS.with_borrow(|p| p.get(had).map(|p| p.lnk.clone()))?; // none: it cannot be pinned
    BUTTON_ORDER.with_borrow_mut(|o| if let Some(k) = o.iter_mut().find(|k| *k == key) { *k = DragButton::Pin(lnk.clone()) });
    Some(wstr_of(&lnk))
}

/// Puts the app `from` into the group at `to`, or makes a group of the two.
pub(crate) unsafe fn join(from: &DragButton, to: &DragButton) {
    // the one it is dropped on first: the group stands there
    let (Some(with), Some(path)) = (pinned(to), pinned(from)) else { return refresh_buttons() };
    if change(|l| l.join(&path, &with, crate::fly::default_group_name())) {
        save_button_order();
    }
}

/// Whether `key` is the button of a group.
pub(crate) fn is_group(key: &DragButton) -> bool {
    path_of(key).and_then(|p| pin_at(&p)).is_some_and(|i| SHOWN.with_borrow(|s| s.iter().any(|g| g.apps[0].pin == i)))
}

/// Takes app `m` out of the group at `idx` of the file, to be dragged on: its button.
pub(crate) fn lift(idx: usize, m: usize) -> Option<DragButton> {
    let pin = match lock().items.get(idx)? { StartItem::Group { apps, .. } => pin_at(apps.get(m)?)?, _ => return None };
    let key = PINS.with_borrow(|p| DragButton::Pin(p[pin].lnk.clone()));
    change(|l| l.ungroup_item(idx, m, None)).then_some(key)
}

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;
