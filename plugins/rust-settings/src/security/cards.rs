//! Security home grid: card definitions, responsive layout, hit-testing, and clicks.

use super::defender::{def_snapshot, open_uri, read_defender};
use super::history::{History, State, read_threats};
use super::ops::hvci_needs_restart;
use super::status::{
    fw_domain, fw_private, fw_public, health_code, hvci_on, hvci_running, smartscreen_on,
};
use super::*;

// ---------- "Security at a glance" card grid ----------

pub(super) fn recent_detections_text(n: usize) -> String {
    match n {
        0 => tr!("rust_settings.no_recent_detections").to_string(),
        1 => tr!("rust_settings.k_1_recent_detection").to_string(),
        n => trf!("rust_settings.recent_detections", n),
    }
}

/// Something may have changed: the next paint reads the cards again.
pub(crate) fn stale() {
    CARDS.set(None);
}

/// Reads the cards again: whether they are still what was painted.
pub(crate) fn cards_hold() -> bool {
    CARDS.with_borrow(Clone::clone).is_some_and(|old| *old == cards())
}

pub(super) fn shown_cards() -> Rc<Vec<CardInfo>> {
    if let Some(c) = CARDS.with_borrow(Clone::clone) {
        return c;
    }
    let c = Rc::new(cards());
    CARDS.set(Some(c.clone()));
    c
}

/// No card asks for attention; None until Defender has answered.
pub(crate) fn all_good() -> Option<bool> {
    let list = cards();
    def_snapshot()?;
    Some(!list.iter().any(|c| c.badge == Badge::Warn))
}

pub(super) fn cards() -> Vec<CardInfo> {
    if def_snapshot().is_none() {
        read_defender();
    }
    if THREATS.lock().unwrap().is_none() {
        read_threats();
    }
    let def = def_snapshot().unwrap_or_default();
    // Windows' own verdict counts another antivirus too: Defender's real-time protection is off next to it
    let av_ok = health_code(4).map_or(def.realtime.unwrap_or(true), |c| c == 0);
    let fw_all = [fw_domain(), fw_private(), fw_public()];
    let fw_ok = health_code(1).is_none_or(|c| c == 0) && fw_all.iter().all(|x| *x != Some(false));
    let ss_on = smartscreen_on() != Some(false);
    let pua_enabled = pua_on();
    let edge_on = edge_smartscreen_on() != Some(false);
    let app_ok = ss_on && edge_on && pua_enabled != Some(false);
    let app_sub = if !ss_on {
        tr!("rust_settings.smartscreen_for_apps_is_off")
    } else if !edge_on {
        tr!("rust_settings.smartscreen_for_microsoft_edge_is_off")
    } else if pua_enabled == Some(false) {
        tr!("rust_settings.potentially_unwanted_app_blocking_is_off")
    } else {
        tr!("rust_settings.no_action_needed")
    };
    let hvci_restart = hvci_needs_restart(hvci_on(), hvci_running());
    let sec_boot = sys::dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled") == Some(1);
    let dev_badge = if hvci_restart || hvci_on() == Some(false) { Badge::Warn } else if sec_boot { Badge::Ok } else { Badge::None };
    let dev_sub = if hvci_restart {
        tr!("rust_settings.restart_required_for_memory_integrity")
    } else {
        tr!("rust_settings.view_status_and_hardware_security")
    };
    let threats = THREATS.lock().unwrap();
    let (hist_badge, hist_sub) = match threats.as_ref() {
        Some(History::List(list)) if list.iter().any(|t| t.state == State::Active) => (Badge::Warn, tr!("rust_settings.action_needed").to_string()),
        Some(History::List(list)) => (Badge::Ok, recent_detections_text(list.len())),
        Some(History::Unavailable) | None => (Badge::None, tr!("rust_settings.view_latest_protection_actions").to_string()),
    };
    let ok_sub = tr!("rust_settings.no_action_needed");
    vec![
        CardInfo {
            title: tr!("rust_settings.virus_threat_protection").into(),
            sub: if av_ok { ok_sub } else { tr!("rust_settings.action_needed") }.into(),
            badge: if av_ok { Badge::Ok } else { Badge::Warn },
            target: CardTarget::View(SecView::Threats),
        },
        CardInfo {
            title: tr!("rust_settings.account_protection").into(),
            sub: tr!("rust_settings.manage_sign_in_and_account_security").into(),
            badge: Badge::None,
            target: CardTarget::Uri("windowsdefender://account/"),
        },
        CardInfo {
            title: tr!("rust_settings.firewall_network_protection").into(),
            sub: if fw_ok { ok_sub } else { tr!("rust_settings.one_or_more_profiles_are_off") }.into(),
            badge: if fw_ok { Badge::Ok } else { Badge::Warn },
            target: CardTarget::View(SecView::Firewall),
        },
        CardInfo {
            title: tr!("rust_settings.app_browser_control").into(),
            sub: app_sub.into(),
            badge: if app_ok { Badge::Ok } else { Badge::Warn },
            target: CardTarget::View(SecView::AppBrowser),
        },
        CardInfo {
            title: tr!("rust_settings.device_security").into(),
            sub: dev_sub.into(),
            badge: dev_badge,
            target: CardTarget::View(SecView::Device),
        },
        CardInfo {
            title: tr!("rust_settings.device_performance_health").into(),
            sub: tr!("rust_settings.check_device_health_and_updates").into(),
            badge: Badge::None,
            target: CardTarget::Uri("windowsdefender://perfhealth/"),
        },
        CardInfo {
            title: tr!("rust_settings.family_options").into(),
            sub: tr!("rust_settings.manage_how_your_family_uses_devices").into(),
            badge: Badge::None,
            target: CardTarget::Uri("windowsdefender://family/"),
        },
        CardInfo {
            title: tr!("rust_settings.protection_history").into(),
            sub: hist_sub,
            badge: hist_badge,
            target: CardTarget::View(SecView::History),
        },
    ]
}

