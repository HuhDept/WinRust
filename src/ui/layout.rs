//! Hybrid installer layout: live desktop preview on the left, tabbed component sidebar on the right, logical px.
//! Pure: tested on its own (`[[test]] installer-desktop`).

pub(crate) const DESK_W: f32 = 980.0;
/// The workspace ends here and the footer with the buttons starts.
pub(crate) const DESK_H: f32 = 594.0;
/// Kept for compatibility with footer/status alignment.
pub(crate) const BAR_T: f32 = 404.0;
pub(crate) const SAY_T: f32 = 458.0;

/// Left pane: rounded live desktop preview frame (with `PREVIEW_BAR` at its bottom) and status card underneath.
pub(crate) const PREVIEW_BOX: [f32; 4] = [16.0, 44.0, 556.0, 446.0];
pub(crate) const PREVIEW_BAR: [f32; 4] = [16.0, BAR_T, 556.0, 446.0];
pub(crate) const STATUS_BOX: [f32; 4] = [16.0, SAY_T, 556.0, 578.0];

/// Right pane: 3-tab Fluent sidebar with up to 5 stacked component cards per tab.
pub(crate) const SIDE_X: f32 = 572.0;
pub(crate) const SIDE_W: f32 = 392.0;
pub(crate) const TAB_Y: f32 = 16.0;
pub(crate) const TAB_H: f32 = 34.0;
pub(crate) const CARD_Y: f32 = 62.0;
pub(crate) const CARD_H: f32 = 92.0;
pub(crate) const CARD_GAP: f32 = 10.0;
pub(crate) const MAX_CARDS_PER_TAB: usize = 5;

