//! topbar: the right click menu of a button and moving the bar between monitors.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

mod clock;
pub(super) use clock::{clock_menu, windows_ru, wstr_of};

/// Right-click menu of an app button, like the Windows 11 jump list: the app on top, its windows (when there are several),
/// open / run as administrator / pin / Start, then close and end process in red.
pub(super) unsafe fn app_menu(hwnd: HWND, h: i32) {
    app_menu_on(hwnd, h, None);
}

/// The same menu for another monitor's bar: `on` is `(screen x, bar, bar at the top)`, and the menu opens there, over
/// that bar, instead of above the primary bar's button.
pub(super) unsafe fn app_menu_on(hwnd: HWND, h: i32, on: Option<(i32, HWND, bool)>) {
    #[derive(Clone, Copy)]
    enum A {
        Win(HWND),
        Open,
        Admin,
        DiffUser,
        CopyPath,
        Pin,
        Left,
        Right,
        Start,
        Monitor,
        AlwaysOnTop,
        MinimizeAll,
        RestoreAll,
        Close,
        Kill,
        Color,
        NoColor,
        Jump(usize),
        Caption,
    }
    let (wins, pin, bicon) = BTNS.with_borrow(|b| b.get(h as usize).map(|b| (b.wins.clone(), b.pin, b.icon)).unwrap_or((vec![], None, null_mut())));
    let exe = wins.first().map(|&w| exe_of(w)).unwrap_or_default();
    let store = wins.first().filter(|_| is_app_frame(&exe)).and_then(|&w| store_window_id(w));
    // Snapshot the pin before calling the shell. A pin can move or disappear while the menu is open.
    let (lnk, picon, manager_pin, pin_target, program, package, terminal) = pin.and_then(|p| PINS.with_borrow(|pins| {
        let x = pins.get(p)?;
        let package = x.aumid.contains('!').then(|| x.aumid.clone());
        Some((wstr_of(&x.lnk), x.icon, x.file_manager, x.target.clone(), winrust_common::launch::is_program(&x.target), package, fly::Launcher::terminal_pin(x)))
    })).unwrap_or_default();
    let has_target = !pin_target.is_empty();
    let manager = file_manager::replacement().filter(|_| manager_pin || (pin.is_none() && wins.first().is_some_and(|&w| file_manager::window(w, &exe))));
    let relaunch = wins.first().filter(|_| pin.is_none() && manager.is_none()).and_then(|&w| relaunch_of(w));
    let launch = if let Some(rx) = &manager { rx.to_string_lossy().into_owned() } else if lnk.is_empty() { exe.clone() } else { lnk.clone() };
    let stem = std::path::Path::new(&launch).file_stem().unwrap_or_default().to_string_lossy().to_string();
    // a window that names its own app (one exe with several tools, such as wintools) shows that name, not the exe's
    let own_name = wins.first().map(|&w| unsafe { win_relaunch_name(w) }).unwrap_or_default();
    let name: String = if manager.is_some() {
        file_manager::NAME.into()
    } else if !own_name.is_empty() {
        own_name
    } else {
        stem.chars().take(1).flat_map(char::to_uppercase).chain(stem.chars().skip(1)).collect()
    };
    let sub = match (wins.len(), pin.is_some()) {
        (0, _) => tr!("topbar.pinned_not_running").to_string(),
        (n, true) => trf!("topbar.pinned", windows_ru(n)),
        (n, false) => trf!("topbar.running", windows_ru(n)),
    };
    let icon = if picon.is_null() { bicon } else { picon };
    let admin = if !lnk.is_empty() {
        terminal.or_else(|| fly::Launcher::for_pin(&launch, manager.is_some() || program, package.as_deref().unwrap_or_default()))
    } else { None };
    let diff_user = if !lnk.is_empty() {
        let target = if manager.is_some() { launch.as_str() } else { pin_target.as_str() };
        if package.is_none() && fly::Launcher::for_exe(target).is_some() {
            admin.as_ref().and_then(fly::Launcher::for_different_user)
        } else {
            None
        }
    } else {
        fly::Launcher::for_exe(&launch)
    };
    let mut items: Vec<(fly::MItem, A)> = Vec::with_capacity(8 + wins.len().min(6));
    if wins.len() > 1 {
        for &w in wins.iter().take(6) {
            items.push((fly::MItem { icon: icon_of(w), ..fly::MItem::new(win_title(w)).closable() }, A::Win(w)));
        }
    }
    // the app's own jump list, as on the Windows taskbar: its categories ("Recently closed"), then its tasks ("New
    // incognito window" in Brave or Chrome)
    let jexe = if !exe.is_empty() { exe.clone() } else if !lnk.is_empty() && manager.is_none() { lnk_target(&wide(&lnk)) } else { String::new() };
    let mut jumps: Vec<_> = Vec::new();
    if !jexe.is_empty() {
        for g in jump::for_exe(&jexe) {
            let caption = g.name.clone().unwrap_or_else(|| tr!("topbar.tasks").to_string());
            let head = fly::MItem::head(caption);
            items.push((if items.is_empty() { head } else { head.sep() }, A::Caption));
            for it in g.items.into_iter().take(if g.name.is_some() { 5 } else { 8 }) {
                items.push((fly::MItem { icon: it.icon.0 as HICON, ..fly::MItem::new(it.title) }, A::Jump(jumps.len())));
                jumps.push((it.target, it.args, it.icon)); // keep the icon alive while the menu draws it
            }
        }
    }
    if items.iter().any(|(it, a)| matches!(a, A::Jump(_)) && it.label.chars().count() > 28) {
        fly::widen_next_menu(48);
    }
    if !launch.is_empty() {
        let it = fly::MItem::new(if wins.is_empty() { tr!("topbar.open") } else { tr!("topbar.new_window") });
        items.push((if items.is_empty() { it } else { it.sep() }, A::Open));
        if admin.is_some() {
            items.push((fly::MItem::new(fly::admin_label()), A::Admin));
        }
        if diff_user.is_some() {
            items.push((fly::MItem::new(fly::diff_user_label()), A::DiffUser));
        }
    }
    if has_target || (lnk.is_empty() && !launch.is_empty()) {
        items.push((fly::MItem::new(tr!("topbar.copy_path")), A::CopyPath));
    }
    if pin.is_some() {
        items.push((fly::MItem::new(tr!("topbar.unpin_from_the_bar")), A::Pin));
    } else if !exe.is_empty() && (store.is_some() || !is_app_frame(&exe)) {
        items.push((fly::MItem::new(tr!("topbar.pin_to_the_bar")), A::Pin));
    }
    if let Some(p) = pin.filter(|_| !lnk.is_empty()) {
        let n = PINS.with_borrow(|p| p.len());
        let movable = !crate::arrange::locked(); // locked: the pins stand where they stand
        if p > 0 && movable {
            items.push((fly::MItem::new(if vert() { tr!("topbar.move_up") } else { tr!("topbar.move_left") }), A::Left));
        }
        if p + 1 < n && movable {
            items.push((fly::MItem::new(if vert() { tr!("topbar.move_down") } else { tr!("topbar.move_right") }), A::Right));
        }
    }
    if !launch.is_empty() {
        let s = fly::start_pinned(&launch);
        items.push((fly::MItem::new(if s { tr!("topbar.remove_from_start") } else { tr!("topbar.add_to_start") }), A::Start));
    }
    if !exe.is_empty() && opt(Opt::IndicatorStyle) < 3 {
        items.push((fly::MItem::new(tr!("topbar.mark_colour")), A::Color));
        if mark_colors(|m| m.contains_key(&exe)) {
            items.push((fly::MItem::new(tr!("topbar.default_mark_colour")), A::NoColor));
        }
    }
    if !wins.is_empty() {
        let mut aot = fly::MItem::new(tr!("topbar.always_on_top")).on(always_on_top::all_topmost(&wins));
        if opt(Opt::NoMenuHints) == 0 {
            let hint = i18n::shortcuts::get(i18n::shortcuts::Action::BarAlwaysOnTop).display();
            if !hint.is_empty() { aot = aot.hint(hint); }
        }
        items.push((aot, A::AlwaysOnTop));
        if GetSystemMetrics(SM_CMONITORS) > 1 {
            items.push((fly::MItem::new(tr!("topbar.move_to_the_next_monitor")), A::Monitor));
        }
        let (show_min, show_restore) = group::window_actions(&wins);
        if show_min {
            items.push((fly::MItem::new(tr!("topbar.minimize_all_windows")), A::MinimizeAll));
        }
        if show_restore {
            items.push((fly::MItem::new(tr!("topbar.restore_all_windows")), A::RestoreAll));
        }
        let close = fly::MItem::new(if wins.len() > 1 { tr!("topbar.close_all_windows") } else { tr!("topbar.close_window") }).hint("Alt+F4");
        let close = if opt(Opt::NoKill) == 0 {
            items.push((fly::MItem::new(tr!("topbar.end_process")).danger().sep(), A::Kill));
            close
        } else { close.sep() };
        items.push((close, A::Close));
    }
    let acts: Vec<A> = items.iter().map(|x| x.1).collect();
    let rows: Vec<Option<HWND>> = acts.iter().map(|a| if let A::Win(w) = *a { Some(w) } else { None }).collect();
    let items = items.into_iter().map(|x| x.0).collect();
    let first_pid = wins.first().map_or(0, |&w| { let mut pid = 0; GetWindowThreadProcessId(w, &mut pid); pid });
    let preview_wins = wins.clone();
    thumbs::hide_preview();
    let cx = match on {
        Some((cx, ..)) => cx,
        None => tip_cx(&bar_layout(hwnd), h),
    };
    fly::menu(cx, Some((icon, "", name, sub)), items, move |i| {
        match acts.get(i).copied() {
            Some(A::Win(w)) => {
                here::bring_here(w);
            }
            Some(A::Open) => {
                if let Some(rx) = &manager { open_file_manager(rx, !wins.is_empty()); } else { open(&wide(&launch)); }
            }
            Some(A::Admin) => if let Some(admin) = admin { admin.launch(); },
            Some(A::DiffUser) => if let Some(user) = diff_user { user.launch_as_user(); },
            Some(A::CopyPath) => {
                // Load the case-preserving path only on demand. Never substitute a pin's running host.
                let copy_target = if !lnk.is_empty() { lnk_path(&wide(&lnk)) }
                    else if manager.is_some() { launch }
                    else { wins.first().map(|&w| exe_raw(w)).unwrap_or_default() };
                if copy_target.is_empty() { return; }
                // another app may hold the clipboard for a moment: retry briefly instead of failing silently
                for _ in 0..5 {
                    if hist::set_text(hwnd, &copy_target) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
            Some(A::Pin) => {
                // by path, not by the index seen when the menu opened: PINS may have changed meanwhile
                match PINS.with_borrow(|p| p.iter().position(|x| !lnk.is_empty() && wstr_of(&x.lnk) == lnk)) {
                    Some(p) => unpin(p),
                    None if lnk.is_empty() && relaunch.is_some() => relaunch.iter().for_each(|r| pin_relaunch(r)),
                    None if lnk.is_empty() && manager.is_some() => pin_exe(&launch, ""),
                    None if lnk.is_empty() && store.is_some() => pin_store_app(store.as_deref().unwrap_or_default()),
                    None if lnk.is_empty() => pin_window(first_pid, &exe),
                    None => {}
                }
                refresh_buttons(); // the buttons hold indices into PINS: a stale one would index past the end on the next paint
            }
            Some(a @ (A::Left | A::Right)) => {
                // by path again; the new order is saved and load_pins takes it
                if let Some(p) = PINS.with_borrow(|p| p.iter().position(|x| wstr_of(&x.lnk) == lnk)) {
                    let to = if matches!(a, A::Left) { p.wrapping_sub(1) } else { p + 1 };
                    if PINS.with_borrow_mut(|v| (to < v.len()).then(|| v.swap(p, to))).is_some() {
                        let pins: Vec<DragButton> = PINS.with_borrow(|v| v.iter().map(|p| DragButton::Pin(p.lnk.clone())).collect());
                        BUTTON_ORDER.with_borrow_mut(|order| {
                            let mut pins = pins.into_iter();
                            for entry in order.iter_mut() { if matches!(entry, DragButton::Pin(_)) { if let Some(pin) = pins.next() { *entry = pin; } } }
                        });
                        save_pin_order();
                        refresh_buttons();
                    }
                }
            }
            Some(A::Start) => fly::start_toggle(&launch),
            Some(A::Monitor) => wins.iter().for_each(|&w| next_monitor(w)),
            Some(A::AlwaysOnTop) => always_on_top::set_windows(&wins, !always_on_top::all_topmost(&wins)),
            Some(A::MinimizeAll) => group::minimize_all(&wins),
            Some(A::RestoreAll) => group::restore_all(&wins),
            Some(A::Color) => if let Some(c) = settings::ask_color(hwnd, mark_colors(|m| m.get(&exe).copied()).unwrap_or(pal().accent)) { set_mark_color(&exe, Some(c)) },
            Some(A::NoColor) => set_mark_color(&exe, None),
            Some(A::Jump(j)) => {
                if let Some((target, args, _)) = jumps.get(j) {
                    AllowSetForegroundWindow(u32::MAX); // ASFW_ANY: the window it opens may come to the front
                    if args.trim().is_empty() {
                        open(&wide(target));
                    } else {
                        winrust_common::launch::executable_cmdline(std::path::Path::new(target), args);
                    }
                }
            }
            Some(A::Caption) => {}
            Some(A::Close) => wins.iter().for_each(|&w| close_window(w)),
            Some(A::Kill) => end_app_later(&wins),
            None => {}
        }
        InvalidateRect(BAR.load(Relaxed) as HWND, null(), 0);
        second::invalidate(); // another monitor's bar shows the same pins and marks
    });
    if let Some((cx, bar, top)) = on {
        fly::move_menu(cx, bar, top);
    }
    // the × on a window's row closes just that one: a window gone black hides its own close box (#401)
    fly::menu_closer(move |i| {
        if let Some(&Some(w)) = rows.get(i) {
            close_window(w);
        }
    });
    // the window preview header belongs to the primary bar: another monitor's bar has no previews
    if on.is_none() && !preview_wins.is_empty() {
        fly::menu_header(move || {
            // look up by window handle rather than the old index: BTNS may have shifted while the menu was open (#713)
            let btn = BTNS.with_borrow(|b| b.iter().enumerate().skip(1).find(|(_, x)| preview_wins.iter().any(|w| x.wins.contains(w))).map(|(i, _)| i as i32));
            if let Some(btn) = btn {
                let bar = BAR.load(Relaxed) as HWND;
                unsafe { thumbs::show_preview_pinned(btn, tip_cx(&bar_layout(bar), btn)) };
            }
        });
    }
}


mod drag_hook;
mod group;
mod monitor;

pub(crate) use drag_hook::drag_watch;
pub(crate) use monitor::send_to;
use monitor::next_monitor;
#[cfg(test)]
pub(crate) use monitor::{same_spot, next_spot};
