//! Independent per-component transparency toggles and smoothly revealed opacity pickers.
use crate::{APP, Op, PERSONAL_PAGE, Row, clamp_scroll, frame, fx, note, rows::hinted, stale};
use std::ptr::null;
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::InvalidateRect};
use winrust_common::style::{
    self as st,
    transparency::{self as tr_cfg, Part, TransparencyCfg},
};

const REVEAL_BASE: u32 = 201;

const fn reveal_key(part: Part) -> u32 {
    match part {
        Part::Taskbar => REVEAL_BASE,
        Part::Popups => REVEAL_BASE + 1,
        Part::Notifications => REVEAL_BASE + 2,
        Part::Settings => REVEAL_BASE + 3,
    }
}

fn part_from_key(key: u32) -> Option<Part> {
    match key {
        k if k == REVEAL_BASE => Some(Part::Taskbar),
        k if k == REVEAL_BASE + 1 => Some(Part::Popups),
        k if k == REVEAL_BASE + 2 => Some(Part::Notifications),
        k if k == REVEAL_BASE + 3 => Some(Part::Settings),
        _ => None,
    }
}

fn is_enabled(part: Part) -> bool {
    tr_cfg::config().effective_enabled(
        part,
        st::bar_opacity(),
        st::atmos::current().is_some(),
        st::atmos::config().transparency,
        st::resolved_bar().bar_surface == st::BarSurfaceKind::LiquidGlass,
    )
}

fn current_opacity(part: Part) -> u8 {
    tr_cfg::config().effective_opacity(
        part,
        st::bar_opacity(),
        st::atmos::current().is_some(),
        st::atmos::config().transparency,
        st::resolved_bar().bar_surface == st::BarSurfaceKind::LiquidGlass,
    )
}

fn taskbar_on() -> Option<bool> { Some(is_enabled(Part::Taskbar)) }
fn popups_on() -> Option<bool> { Some(is_enabled(Part::Popups)) }
fn notifications_on() -> Option<bool> { Some(is_enabled(Part::Notifications)) }
fn settings_on() -> Option<bool> { Some(is_enabled(Part::Settings)) }

fn taskbar_opacity_text() -> String { format!("{} %", current_opacity(Part::Taskbar)) }
fn popups_opacity_text() -> String { format!("{} %", current_opacity(Part::Popups)) }
fn notifications_opacity_text() -> String { format!("{} %", current_opacity(Part::Notifications)) }
fn settings_opacity_text() -> String { format!("{} %", current_opacity(Part::Settings)) }

pub(crate) fn rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.transparency").into()),
        hinted(
            Row::Switch(tr!("rust_settings.taskbar_transparency").into(), taskbar_on, Op::TransparencyToggle(Part::Taskbar)),
            tr!("rust_settings.taskbar_transparency_hint"),
        ),
        Row::Reveal(
            reveal_key(Part::Taskbar),
            is_enabled(Part::Taskbar),
            Box::new(Row::Cycle(tr!("rust_settings.taskbar_opacity").into(), taskbar_opacity_text, Op::TransparencyOpacity(Part::Taskbar))),
        ),
        hinted(
            Row::Switch(tr!("rust_settings.popups_transparency").into(), popups_on, Op::TransparencyToggle(Part::Popups)),
            tr!("rust_settings.popups_transparency_hint"),
        ),
        Row::Reveal(
            reveal_key(Part::Popups),
            is_enabled(Part::Popups),
            Box::new(Row::Cycle(tr!("rust_settings.popups_opacity").into(), popups_opacity_text, Op::TransparencyOpacity(Part::Popups))),
        ),
        hinted(
            Row::Switch(tr!("rust_settings.notifications_transparency").into(), notifications_on, Op::TransparencyToggle(Part::Notifications)),
            tr!("rust_settings.notifications_transparency_hint"),
        ),
        Row::Reveal(
            reveal_key(Part::Notifications),
            is_enabled(Part::Notifications),
            Box::new(Row::Cycle(tr!("rust_settings.notifications_opacity").into(), notifications_opacity_text, Op::TransparencyOpacity(Part::Notifications))),
        ),
        hinted(
            Row::Switch(tr!("rust_settings.settings_transparency").into(), settings_on, Op::TransparencyToggle(Part::Settings)),
            tr!("rust_settings.settings_transparency_hint"),
        ),
        Row::Reveal(
            reveal_key(Part::Settings),
            is_enabled(Part::Settings),
            Box::new(Row::Cycle(tr!("rust_settings.settings_opacity").into(), settings_opacity_text, Op::TransparencyOpacity(Part::Settings))),
        ),
    ]
}

pub(crate) fn choices(part: Part) -> (Vec<String>, Option<usize>) {
    let list = part.opacities();
    let labels = list.iter().map(|v| format!("{v} %")).collect();
    let cur = part.nearest_choice(current_opacity(part));
    (labels, Some(cur))
}

