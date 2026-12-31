//! Expanded area of the existing progress window. A confirmation belongs to one
//! prompt and one selected program. Choosing another program always clears it.
use super::*;
use crate::in_use::{Choice, Lookup, Notice, Owner};
use std::rc::Rc;
use windows_sys::Win32::Graphics::Gdi::{DT_LEFT, GetMonitorInfoW, HDC, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action { None, Pause, Cancel, Reply(Choice), Previous, Next, Switch, Close, Confirm, Back }

#[derive(Clone)]
enum Mode { Choose, Confirm, Checking(Rc<Lookup>), Requested, Manual }

#[derive(Clone)]
pub(super) struct Panel {
    pub notice: Notice,
    index: usize,
    mode: Mode,
}

fn resized_normal_rect(mut rc: RECT, height: i32) -> RECT {
    rc.bottom = rc.top + height;
    rc
}

pub(super) unsafe fn resize(hw: HWND, expanded: bool) {
    let height = ui::at_dpi_of(hw, || ui::sc(if expanded { 420 } else { 236 }));
    let was_iconic = IsIconic(hw) != 0;
    if was_iconic {
        if !expanded {
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(hw, &mut wp) != 0 {
                wp.rcNormalPosition = resized_normal_rect(wp.rcNormalPosition, height);
                SetWindowPlacement(hw, &wp);
            }
            return;
        }
        ShowWindow(hw, SW_RESTORE);
    }
    let mut r = RECT::default();
    GetWindowRect(hw, &mut r);
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST), &mut monitor) != 0 {
        r.top = r.top.min(monitor.rcWork.bottom - height).max(monitor.rcWork.top);
    }
    SetWindowPos(hw, ptr::null_mut(), r.left, r.top, r.right - r.left, height, SWP_NOACTIVATE | SWP_NOZORDER);
    if was_iconic {
        bring_to_front(hw);
    }
}

fn button(rc: RECT, top: i32, index: i32, count: i32) -> RECT {
    let gap = ui::sc(8);
    let width = (rc.right - ui::sc(48) - gap * (count - 1)) / count;
    let left = ui::sc(24) + index * (width + gap);
    RECT { left, top, right: left + width, bottom: top + ui::sc(32) }
}

impl Panel {
    pub fn new(notice: Notice) -> Self { Self { notice, index: 0, mode: Mode::Choose } }

    fn owners(&self) -> &[Owner] { self.notice.owners.as_deref().unwrap_or_default() }

    pub fn buttons(&self, rc: RECT) -> Vec<(Action, RECT, &'static str)> {
        let row = rc.bottom - ui::sc(54);
        let mut buttons = vec![
            (Action::Reply(Choice::Retry), button(rc, row, 0, 4), tr!("rust_explorer.retry")),
            (Action::Reply(Choice::Skip), button(rc, row, 1, 4), tr!("rust_explorer.skip")),
            (Action::Reply(Choice::SkipAll), button(rc, row, 2, 4), tr!("rust_explorer.skip_all")),
            (Action::Cancel, button(rc, row, 3, 4), tr!("rust_explorer.cancel_4")),
        ];
        let Some(owner) = self.owners().get(self.index) else { return buttons };
        if self.owners().len() > 1 {
            for (action, offset, label) in [(Action::Previous, 64, "‹"), (Action::Next, 24, "›")] {
                let right = rc.right - ui::sc(offset);
                buttons.push((action, RECT { left: right - ui::sc(32), right, top: ui::sc(178), bottom: ui::sc(210) }, label));
            }
        }
        let action = |index| button(rc, row - ui::sc(44), index, 3);
        if owner.has_window() {
            buttons.push((Action::Switch, action(0), tr!("rust_explorer.switch_to_app")));
        }
        if matches!(self.mode, Mode::Confirm) {
            // A double click on Close lands on Back, never on Confirm.
            buttons.push((Action::Confirm, action(1), tr!("rust_explorer.confirm_close")));
            buttons.push((Action::Back, action(2), tr!("rust_explorer.back")));
        } else if matches!(self.mode, Mode::Choose) && owner.can_close {
            buttons.push((Action::Close, action(2), tr!("rust_explorer.close_app")));
        }
        buttons
    }

