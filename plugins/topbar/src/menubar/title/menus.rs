//! The menus of the maximized app. A classic menu bar is read from Windows and shown in our glass; what is picked is sent to
//! the app as its own menu would send it, once. A menu the app draws itself is opened by the app.

use super::*;
use windows_sys::Win32::Foundation::POINT;

const MOST: i32 = 40; // rows: a longer one is left to the app, whose menu can scroll

/// "&File\tAlt+F" -> ("File", "Alt+F"); "&&" is a real "&".
pub(super) fn label(raw: &str) -> (String, String) {
    let (name, key) = raw.split_once(['\t', '\u{8}']).unwrap_or((raw, ""));
    (name.replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&").trim().to_string(), key.trim().to_string())
}

/// The letter that opens it with Alt.
pub(super) fn letter(raw: &str) -> Option<char> {
    let rest = raw.replace("&&", "");
    rest.split_once('&').and_then(|(_, r)| r.chars().next())
}

struct Entry {
    raw: String,
    kind: u32,
    state: u32,
    id: u32,
    sub: HMENU,
}

unsafe fn entry(m: HMENU, i: i32) -> Option<Entry> {
    let mut buf = [0u16; 260];
    let mut mi: MENUITEMINFOW = zeroed();
    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
    mi.fMask = MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING;
    (mi.dwTypeData, mi.cch) = (buf.as_mut_ptr(), 259);
    if GetMenuItemInfoW(m, i as u32, 1, &mut mi) == 0 {
        return None;
    }
    let raw = if mi.fType & (MFT_OWNERDRAW | MFT_BITMAP) != 0 { String::new() } else { wstr_of(&buf) };
    Some(Entry { raw, kind: mi.fType, state: mi.fState, id: mi.wID, sub: mi.hSubMenu })
}

/// The names in the menu bar of `w`; empty: it has none that can be read.
pub(super) unsafe fn names(w: HWND) -> Vec<Menu> {
    let m = GetMenu(w);
    if m.is_null() {
        return Vec::new();
    }
    let all = (0..GetMenuItemCount(m).clamp(0, 24)).filter_map(|i| Some((i, label(&entry(m, i)?.raw).0)));
    all.filter(|(_, n)| !n.is_empty()).map(|(i, name)| Menu { name, from: From::App(i) }).collect()
}

/// Opens the menu `m` of the app `w` under screen x `cx`.
pub(super) unsafe fn open_menu(w: HWND, m: &Menu, bar: HWND, cx: i32) {
    match m.from {
        From::Window => fly::menu_on(bar, cx, true, || window_menu(w, cx)),
        From::Auto(i) => auto::open(w, i),
        From::App(i) => {
            let top = GetMenu(w);
            let Some(e) = (!top.is_null()).then(|| entry(top, i)).flatten() else { return };
            if e.sub.is_null() {
                send(w, top, i, e.id);
            } else {
                tell(w, WM_INITMENU, top as usize, 0);
                if !show(w, top, e.sub, i, bar, cx) {
                    // drawn by the app itself, or endless: its own menu then, opened with its letter
                    force_fg(w);
                    PostMessageW(w, WM_SYSCOMMAND, SC_KEYMENU as usize, letter(&e.raw).map_or(0, |c| c as isize));
                }
            }
        }
    }
}

/// The app is told and gets a moment to put the menu in order (what is grey, what is ticked).
unsafe fn tell(w: HWND, msg: u32, wp: usize, lp: isize) {
    let mut out = 0usize;
    SendMessageTimeoutW(w, msg, wp, lp, SMTO_ABORTIFHUNG, 300, &mut out);
}

/// Shows `sub`, the item `at` of `parent`. False: it cannot be shown here.
unsafe fn show(w: HWND, parent: HMENU, sub: HMENU, at: i32, bar: HWND, cx: i32) -> bool {
    let _ = parent;
    tell(w, WM_INITMENUPOPUP, sub as usize, (at & 0xFFFF) as isize);
    let n = GetMenuItemCount(sub);
    if !(1..=MOST).contains(&n) {
        return false;
    }
    let (mut items, mut acts, mut line) = (Vec::new(), Vec::new(), false);
    for i in 0..n {
        let Some(e) = entry(sub, i) else { return false };
        if e.kind & MFT_SEPARATOR != 0 {
            line = !items.is_empty();
            continue;
        }
        let (name, key) = label(&e.raw);
        if name.is_empty() {
            return false;
        }
        let mut it = fly::MItem::new(name).hint(if e.sub.is_null() { key } else { "›".into() });
        (it.off, it.on) = (e.state & MFS_DISABLED != 0, e.state & MFS_CHECKED != 0);
        items.push(if std::mem::take(&mut line) { it.sep() } else { it });
        acts.push((i, e.id, e.sub as isize));
    }
    if items.is_empty() {
        return false;
    }
    if items.iter().any(|it: &fly::MItem| it.label.chars().count() + it.hint.chars().count() > 30) {
        fly::widen_next_menu(80);
    }
    let sub = sub as isize;
    fly::menu_on(bar, cx, true, || {
        fly::menu(cx, None, items, move |i| {
            let Some(&(at, id, below)) = acts.get(i) else { return };
            if below == 0 {
                send(w, sub as HMENU, at, id);
            } else {
                show(w, sub as HMENU, below as HMENU, at, bar, cx);
            }
        })
    });
    true
}

/// What the app's own menu would send for the item `at` of `m`.
pub(super) unsafe fn send(w: HWND, m: HMENU, at: i32, id: u32) {
    if IsWindow(w) == 0 {
        return;
    }
    let (mut bar, mut own): (MENUINFO, MENUINFO) = (zeroed(), zeroed());
    for (h, i) in [(GetMenu(w), &mut bar), (m, &mut own)] {
        (i.cbSize, i.fMask) = (size_of::<MENUINFO>() as u32, MIM_STYLE);
        GetMenuInfo(h, i);
    }
    force_fg(w); // Paste and the like go to the window with the keyboard
    if (bar.dwStyle | own.dwStyle) & MNS_NOTIFYBYPOS != 0 {
        PostMessageW(w, WM_MENUCOMMAND, at as usize, m as isize);
    } else {
        PostMessageW(w, WM_COMMAND, (id & 0xFFFF) as usize, 0);
    }
}

/// Ours: what can be done with the window, and the app's other windows.
unsafe fn window_menu(w: HWND, cx: i32) {
    #[derive(Clone, Copy)]
    enum Do { Min, Restore, Monitor, Win(HWND) }
    let mut v = vec![(fly::MItem::new(words::minimize()).sym("\u{E921}"), Do::Min), (fly::MItem::new(words::restore()).sym("\u{E923}"), Do::Restore)];
    if GetSystemMetrics(SM_CMONITORS) > 1 {
        v.push((fly::MItem::new(words::monitor()).sym("\u{E7F4}"), Do::Monitor));
    }
    for (i, &x) in siblings(w).map(|s| s.1).unwrap_or_default().iter().take(12).enumerate() {
        let mut it = fly::MItem::new(win_title(x));
        it.on = x == w;
        v.push((if i == 0 { it.sep() } else { it }, Do::Win(x)));
    }
    let (items, acts): (Vec<_>, Vec<_>) = v.into_iter().unzip();
    fly::menu(cx, None, items, move |i| match acts.get(i) {
        Some(Do::Min) => minimize(w),
        Some(Do::Restore) => restore(w),
        Some(Do::Monitor) => crate::appmenu::next_monitor(w),
        Some(&Do::Win(x)) => bring(x),
        None => {}
    });
}

/// A normal window again, as its own button does it.
pub(super) unsafe fn restore(w: HWND) {
    PostMessageW(w, WM_SYSCOMMAND, SC_RESTORE as usize, 0);
}

/// Restored under the pointer and in its hand, as a title bar that is dragged off.
pub(super) unsafe fn tear_off(w: HWND, p: POINT) {
    let mut wp: WINDOWPLACEMENT = zeroed();
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    if IsHungAppWindow(w) != 0 || GetWindowPlacement(w, &mut wp) == 0 {
        return;
    }
    let (r, m) = (wp.rcNormalPosition, barmon::rect());
    let (wide, high) = (r.right - r.left, r.bottom - r.top);
    let left = p.x - (wide as i64 * (p.x - m[0]) as i64 / (m[2] - m[0]).max(1) as i64) as i32;
    wp.showCmd = SW_SHOWNORMAL as u32;
    // the placement does not count what the top bar takes
    let top = p.y - sc(14) - height();
    wp.rcNormalPosition = RECT { left, top, right: left + wide, bottom: top + high };
    SetWindowPlacement(w, &wp);
    force_fg(w);
    PostMessageW(w, WM_SYSCOMMAND, (SC_MOVE | HTCAPTION) as usize, 0);
}
