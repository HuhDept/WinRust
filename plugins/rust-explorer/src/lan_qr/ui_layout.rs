//! Pure geometry, DPI scaling, state model, and hit-testing for the LAN QR popup window.
use std::sync::Arc;
use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};
use super::session::ShareSession;

pub(super) const MIN_W_DIP: i32 = 276;
pub(super) const MIN_H_DIP: i32 = 380;
pub(super) const DEF_W_DIP: i32 = 348;
pub(super) const DEF_H_DIP: i32 = 472;

#[derive(Clone, Debug)]
pub struct NicEndpoint {
    pub label: String,
    pub url: String,
    pub qr_size: usize,
    pub qr_bits: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct SharePayload {
    pub badge: String,
    pub title: String,
    pub summary: String,
    pub nics: Vec<NicEndpoint>,
}

#[derive(Clone, Debug)]
pub struct PendingSummary {
    pub count: usize,
    pub headline: String,
    pub total_size: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Btn { None, Min, Close, Nic, Copy, Open, Accept, Reject }

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub min_btn: RECT,
    pub close_btn: RECT,
    pub badge: RECT,
    pub title: RECT,
    pub summary: RECT,
    pub qr_card: RECT,
    pub pending_card: Option<RECT>,
    pub pending_text: RECT,
    pub accept_btn: RECT,
    pub reject_btn: RECT,
    pub nic_pill: RECT,
    pub url_row: RECT,
    pub copy_btn: RECT,
    pub open_btn: RECT,
}

pub(super) fn sc_dpi(v: i32, dpi: u32) -> i32 { ((v as f32) * (dpi as f32 / 96.0)).round() as i32 }
pub(super) fn inside(r: RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

/// Centers the default popup inside `area` while clamping size and top-left so the header stays on-screen.
pub(super) fn centered_clamped_rect(area: RECT, dpi: u32) -> (i32, i32, i32, i32) {
    let area_w = (area.right - area.left).max(1);
    let area_h = (area.bottom - area.top).max(1);
    let w = sc_dpi(DEF_W_DIP, dpi).min(area_w);
    let h = sc_dpi(DEF_H_DIP, dpi).min(area_h);
    let x = (area.left + (area_w - w) / 2).clamp(area.left, (area.right - w).max(area.left));
    let y = (area.top + (area_h - h) / 2).clamp(area.top, (area.bottom - h).max(area.top));
    (x, y, w, h)
}

pub(super) fn compute_layout(w: i32, h: i32, dpi: u32, has_pending: bool) -> Layout {
    let s = |v: i32| sc_dpi(v, dpi);
    let pad = s(18);
    let (btn_w, btn_h, btn_gap, top_pad) = (s(30), s(26), s(6), s(12));
    let close_btn = RECT { left: w - top_pad - btn_w, top: top_pad, right: w - top_pad, bottom: top_pad + btn_h };
    let min_btn = RECT { left: close_btn.left - btn_gap - btn_w, top: top_pad, right: close_btn.left - btn_gap, bottom: top_pad + btn_h };

    let badge_h = s(22);
    let badge_w = (min_btn.left - pad - s(8)).max(s(80));
    let badge = RECT { left: pad, top: s(14), right: pad + badge_w, bottom: s(14) + badge_h };
    let title = RECT { left: pad, top: badge.bottom + s(9), right: w - pad, bottom: badge.bottom + s(32) };
    let summary = RECT { left: pad, top: title.bottom + s(2), right: w - pad, bottom: title.bottom + s(20) };

    let (act_h, act_gap, bottom_pad) = (s(34), s(8), s(16));
    let act_top = (h - bottom_pad - act_h).max(summary.bottom + s(70));
    let half_w = ((w - pad * 2 - act_gap) / 2).max(s(60));
    let copy_btn = RECT { left: pad, top: act_top, right: pad + half_w, bottom: act_top + act_h };
    let open_btn = RECT { left: copy_btn.right + act_gap, top: act_top, right: w - pad, bottom: act_top + act_h };

    let url_h = s(19);
    let url_row = RECT { left: pad, top: act_top - s(9) - url_h, right: w - pad, bottom: act_top - s(9) };

    let nic_h = s(26);
    let nic_pill = RECT { left: pad, top: url_row.top - s(6) - nic_h, right: w - pad, bottom: url_row.top - s(6) };

    let (pending_card, pending_text, accept_btn, reject_btn, qr_limit_bot) = if has_pending {
        let ph = s(64);
        let pc = RECT { left: pad, top: nic_pill.top - s(10) - ph, right: w - pad, bottom: nic_pill.top - s(10) };
        let pt = RECT { left: pc.left + s(10), top: pc.top + s(6), right: pc.right - s(10), bottom: pc.top + s(26) };
        let bh = s(26);
        let by = pc.bottom - s(8) - bh;
        let inner_w = (pc.right - pc.left - s(26)).max(s(120));
        let rej_w = ((inner_w * 2) / 5).clamp(s(76), s(112)).min(inner_w / 2);
        let acc_r = RECT { left: pc.left + s(10), top: by, right: pc.right - s(10) - rej_w - s(6), bottom: by + bh };
        let rej_r = RECT { left: acc_r.right + s(6), top: by, right: pc.right - s(10), bottom: by + bh };
        (Some(pc), pt, acc_r, rej_r, pc.top - s(10))
    } else {
        let z = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        (None, z, z, z, nic_pill.top - s(12))
    };

    let qr_top = summary.bottom + s(10);
    let qr_bot = qr_limit_bot.max(qr_top + s(76));
    let avail_w = (w - pad * 2).max(s(76));
    let avail_h = (qr_bot - qr_top).max(s(76));
    let side = avail_w.min(avail_h);
    let qr_left = (w - side) / 2;
    let qr_y = qr_top + (avail_h - side) / 2;
    let qr_card = RECT { left: qr_left, top: qr_y, right: qr_left + side, bottom: qr_y + side };

    Layout { min_btn, close_btn, badge, title, summary, qr_card, pending_card, pending_text, accept_btn, reject_btn, nic_pill, url_row, copy_btn, open_btn }
}

pub(super) fn hit_resize(x: i32, y: i32, w: i32, h: i32, dpi: u32) -> Option<isize> {
    let (e, c) = (sc_dpi(7, dpi), sc_dpi(14, dpi));
    let (left, right, top, bottom) = (x < e, x >= w - e, y < e, y >= h - e);
    if (x < c && y < c) || (left && top) { return Some(HTTOPLEFT as isize); }
    if (x >= w - c && y < c) || (right && top) { return Some(HTTOPRIGHT as isize); }
    if (x < c && y >= h - c) || (left && bottom) { return Some(HTBOTTOMLEFT as isize); }
    if (x >= w - c && y >= h - c) || (right && bottom) { return Some(HTBOTTOMRIGHT as isize); }
    if left { return Some(HTLEFT as isize); }
    if right { return Some(HTRIGHT as isize); }
    if top { return Some(HTTOP as isize); }
    if bottom { return Some(HTBOTTOM as isize); }
    None
}

pub(super) struct QrState {
    pub payload: SharePayload,
    pub session: Arc<ShareSession>,
    pub pending: Option<PendingSummary>,
    pub toast: Option<String>,
    pub saving: bool,
    pub nic_idx: usize,
    pub dpi: u32,
    pub w: i32,
    pub h: i32,
    pub hot: Btn,
    pub pressed: Btn,
    pub tracking: bool,
}

impl QrState {
    pub(super) fn current_nic(&self) -> Option<&NicEndpoint> {
        self.payload.nics.get(self.nic_idx).or_else(|| self.payload.nics.first())
    }
    pub(super) fn layout(&self) -> Layout {
        compute_layout(self.w, self.h, self.dpi, self.pending.is_some())
    }
    pub(super) fn hit_btn(&self, x: i32, y: i32) -> Btn {
        let l = self.layout();
        if inside(l.close_btn, x, y) { return Btn::Close; }
        if inside(l.min_btn, x, y) { return Btn::Min; }
        if l.pending_card.is_some() && !self.saving {
            if inside(l.accept_btn, x, y) { return Btn::Accept; }
            if inside(l.reject_btn, x, y) { return Btn::Reject; }
        }
        if inside(l.copy_btn, x, y) { return Btn::Copy; }
        if inside(l.open_btn, x, y) { return Btn::Open; }
        if self.payload.nics.len() > 1 && inside(l.nic_pill, x, y) { return Btn::Nic; }
        Btn::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_stays_ordered_with_and_without_pending_banner() {
        for pending in [false, true] {
            for (w, h, dpi) in [(276, 380, 96), (348, 472, 96), (520, 680, 144)] {
                let l = compute_layout(w, h, dpi, pending);
                assert!(l.min_btn.right < l.close_btn.left);
                assert!(l.badge.right < l.min_btn.left);
                assert_eq!(l.qr_card.right - l.qr_card.left, l.qr_card.bottom - l.qr_card.top);
                assert!(l.qr_card.top >= l.summary.bottom);
                if let Some(pc) = l.pending_card {
                    assert!(l.qr_card.bottom <= pc.top);
                    assert!(pc.bottom <= l.nic_pill.top);
                    assert!(l.accept_btn.right < l.reject_btn.left);
                } else {
                    assert!(l.qr_card.bottom <= l.nic_pill.top);
                }
                assert!(l.copy_btn.right < l.open_btn.left);
            }
        }
    }

    #[test]
    fn centered_clamped_rect_keeps_popup_on_screen_on_compact_high_dpi_displays() {
        for (area, dpi) in [
            (RECT { left: 0, top: 0, right: 1280, bottom: 680 }, 144),
            (RECT { left: 0, top: 0, right: 1366, bottom: 728 }, 168),
            (RECT { left: 1920, top: 40, right: 3200, bottom: 720 }, 168),
        ] {
            let (x, y, w, h) = centered_clamped_rect(area, dpi);
            assert!(x >= area.left && y >= area.top);
            assert!(x + w <= area.right && y + h <= area.bottom);
        }
    }

    #[test]
    fn resize_hit_test_detects_all_edges_and_corners() {
        assert_eq!(hit_resize(2, 2, 348, 472, 96), Some(HTTOPLEFT as isize));
        assert_eq!(hit_resize(346, 2, 348, 472, 96), Some(HTTOPRIGHT as isize));
        assert_eq!(hit_resize(2, 470, 348, 472, 96), Some(HTBOTTOMLEFT as isize));
        assert_eq!(hit_resize(346, 470, 348, 472, 96), Some(HTBOTTOMRIGHT as isize));
        assert_eq!(hit_resize(2, 200, 348, 472, 96), Some(HTLEFT as isize));
        assert_eq!(hit_resize(346, 200, 348, 472, 96), Some(HTRIGHT as isize));
        assert_eq!(hit_resize(170, 2, 348, 472, 96), Some(HTTOP as isize));
        assert_eq!(hit_resize(170, 470, 348, 472, 96), Some(HTBOTTOM as isize));
        assert_eq!(hit_resize(170, 200, 348, 472, 96), None);
    }
}