pub(super) const CARD_TOP: i32 = HEAD + 20;
pub(super) const CARD_H: i32 = 176;
pub(super) const CARD_GAP: i32 = 14;

pub(super) fn grid_cols(area_logical: i32) -> usize {
    match area_logical {
        ..460 => 2,
        460..820 => 3,
        _ => 4,
    }
}

pub(crate) fn card_count() -> usize {
    shown_cards().len()
}

/// Card `idx` for a view scrolled by `scroll` (device px).
pub(crate) fn card_rect(idx: usize, cw: i32, dpi: i32, scroll: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (start_x, end) = col(cw, dpi);
    let area_w = end - start_x;
    let cols = grid_cols(area_w * 96 / dpi.max(1));
    let gap = p(CARD_GAP);
    let card_w = (area_w - gap * (cols as i32 - 1)) / cols as i32;
    let card_h = p(CARD_H);
    let top0 = p(CARD_TOP) - scroll;
    let (c, row) = ((idx % cols) as i32, (idx / cols) as i32);
    let left = start_x + c * (card_w + gap);
    let top = top0 + row * (card_h + gap);
    RECT { left, top, right: left + card_w, bottom: top + card_h }
}

pub(crate) fn home_max_scroll(cw: i32, ch: i32, dpi: i32) -> i32 {
    let ch_l = ch * 96 / dpi.max(1);
    let (l, r) = col(cw, dpi);
    let cols = grid_cols((r - l) * 96 / dpi.max(1));
    let rows_n = 8usize.div_ceil(cols) as i32;
    let content_h = CARD_TOP + rows_n * CARD_H + (rows_n - 1) * CARD_GAP + 28;
    (content_h - ch_l).max(0)
}

pub(crate) fn card_at(cw: i32, dpi: i32, scroll: i32, x: i32, y: i32) -> Option<usize> {
    if y < HEAD * dpi / 96 {
        return None;
    }
    (0..8).find(|&i| {
        let r = card_rect(i, cw, dpi, scroll * dpi / 96);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    })
}

pub(crate) fn click_card(hwnd: HWND, idx: usize) -> bool {
    let list = shown_cards();
    let Some(c) = list.get(idx) else { return false };
    match c.target {
        CardTarget::View(v) => {
            VIEW.set(v);
            true
        }
        CardTarget::Uri(uri) => {
            open_uri(hwnd, uri);
            false
        }
    }
}
