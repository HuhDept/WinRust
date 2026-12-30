//! Windows 8/10 ribbon for the file manager: a collapsible strip with the tabs
//! `File / Home / Share / View`, collapsed at 24 DIP and expanded at 116 DIP. Commands are a
//! logical enum, hit-testing is a table, and the painter is pure GDI owner-draw.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::{era_fill_round, era_text};

pub(crate) const RIBBON_COLLAPSED_DIP: i32 = 24;
pub(crate) const RIBBON_EXPANDED_DIP: i32 = 116;

/// The commands the ribbon's Home tab exposes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RibbonCommand {
    Copy,
    Paste,
    Cut,
    Rename,
    Delete,
    NewFolder,
    ToggleDetails,
    ToggleHidden,
}

impl RibbonCommand {
    pub(crate) fn label(self) -> &'static str {
        match self {
            RibbonCommand::Copy => "Copy",
            RibbonCommand::Paste => "Paste",
            RibbonCommand::Cut => "Cut",
            RibbonCommand::Rename => "Rename",
            RibbonCommand::Delete => "Delete",
            RibbonCommand::NewFolder => "New folder",
            RibbonCommand::ToggleDetails => "Details",
            RibbonCommand::ToggleHidden => "Hidden",
        }
    }

    pub(crate) fn glyph(self) -> &'static str {
        match self {
            RibbonCommand::Copy => "\u{E8C8}",
            RibbonCommand::Paste => "\u{E77F}",
            RibbonCommand::Cut => "\u{E8C6}",
            RibbonCommand::Rename => "\u{E8AC}",
            RibbonCommand::Delete => "\u{E74D}",
            RibbonCommand::NewFolder => "\u{E8F4}",
            RibbonCommand::ToggleDetails => "\u{E946}",
            RibbonCommand::ToggleHidden => "\u{E7B3}",
        }
    }
}

/// The ribbon tabs, in their classic order.
pub(crate) const RIBBON_TABS: [&str; 4] = ["File", "Home", "Share", "View"];

/// Ribbon state: expanded or collapsed, the active tab, and the laid-out command rects.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExplorerRibbon {
    pub expanded: bool,
    pub active_tab: usize,
    pub buttons: Vec<(RibbonCommand, RECT)>,
    pub tabs: Vec<RECT>,
}

impl ExplorerRibbon {
    /// Home-tab commands, as Win8/10 orders them.
    pub(crate) fn home_commands() -> Vec<RibbonCommand> {
        vec![RibbonCommand::Copy, RibbonCommand::Paste, RibbonCommand::Cut, RibbonCommand::Rename, RibbonCommand::Delete, RibbonCommand::NewFolder, RibbonCommand::ToggleDetails, RibbonCommand::ToggleHidden]
    }

    pub(crate) fn h(&self, scale: f32) -> i32 {
        let dip = if self.expanded { RIBBON_EXPANDED_DIP } else { RIBBON_COLLAPSED_DIP };
        (dip as f32 * scale).round() as i32
    }

    /// Lays out the tab strip and, when expanded, the command buttons of the active tab.
    pub(crate) fn layout(&mut self, area: RECT, scale: f32) {
        let sc = |v: i32| (v as f32 * scale).round() as i32;
        let tab_h = sc(RIBBON_COLLAPSED_DIP);
        let pad = sc(8);
        let mut x = area.left + pad;
        self.tabs = RIBBON_TABS.iter().enumerate().map(|(i, t)| {
            let w = sc(10) * t.chars().count() as i32 + sc(28);
            let r = rc(x, area.top, x + w, area.top + tab_h);
            x += w + sc(4);
            r
        }).collect();
        self.buttons.clear();
        if !self.expanded { return; }
        // the command strip sits below the tabs and fills the rest of the expanded ribbon
        let y0 = area.top + tab_h + sc(4);
        let y1 = area.bottom - sc(4);
        let bw = sc(56);
        let mut bx = area.left + pad;
        for cmd in Self::home_commands() {
            if bx + bw > area.right - pad { break; }
            self.buttons.push((cmd, rc(bx, y0, bx + bw, y1.max(y0 + sc(20)))));
            bx += bw + sc(4);
        }
    }