fn apply_toggle(mut cfg: TransparencyCfg, part: Part, legacy_bar_opacity: u8, themed: bool, atmos_transparency: u8, is_mac: bool) -> TransparencyCfg {
    let was_on = cfg.effective_enabled(part, legacy_bar_opacity, themed, atmos_transparency, is_mac);
    let seed_opacity = if cfg.part(part).custom {
        cfg.part(part).opacity
    } else {
        cfg.effective_opacity(part, legacy_bar_opacity, themed, atmos_transparency, is_mac)
    };
    let s = cfg.part_mut(part);
    s.custom = true;
    s.enabled = !was_on;
    s.opacity = if seed_opacity >= 100 { part.default_opacity() } else { seed_opacity.clamp(part.min_opacity(), 99) };
    cfg
}

fn apply_opacity(mut cfg: TransparencyCfg, part: Part, index: usize) -> Option<TransparencyCfg> {
    let &val = part.opacities().get(index)?;
    let s = cfg.part_mut(part);
    s.custom = true;
    s.enabled = true;
    s.opacity = val;
    Some(cfg)
}

pub(crate) unsafe fn toggle(hwnd: HWND, part: Part) {
    let next = apply_toggle(
        tr_cfg::config(),
        part,
        st::bar_opacity(),
        st::atmos::current().is_some(),
        st::atmos::config().transparency,
        st::resolved_bar().bar_surface == st::BarSurfaceKind::LiquidGlass,
    );
    if tr_cfg::set_config(next).is_err() {
        note(tr!("rust_settings.could_not_save_transparency_settings").into());
        return;
    }
    sync();
    if part == Part::Settings {
        unsafe { frame(hwnd) };
    }
    stale();
    unsafe {
        clamp_scroll(hwnd, 0);
        InvalidateRect(hwnd, null(), 0);
    }
}

pub(crate) unsafe fn choose(hwnd: HWND, part: Part, index: usize) {
    let Some(next) = apply_opacity(tr_cfg::config(), part, index) else { return };
    if tr_cfg::set_config(next).is_err() {
        note(tr!("rust_settings.could_not_save_transparency_settings").into());
        return;
    }
    sync();
    if part == Part::Settings {
        unsafe { frame(hwnd) };
    }
    stale();
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// Updates the `Row::Reveal` visibility targets on Personalization so opacity rows expand and collapse smoothly.
pub(crate) fn sync() -> bool {
    let states = [
        is_enabled(Part::Taskbar),
        is_enabled(Part::Popups),
        is_enabled(Part::Notifications),
        is_enabled(Part::Settings),
    ];
    APP.with_borrow_mut(|a| {
        let Some(page) = a.pages.get_mut(PERSONAL_PAGE) else { return false };
        let on_personal = !a.home && a.page == PERSONAL_PAGE;
        // Seed any unseen reveal keys at their current shown state before flipping so the first toggle animates.
        if on_personal {
            fx::FX.with_borrow_mut(|f| f.sync_reveals(&page.rows));
        }
        let mut changed = false;
        for row in &mut page.rows {
            if let Row::Reveal(key, shown, _) = row
                && let Some(part) = part_from_key(*key)
            {
                let next = states[match part {
                    Part::Taskbar => 0,
                    Part::Popups => 1,
                    Part::Notifications => 2,
                    Part::Settings => 3,
                }];
                if *shown != next {
                    *shown = next;
                    changed = true;
                }
            }
        }
        if on_personal {
            fx::FX.with_borrow_mut(|f| f.sync_reveals(&page.rows));
        }
        changed && on_personal
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_only_modifies_target_part_and_preserves_custom_opacity() {
        let base = TransparencyCfg::default();
        let on = apply_toggle(base, Part::Notifications, 100, false, 0, false);
        assert!(on.notifications.custom && on.notifications.enabled);
        assert_eq!(on.notifications.opacity, Part::Notifications.default_opacity());
        assert!(!on.taskbar.custom && !on.popups.custom && !on.settings.custom);

        let picked = apply_opacity(on, Part::Notifications, 4).unwrap();
        assert_eq!(picked.notifications.opacity, Part::Notifications.opacities()[4]);

        let off = apply_toggle(picked, Part::Notifications, 100, false, 0, false);
        assert!(off.notifications.custom && !off.notifications.enabled);
        assert_eq!(off.notifications.opacity, picked.notifications.opacity);

        let back_on = apply_toggle(off, Part::Notifications, 100, false, 0, false);
        assert!(back_on.notifications.enabled);
        assert_eq!(back_on.notifications.opacity, picked.notifications.opacity);
    }

    #[test]
    fn rows_pair_each_switch_with_a_unique_reveal_opacity_row() {
        let list = rows();
        assert!(matches!(list.first(), Some(Row::Header(_))));
        let reveal_keys: Vec<u32> = list
            .iter()
            .filter_map(|r| match r {
                Row::Reveal(k, _, _) => Some(*k),
                _ => None,
            })
            .collect();
        assert_eq!(reveal_keys, vec![REVEAL_BASE, REVEAL_BASE + 1, REVEAL_BASE + 2, REVEAL_BASE + 3]);
    }
}
