//! Secondary bar and extra panel fullscreen/auto-hide visibility reconciliation and standing bounds.

use super::*;
use super::monitors::{per_monitor, real_bar, real_bar_extra};

thread_local! {
    static KEPT: RefCell<HashMap<isize, crate::fullscreen::AutoHideState>> = RefCell::new(HashMap::new()); // per-bar auto-hide countdown state
    static DEMOTED: RefCell<std::collections::HashSet<isize>> = RefCell::new(std::collections::HashSet::new()); // secondary bars dropped behind fullscreen
}

/// Whether secondary bar `bar` is currently Z-order demoted behind a borderless fullscreen window.
pub(super) fn is_demoted(bar: HWND) -> bool {
    DEMOTED.with_borrow(|d| d.contains(&(bar as isize)))
}

/// Drops per-bar auto-hide and demotion tracking when a secondary bar window is destroyed.
pub(super) fn forget_bar(bar: HWND) {
    let key = bar as isize;
    KEPT.with_borrow_mut(|k| k.remove(&key));
    DEMOTED.with_borrow_mut(|d| d.remove(&key));
}

/// Cached auto-hide mode effective on the secondary bar of monitor `m` (respects per-display Oxid overrides).
pub(crate) unsafe fn own_autohide_mode(m: [i32; 4]) -> i18n::style::AutoHide {
    own::lend(own::id_of(m), |_, _| i18n::style::autohide_mode())
}

/// Resting on-screen rectangle of secondary bar or extra panel `w` when standing visible, or `None` when hidden/demoted/hiding.
pub(crate) unsafe fn standing_rect(w: HWND) -> Option<RECT> {
    if floats(w) {
        if !dock_anim::target_visible(w) {
            return None;
        }
        return Some(rect(dock::stands(w)));
    }
    if IsWindowVisible(w) == 0 || is_demoted(w) || GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0 {
        return None;
    }
    let mut r: RECT = zeroed();
    (GetWindowRect(w, &mut r) != 0).then_some(r)
}

/// Resets a secondary bar's auto-hide countdown when a popup/preview opens or closes on it.
pub(crate) unsafe fn keep_bar_awake(bar: HWND) {
    if bar.is_null() { return; }
    let now = crate::now_ms();
    KEPT.with_borrow_mut(|k| k.entry(bar as isize).or_default().keep_awake(now));
}

/// Hidden under a fullscreen window of its monitor, and with auto-hide once the pointer and popups have been gone for the hide delay.
pub(crate) unsafe fn update(main: HWND) {
    let list = bars();
    if list.is_empty() { return; }
    per_monitor(|| {
        let covered = fullscreen_monitors(main);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let main_edge = current_edge();
        let active_extra = crate::panels::active(main_edge);
        let delay = crate::fullscreen::hide_delay();
        let now = crate::now_ms();
        let capture = crate::fullscreen::capture_overlay_active();
        for (w, m) in list {
            let shown = IsWindowVisible(w) != 0;
            let extra = extra_of(w);
            let edge = extra.map_or(main_edge, |p| p.edge);
            let (dock, floats) = (use_dock(w), floats(w));
            let b = if floats { dock::stands(w) } else if let Some(p) = extra { real_bar_extra(m, p, main_edge, &active_extra) } else { real_bar(m) };
            let hmon = MonitorFromPoint(POINT { x: (m[0] + m[2]) / 2, y: (m[1] + m[3]) / 2 }, MONITOR_DEFAULTTONEAREST);
            let edge_px = { let (mut dx, mut dy) = (96u32, 96u32); GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy); let s = SCALE.replace(dx as f32 / 96.0); let px = crate::edge::edge_px(); SCALE.set(s); px };
            let over = !capture && if dock { dock::over(m, b, (pt.x, pt.y), shown) || crate::shelf::under_at(w as isize, m, pt) } else { workarea::over_edge(m, if floats { pill::reach(m, b) } else { b }, (pt.x, pt.y), shown, edge, edge_px) };
            let id = crate::mon_id(hmon);
            let hide_mode = if extra.is_some() { i18n::style::autohide_mode() } else { own::lend(id, |_, _| i18n::style::autohide_mode()) };
            let hides = match hide_mode {
                i18n::style::AutoHide::Always => true,
                i18n::style::AutoHide::Smart => front_covers(w, b),
                i18n::style::AutoHide::Off => floats && pill::covered(w, b),
            };
            dock::watch(w, floats && hides);
            let keep = crate::fullscreen::KeepOpen {
                attention: attention_on_bar(if extra.is_none() && opt(Opt::OwnMonitor) != 0 { id } else { 0 }),
                pointer_over_bar: over,
                pointer_over_popup: crate::fullscreen::pointer_over_secondary_popup(w, hmon, pt),
                flyout_open: fly::open_on(hmon),
                tray_overflow_open: crate::popups::tray_flyout_on_bar(w),
                tray_menu_open: shown && crate::fullscreen::classic_menu_on(hmon),
                preview_open: crate::thumbs::preview_open_on_bar(w),
                ..Default::default()
            };
            let key = w as isize;
            let was_demoted = !floats && DEMOTED.with_borrow(|d| d.contains(&key));
            let eff_shown = shown && !was_demoted;
            let revealed = crate::fullscreen::bar_revealed();
            let fs = covered.contains(&m) && !revealed;
            let show = !fs && KEPT.with_borrow_mut(|k| k.entry(key).or_default().should_show_secondary(!hides || keep.any() || revealed, eff_shown, now, delay));
            if floats {
                dock_anim::set_target(w, m, show, fs);
            } else {
                let excl = fs && crate::fullscreen::is_exclusive_fs();
                let act = crate::fullscreen::reconcile_monitor(crate::fullscreen::MonitorSnapshot {
                    covered: fs,
                    revealed,
                    autohide_wants_hide: !fs && !show,
                    exclusive_d3d: excl,
                    bar_visible: eff_shown,
                    bar_at_pos: eff_shown,
                    bar_p: if eff_shown { 1.0 } else { 0.0 },
                    sliding: false,
                });
                let demoting = act.method == crate::fullscreen::HideMethod::DemoteZOrder;
                let promoted_while_demoted = demoting && was_demoted && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
                if show != eff_shown || was_demoted != demoting || promoted_while_demoted {
                    crate::fullscreen::apply_hide_method(w, act.method);
                    DEMOTED.with_borrow_mut(|d| if demoting { d.insert(key); } else { d.remove(&key); });
                }
            }
        }
    });
}