    /// Pure painter: tabs, expansion chevron, and (when expanded) the command buttons.
    pub(crate) fn paint(&self, dc: HDC, area: RECT, hot_tab: i32, hot_btn: i32, scale: f32) {
        let sc = |v: i32| (v as f32 * scale).round() as i32;
        let pal = pal();
        fill(dc, area, pal().bg, 0);
        fill(dc, rc(area.left, area.bottom - 1, area.right, area.bottom), pal().line, 0);
        for (i, (t, r)) in RIBBON_TABS.iter().zip(&self.tabs).enumerate() {
            let active = i == self.active_tab;
            if active || i as i32 == hot_tab {
                let c = if active { mix(pal().bg, pal().accent, 0.14) } else { mix(pal().bg, pal().text, 0.05) };
                era_fill_round(dc, *r, c, sc(4));
                if active { fill(dc, rc(r.left, r.bottom - sc(3), r.right, r.bottom - sc(2)), pal().accent, 0); }
            }
            let f = kept_font(12, if active { 600 } else { 400 }, ui_face()) as HFONT;
            let of = SelectObject(dc, f);
            era_text(dc, t, *r, pal().text, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(dc, of);
        }
        // the expand / collapse chevron at the right edge
        let chev = self.tabs.last().map(|r| r.right + sc(6)).unwrap_or(area.right - sc(24));
        let ch_r = rc(chev, area.top, chev + sc(18), area.top + sc(RIBBON_COLLAPSED_DIP));
        let fi = kept_font(12, 400, winrust_common::style::icon_face()) as HFONT;
        let of = SelectObject(dc, fi);
        era_text(dc, if self.expanded { "\u{E70E}" } else { "\u{E70D}" }, ch_r, pal().dim, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, of);
        if !self.expanded { return; }
        for (i, (cmd, r)) in self.buttons.iter().enumerate() {
            if r.right <= r.left { continue; }
            let is_hot = i as i32 == hot_btn;
            if is_hot {
                era_fill_round(dc, *r, mix(pal().bg, pal().accent, 0.10), sc(4));
            }
            let fg = if is_hot { pal().text } else { pal().dim };
            let gi = kept_font(18, 400, winrust_common::style::icon_face()) as HFONT;
            SelectObject(dc, gi);
            era_text(dc, cmd.glyph(), rc(r.left, r.top, r.right, r.top + (r.bottom - r.top) * 3 / 5), fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, f);
            era_text(dc, cmd.label(), rc(r.left, r.top + (r.bottom - r.top) * 3 / 5, r.right, r.bottom), fg, DT_CENTER | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }

    /// Which tab rect contains `(x, y)`.
    pub(crate) fn tab_at(&self, x: i32, y: i32) -> Option<usize> {
        self.tabs.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
    }

    /// Which command sits under `(x, y)`; only meaningful when expanded.
    pub(crate) fn command_at(&self, x: i32, y: i32) -> Option<RibbonCommand> {
        self.buttons.iter().find(|(c, r)| r.right > r.left && x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(c, _)| *c)
    }

    /// The chevron toggle rect, for the hit test.
    pub(crate) fn chevron_at(&self, x: i32, y: i32) -> bool {
        self.tabs.last().is_some_and(|r| {
            let chev = r.right + (RIBBON_COLLAPSED_DIP / 2);
            x >= chev && x < chev + RIBBON_COLLAPSED_DIP && y >= r.top && y < r.bottom
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_follow_the_contract() {
        let r = ExplorerRibbon { expanded: false, ..Default::default() };
        assert_eq!(r.h(1.0), 24);
        let x = ExplorerRibbon { expanded: true, ..Default::default() };
        assert_eq!(x.h(1.0), 116);
        assert_eq!(RIBBON_COLLAPSED_DIP, 24);
        assert_eq!(RIBBON_EXPANDED_DIP, 116);
    }

    #[test]
    fn home_tab_has_all_eight_commands() {
        let cmds = ExplorerRibbon::home_commands();
        assert_eq!(cmds.len(), 8);
        for c in [RibbonCommand::Copy, RibbonCommand::Paste, RibbonCommand::Cut, RibbonCommand::Rename, RibbonCommand::Delete, RibbonCommand::NewFolder, RibbonCommand::ToggleDetails, RibbonCommand::ToggleHidden] {
            assert!(cmds.contains(&c), "{} missing", c.label());
        }
    }

    #[test]
    fn collapsed_ribbon_lays_out_tabs_but_no_commands() {
        let mut r = ExplorerRibbon { expanded: false, ..Default::default() };
        r.layout(rc(0, 0, 800, 24), 1.0);
        assert_eq!(r.tabs.len(), 4);
        assert!(r.buttons.is_empty());
        assert_eq!(r.command_at(400, 12), None);
        assert_eq!(r.tab_at(10, 12), Some(0));
    }

    #[test]
    fn expanded_ribbon_hit_table_agrees_with_layout() {
        let mut r = ExplorerRibbon { expanded: true, ..Default::default() };
        r.layout(rc(0, 0, 900, 116), 1.0);
        assert_eq!(r.buttons.len(), 8);
        for (cmd, rect) in &r.buttons {
            assert_eq!(r.command_at(rect.left + 2, rect.top + 2), Some(*cmd), "missed {}", cmd.label());
        }
        assert_eq!(r.command_at(5, 12), None, "the tab strip is not a command strip");
    }

    #[test]
    fn every_command_has_a_label_and_a_glyph() {
        for c in ExplorerRibbon::home_commands() {
            assert!(!c.label().is_empty());
            assert!(!c.glyph().is_empty());
        }
    }
}