    pub unsafe fn paint(&self, dc: HDC, rc: RECT, hot: Action) {
        let p = ui::pal();
        let pad = ui::sc(24);
        let line = |y, right, s: &str, color| {
            ui::text(dc, s, RECT { left: pad, top: ui::sc(y), right, bottom: ui::sc(y + 22) }, color, DT_LEFT);
        };
        let right = rc.right - pad;
        ui::fill(dc, RECT { left: pad, top: ui::sc(146), right, bottom: ui::sc(147) }, winrust_common::style::mix(p.bg, p.text, 0.15), 0);
        let path = &self.notice.path;
        line(154, right, &path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(), p.text);
        if let Some(owner) = self.owners().get(self.index) {
            let count = self.owners().len();
            let pos = if count > 1 { format!("{}/{}   ", self.index + 1, count) } else { String::new() };
            let label = format!("{pos}{}  (PID {})", owner.name, owner.id.pid);
            line(182, if count > 1 { right - ui::sc(80) } else { right }, &label, p.text);
            match self.mode {
                Mode::Confirm => {
                    line(212, right, tr!("rust_explorer.closing_this_app_may_lose_unsaved_change"), p.accent);
                    line(235, right, tr!("rust_explorer.switch_to_the_app_first_save_your_work_a"), p.text);
                }
                Mode::Checking(_) => {
                    line(217, right, tr!("rust_explorer.checking_that_this_app_still_uses_the_fi"), p.dim);
                }
                Mode::Requested => {
                    line(217, right, tr!("rust_explorer.close_requested_once_the_app_closes_choo"), p.dim);
                }
                Mode::Choose if owner.can_close => {}
                _ => {
                    line(217, right, tr!("rust_explorer.cannot_close_this_app_here_switch_to_it"), p.dim);
                }
            }
        } else {
            let message = if self.notice.owners.is_some() {
                tr!("rust_explorer.could_not_identify_the_app_using_this_fi")
            } else {
                tr!("rust_explorer.looking_for_apps_using_this_file")
            };
            line(182, right, message, p.dim);
        }
        for (action, rect, label) in self.buttons(rc) {
            draw_button(dc, rect, label, action == Action::Reply(Choice::Retry), hot == action);
        }
    }

    pub fn back(&mut self) -> bool {
        if !matches!(self.mode, Mode::Confirm | Mode::Checking(_)) { return false; }
        self.mode = Mode::Choose;
        true
    }

    // Recheck the lock after consent. Leaving this panel drops the lookup and
    // its result, so a late response cannot close an app after Cancel or Skip.
    pub fn poll_close(&mut self) -> bool {
        let Mode::Checking(lookup) = &self.mode else { return false };
        let Some(owners) = lookup.poll() else { return false };
        let selected = &self.owners()[self.index];
        self.mode = if owners.iter().any(|o| o.id == selected.id && o.can_close) && selected.request_close() {
            Mode::Requested
        } else {
            Mode::Manual
        };
        true
    }

    pub fn click(&mut self, action: Action) {
        if let Action::Reply(choice) = action { return jobs::answer(self.notice.id, choice); }
        let Some(owner) = self.owners().get(self.index) else { return };
        self.mode = match action {
            Action::Previous | Action::Next => {
                let count = self.owners().len();
                self.index = (self.index + if action == Action::Next { 1 } else { count - 1 }) % count;
                Mode::Choose
            }
            Action::Close if owner.can_close => Mode::Confirm,
            Action::Confirm if matches!(self.mode, Mode::Confirm) => {
                Mode::Checking(Rc::new(Lookup::start(&self.notice.path)))
            }
            Action::Switch if !owner.switch_to() => Mode::Manual,
            _ => Mode::Choose,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_requires_a_distinct_click_and_confirmation_follows_the_selection() {
        let mut panel = Panel::new(Notice { id: 1, path: "a.txt".into(), owners: Some(vec![Owner::sample(), Owner::sample()]) });
        let rc = RECT { right: 484, bottom: 381, ..Default::default() };
        let rect = |p: &Panel, a| p.buttons(rc).into_iter().find(|b| b.0 == a).map(|b| b.1);
        assert!(rect(&panel, Action::Confirm).is_none());
        let close = rect(&panel, Action::Close).unwrap();
        panel.click(Action::Close);
        assert!(rect(&panel, Action::Switch).is_some());
        assert!(rect(&panel, Action::Confirm).unwrap().right < close.left);
        assert_eq!(rect(&panel, Action::Back).unwrap().left, close.left);
        panel.click(Action::Next);
        assert_eq!(panel.index, 1);
        assert!(rect(&panel, Action::Confirm).is_none());
        panel.click(Action::Close);
        assert!(panel.back());
        assert!(rect(&panel, Action::Confirm).is_none());
    }

    #[test]
    fn resized_normal_rect_updates_height_without_moving_origin() {
        let rc = RECT { left: -1200, top: 140, right: -700, bottom: 560 };
        let shrunk = resized_normal_rect(rc, 236);
        assert_eq!((shrunk.left, shrunk.top, shrunk.right, shrunk.bottom), (-1200, 140, -700, 376));
        let grown = resized_normal_rect(shrunk, 420);
        assert_eq!((grown.left, grown.top, grown.right, grown.bottom), (-1200, 140, -700, 560));
    }
}