const _: () = assert!(PREVIEW_BOX[2] < SIDE_X && SIDE_X + SIDE_W <= DESK_W);
const _: () = assert!(PREVIEW_BAR[1] > PREVIEW_BOX[1] && PREVIEW_BAR[3] == PREVIEW_BOX[3]);
const _: () = assert!(STATUS_BOX[1] > PREVIEW_BOX[3] && STATUS_BOX[3] < DESK_H);
const _: () = assert!(CARD_Y + (MAX_CARDS_PER_TAB as f32) * CARD_H + ((MAX_CARDS_PER_TAB - 1) as f32) * CARD_GAP <= DESK_H - 12.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Tab {
    Shell = 0,
    Apps = 1,
    Cleanup = 2,
}

pub(crate) const ALL_TABS: [Tab; 3] = [Tab::Shell, Tab::Apps, Tab::Cleanup];

impl Tab {
    pub(crate) fn from_index(idx: u8) -> Self {
        match idx {
            1 => Self::Apps,
            2 => Self::Cleanup,
            _ => Self::Shell,
        }
    }
}

/// Which sidebar tab owns a plugin.
pub(crate) fn tab_of(name: &str) -> Tab {
    match name {
        "topbar" | "rust-explorer" | "rust-explorer-app" | "rust-search" | "rtaskmgr-win32" => Tab::Shell,
        "debloat" | "purge" => Tab::Cleanup,
        _ => Tab::Apps,
    }
}

/// Display order of a plugin inside its sidebar tab (lower comes first).
pub(crate) fn tab_order(name: &str) -> u8 {
    match name {
        "rust-explorer" => 0,
        "topbar" => 1,
        "rust-explorer-app" => 2,
        "rust-search" => 3,
        "rtaskmgr-win32" => 4,
        "wintools" => 0,
        "photoview" => 1,
        "wiztree" => 2,
        "rust-settings" => 3,
        "rust-shortcuts" => 4,
        "debloat" => 0,
        "purge" => 1,
        _ => 99,
    }
}

pub(crate) fn tab_box(tab: Tab) -> [f32; 4] {
    let gap = 6.0;
    let w = (SIDE_W - gap * 2.0) / 3.0;
    let l = SIDE_X + (tab as u8 as f32) * (w + gap);
    [l, TAB_Y, l + w, TAB_Y + TAB_H]
}

pub(crate) fn card_box(slot: usize) -> [f32; 4] {
    let t = CARD_Y + (slot as f32) * (CARD_H + CARD_GAP);
    [SIDE_X, t, SIDE_X + SIDE_W, t + CARD_H]
}

pub(crate) fn card_switch_box(slot: usize) -> [f32; 4] {
    let b = card_box(slot);
    let mid = b[1] + 28.0;
    [b[2] - 14.0 - 38.0, mid - 10.0, b[2] - 14.0, mid + 10.0]
}

pub(crate) fn card_gear_box(slot: usize) -> [f32; 4] {
    let sw = card_switch_box(slot);
    let mid = (sw[1] + sw[3]) / 2.0;
    [sw[0] - 8.0 - 26.0, mid - 13.0, sw[0] - 8.0, mid + 13.0]
}

pub(crate) fn card_wt_pill_box(slot: usize) -> [f32; 4] {
    let b = card_box(slot);
    [b[0] + 54.0, b[3] - 28.0, b[0] + 216.0, b[3] - 8.0]
}

/// Interactive desktop preview windows on the left pane. None = taskbar (`PREVIEW_BAR`) or sidebar-only component.
pub(crate) fn place(name: &str) -> Option<[f32; 4]> {
    let (l, t, w, h) = match name {
        "rust-explorer" => (30.0, 58.0, 260.0, 184.0),
        "rtaskmgr-win32" => (304.0, 58.0, 238.0, 184.0),
        "rust-explorer-app" => (30.0, 256.0, 206.0, 134.0),
        "rust-search" => (250.0, 256.0, 292.0, 134.0),
        _ => return None,
    };
    Some([l, t, l + w, t + h])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `name: ..` of every entry of the PLUGINS table.
    fn plugin_names() -> Vec<&'static str> {
        let table = include_str!("../main.rs").split_once("const PLUGINS").unwrap().1;
        let names: Vec<&str> = table.lines().filter_map(|l| l.trim().strip_prefix("name: ")).map(|n| match n.split(',').next().unwrap() {
            "RUST_EXPLORER" => "rust-explorer",
            quoted => quoted.trim_matches('"'),
        }).collect();
        assert!(names.contains(&"topbar") && names.len() >= 12, "the PLUGINS table was not read: {names:?}");
        names
    }

    #[test]
    fn every_component_fits_in_its_sidebar_tab() {
        let mut counts = [0usize; 3];
        for n in plugin_names() {
            let t = tab_of(n) as usize;
            counts[t] += 1;
        }
        for (i, &c) in counts.iter().enumerate() {
            assert!(c > 0 && c <= MAX_CARDS_PER_TAB, "tab {i} has {c} items (max {MAX_CARDS_PER_TAB})");
            let last = card_box(c - 1);
            assert!(last[3] <= DESK_H - 12.0, "tab {i} overflows bottom");
        }
    }

    #[test]
    fn preview_windows_stay_inside_preview_and_apart() {
        let all: Vec<_> = plugin_names().into_iter().filter_map(|n| Some((n, place(n)?))).collect();
        assert_eq!(all.len(), 4, "expected 4 desktop preview windows");
        for (k, (n, a)) in all.iter().enumerate() {
            assert!(
                a[0] >= PREVIEW_BOX[0] && a[1] >= PREVIEW_BOX[1] && a[2] <= PREVIEW_BOX[2] && a[3] <= PREVIEW_BAR[1],
                "{n} leaves the preview frame"
            );
            for (m, b) in &all[k + 1..] {
                assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "{n} covers {m}");
            }
        }
    }

    #[test]
    fn sidebar_tabs_stay_inside_sidebar_and_apart() {
        let boxes: Vec<_> = ALL_TABS.iter().map(|&t| tab_box(t)).collect();
        for (k, a) in boxes.iter().enumerate() {
            assert_eq!(Tab::from_index(k as u8), ALL_TABS[k]);
            assert!(a[0] >= SIDE_X - 0.1 && a[2] <= SIDE_X + SIDE_W + 0.1);
            for b in &boxes[k + 1..] {
                assert!(a[2] <= b[0] + 0.1 || b[2] <= a[0] + 0.1);
            }
        }
        assert_eq!(Tab::from_index(99), Tab::Shell);
    }

    #[test]
    fn card_controls_stay_inside_card_and_tab_order_is_defined() {
        for slot in 0..MAX_CARDS_PER_TAB {
            let c = card_box(slot);
            let sw = card_switch_box(slot);
            let g = card_gear_box(slot);
            let p = card_wt_pill_box(slot);
            for b in [sw, g, p] {
                assert!(b[0] >= c[0] && b[1] >= c[1] && b[2] <= c[2] && b[3] <= c[3]);
            }
            assert!(g[2] < sw[0], "gear overlaps switch");
        }
        for n in plugin_names() {
            assert!(tab_order(n) < 99, "{n} has no sidebar order");
        }
    }
}
