//! Pure multi-level cascade state machine, signed-coordinate `SafeTriangle` (B2),
//! and monitor-aware `place_cascade_popup` placement.
//!
//! 100% pure Rust (no Win32 calls) so all invariants are host-testable.

use winrust_common::motion::MotionPolicy;
use winrust_common::ui_metrics::{PhysPoint, PhysRect};

/// Hard cap on nested XP cascade levels (matches Windows XP classic depth ceiling).
pub const MAX_CASCADE_DEPTH: usize = 5;

/// Default hover delay before switching siblings while moving diagonally toward a submenu.
#[cfg(test)]
pub const DEFAULT_HOVER_DELAY_MS: u32 = 400;

/// Bounds for the Windows XP "All Programs" hover-open delay (snappy yet prevents accidental triggers).
pub const ALL_PROGRAMS_HOVER_MIN_MS: u32 = 250;
pub const ALL_PROGRAMS_HOVER_MAX_MS: u32 = 350;

/// Clamps `policy_delay_ms` into `[ALL_PROGRAMS_HOVER_MIN_MS, ALL_PROGRAMS_HOVER_MAX_MS]`.
pub const fn all_programs_hover_delay_ms(policy_delay_ms: u32) -> u32 {
    if policy_delay_ms < ALL_PROGRAMS_HOVER_MIN_MS {
        ALL_PROGRAMS_HOVER_MIN_MS
    } else if policy_delay_ms > ALL_PROGRAMS_HOVER_MAX_MS {
        ALL_PROGRAMS_HOVER_MAX_MS
    } else {
        policy_delay_ms
    }
}

/// Whether the XP "All Programs" button should be painted in its highlighted (selected) state.
pub const fn all_programs_highlight(over_all_programs: bool, cascade_open: bool) -> bool {
    over_all_programs || cascade_open
}

/// Action to take in response to pointer movement on the root XP Start menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RootHoverAction {
    None,
    /// Pointer entered "All Programs" while cascade is closed: arm hover-open timer.
    ScheduleOpen,
    /// Pointer moved off "All Programs" (while closed) or back onto it (while open): cancel pending timer.
    CancelPending,
    /// Pointer moved onto another root Start item outside the safe triangle: close cascade immediately.
    CloseNow,
    /// Pointer moved onto another root Start item inside the safe triangle: delay close by `delay_ms`.
    ScheduleClose { delay_ms: u32 },
}

/// Action to take in response to a primary click on the root XP Start menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RootClickAction {
    None,
    Open,
    Close,
}

/// Virtual-key codes used by the pure keyboard handler (matching Win32 `VK_*` constants).
pub const VK_KEY_RETURN: u16 = 0x0D;
pub const VK_KEY_ESCAPE: u16 = 0x1B;
pub const VK_KEY_LEFT: u16 = 0x25;
pub const VK_KEY_UP: u16 = 0x26;
pub const VK_KEY_RIGHT: u16 = 0x27;
pub const VK_KEY_DOWN: u16 = 0x28;

/// Safe diagonal triangle from the pointer apex to the near vertical edge of the open child submenu.
/// Uses signed `i64` cross products so negative coordinates (`x < 0`, monitors left of primary) work accurately.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SafeTriangle {
    pub apex: PhysPoint,
    pub edge_top: PhysPoint,
    pub edge_bottom: PhysPoint,
    pub opened_at_ms: u64,
    pub hover_delay_ms: u32,
}

impl SafeTriangle {
    /// Builds a `SafeTriangle` from the cursor `apex` to the near vertical edge of `submenu`.
    pub const fn from_submenu(
        apex: PhysPoint,
        submenu: PhysRect,
        open_left: bool,
        opened_at_ms: u64,
        hover_delay_ms: u32,
    ) -> Self {
        let edge_x = if open_left { submenu.right } else { submenu.left };
        Self {
            apex,
            edge_top: PhysPoint { x: edge_x, y: submenu.top },
            edge_bottom: PhysPoint { x: edge_x, y: submenu.bottom },
            opened_at_ms,
            hover_delay_ms,
        }
    }

    /// Convenience constructor using `MotionPolicy::hover_delay_ms`.
    pub const fn from_policy(
        apex: PhysPoint,
        submenu: PhysRect,
        open_left: bool,
        opened_at_ms: u64,
        policy: &MotionPolicy,
    ) -> Self {
        Self::from_submenu(apex, submenu, open_left, opened_at_ms, policy.hover_delay_ms)
    }

    /// Returns `true` when `pt` lies inside or on the boundary of the triangle `(apex, edge_top, edge_bottom)`.
    pub const fn contains(&self, pt: PhysPoint) -> bool {
        let c1 = cross(self.apex, self.edge_top, pt);
        let c2 = cross(self.edge_top, self.edge_bottom, pt);
        let c3 = cross(self.edge_bottom, self.apex, pt);
        let has_neg = c1 < 0 || c2 < 0 || c3 < 0;
        let has_pos = c1 > 0 || c2 > 0 || c3 > 0;
        !(has_neg && has_pos) && (c1 != 0 || c2 != 0 || c3 != 0 || pt.x == self.apex.x && pt.y == self.apex.y)
    }

    /// Returns `true` when switching to a sibling item at level `k` should be delayed because
    /// the pointer is moving through the safe triangle toward submenu `k+1` within `hover_delay_ms`.
    pub const fn should_delay_sibling_switch(&self, pt: PhysPoint, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.opened_at_ms) < self.hover_delay_ms as u64 && self.contains(pt)
    }

    /// Remaining milliseconds in the safe-triangle window if `pt` is still inside it, else `None`.
    pub const fn remaining_delay_ms(&self, pt: PhysPoint, now_ms: u64) -> Option<u32> {
        let elapsed = now_ms.saturating_sub(self.opened_at_ms);
        if elapsed < self.hover_delay_ms as u64 && self.contains(pt) {
            Some((self.hover_delay_ms as u64 - elapsed) as u32)
        } else {
            None
        }
    }
}

#[inline]
const fn cross(a: PhysPoint, b: PhysPoint, p: PhysPoint) -> i64 {
    let abx = b.x as i64 - a.x as i64;
    let aby = b.y as i64 - a.y as i64;
    let apx = p.x as i64 - a.x as i64;
    let apy = p.y as i64 - a.y as i64;
    abx * apy - aby * apx
}

/// Pure placement for a cascading child popup relative to `parent_item_rect` within `work_area`.
///
/// Automatically flips horizontally at monitor edges and sets `needs_scroll = true` when
/// `child_size.1 > work_area.height() - 16`.
pub fn place_cascade_popup(
    parent_item_rect: PhysRect,
    child_size: (i32, i32),
    work_area: PhysRect,
    open_left: bool,
) -> (PhysRect, bool) {
    let max_h = (work_area.height() - 16).max(32);
    let max_w = (work_area.width() - 8).max(32);
    let needs_scroll = child_size.1 > max_h;
    let w = child_size.0.clamp(1, max_w);
    let h = child_size.1.clamp(1, max_h);

    let right_x = parent_item_rect.right.saturating_sub(2);
    let left_x = parent_item_rect.left.saturating_sub(w).saturating_add(2);

    let x = if !open_left {
        if right_x + w <= work_area.right {
            right_x
        } else if left_x >= work_area.left {
            left_x
        } else {
            right_x.min(work_area.right - w).max(work_area.left)
        }
    } else if left_x >= work_area.left {
        left_x
    } else if right_x + w <= work_area.right {
        right_x
    } else {
        left_x.min(work_area.right - w).max(work_area.left)
    };

    let min_top = work_area.top + 8;
    let max_top = (work_area.bottom - 8 - h).max(min_top);
    let top = parent_item_rect.top.clamp(min_top, max_top);

    (
        PhysRect { left: x, top, right: x + w, bottom: top + h },
        needs_scroll,
    )
}

/// State of a single open cascade level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CascadeLevelState {
    pub parent_item_idx: usize,
    pub hovered: Option<usize>,
    pub scroll_offset: usize,
    pub rect: PhysRect,
    pub needs_scroll: bool,
    pub open_left: bool,
}

/// Action emitted by `CascadeState::handle_key`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CascadeKeyAction {
    None,
    SelectionChanged(usize),
    OpenSubmenu(usize),
    ActivateItem(usize),
    ClosedLevel { remaining_depth: usize },
}

/// Pure multi-level cascade state machine (depth capped at `MAX_CASCADE_DEPTH = 5`).
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct CascadeState {
    levels: Vec<CascadeLevelState>,
    triangle: Option<SafeTriangle>,
    root_triangle: Option<SafeTriangle>,
}

impl CascadeState {
    pub fn new() -> Self {
        Self { levels: Vec::new(), triangle: None, root_triangle: None }
    }

    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    pub fn is_open(&self) -> bool {
        !self.levels.is_empty()
    }

    pub fn levels(&self) -> &[CascadeLevelState] {
        &self.levels
    }

    pub fn level_mut(&mut self, depth: usize) -> Option<&mut CascadeLevelState> {
        self.levels.get_mut(depth)
    }

    pub fn set_triangle(&mut self, tri: Option<SafeTriangle>) {
        self.triangle = tri;
    }

    pub fn set_root_triangle(&mut self, tri: Option<SafeTriangle>) {
        self.root_triangle = tri;
    }

    pub fn should_delay_sibling(&self, pt: PhysPoint, now_ms: u64) -> bool {
        self.triangle.is_some_and(|t| t.should_delay_sibling_switch(pt, now_ms))
    }

    /// Evaluates pointer movement on the root XP Start panel against open cascade & root safe triangle.
    pub fn on_root_move(
        &self,
        over_all_programs: bool,
        entered_all_programs: bool,
        pt: PhysPoint,
        now_ms: u64,
    ) -> RootHoverAction {
        if self.is_open() {
            if over_all_programs {
                return RootHoverAction::CancelPending;
            }
            if let Some(delay_ms) = self.root_triangle.and_then(|t| t.remaining_delay_ms(pt, now_ms)) {
                return RootHoverAction::ScheduleClose { delay_ms };
            }
            return RootHoverAction::CloseNow;
        }
        if over_all_programs {
            if entered_all_programs { RootHoverAction::ScheduleOpen } else { RootHoverAction::None }
        } else {
            RootHoverAction::CancelPending
        }
    }

    /// Evaluates a click on the root XP Start panel: clicking "All Programs" toggles, any other click closes.
    pub fn on_root_click(&self, clicked_all_programs: bool) -> RootClickAction {
        match (clicked_all_programs, self.is_open()) {
            (true, false) => RootClickAction::Open,
            (true, true) | (false, true) => RootClickAction::Close,
            (false, false) => RootClickAction::None,
        }
    }

    /// Opens or replaces `depth`, closing any deeper levels. Rejects `depth >= MAX_CASCADE_DEPTH`.
    pub fn open_level(&mut self, depth: usize, level: CascadeLevelState) -> bool {
        if depth >= MAX_CASCADE_DEPTH || depth > self.levels.len() {
            return false;
        }
        self.levels.truncate(depth);
        self.levels.push(level);
        true
    }

    /// Closes `depth` and all deeper child levels.
    pub fn close_from(&mut self, depth: usize) {
        if depth < self.levels.len() {
            self.levels.truncate(depth);
        }
        if self.levels.is_empty() {
            self.triangle = None;
            self.root_triangle = None;
        }
    }

    /// Closes only the deepest open level (`depth > 0`), leaving parent levels and root panel intact.
    pub fn close_last(&mut self) -> bool {
        let popped = self.levels.pop().is_some();
        if self.levels.is_empty() {
            self.triangle = None;
            self.root_triangle = None;
        }
        popped
    }

    pub fn clear(&mut self) {
        self.levels.clear();
        self.triangle = None;
        self.root_triangle = None;
    }

    /// Pure keyboard transition on the deepest active cascade level.
    pub fn handle_key(&mut self, vk: u16, item_count: usize, hovered_is_folder: bool) -> CascadeKeyAction {
        let Some(top) = self.levels.last_mut() else {
            return CascadeKeyAction::None;
        };
        match vk {
            VK_KEY_ESCAPE | VK_KEY_LEFT => {
                self.close_last();
                CascadeKeyAction::ClosedLevel { remaining_depth: self.levels.len() }
            }
            VK_KEY_DOWN if item_count > 0 => {
                let next = top.hovered.map_or(0, |i| (i + 1) % item_count);
                top.hovered = Some(next);
                CascadeKeyAction::SelectionChanged(next)
            }
            VK_KEY_UP if item_count > 0 => {
                let next = top.hovered.map_or(item_count - 1, |i| if i == 0 { item_count - 1 } else { i - 1 });
                top.hovered = Some(next);
                CascadeKeyAction::SelectionChanged(next)
            }
            VK_KEY_RIGHT => {
                if let Some(sel) = top.hovered {
                    if hovered_is_folder && self.levels.len() < MAX_CASCADE_DEPTH {
                        return CascadeKeyAction::OpenSubmenu(sel);
                    }
                }
                CascadeKeyAction::None
            }
            VK_KEY_RETURN => {
                if let Some(sel) = top.hovered {
                    if hovered_is_folder && self.levels.len() < MAX_CASCADE_DEPTH {
                        return CascadeKeyAction::OpenSubmenu(sel);
                    }
                    return CascadeKeyAction::ActivateItem(sel);
                }
                CascadeKeyAction::None
            }
            _ => CascadeKeyAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_triangle_handles_positive_and_negative_monitor_coordinates_and_delay() {
        // Secondary monitor on the left: x in [-1920, 0).
        let sub = PhysRect { left: -1200, top: 200, right: -960, bottom: 500 };
        let apex = PhysPoint { x: -1350, y: 350 };
        let tri = SafeTriangle::from_submenu(apex, sub, false, 1000, DEFAULT_HOVER_DELAY_MS);

        // Moving diagonally toward the child submenu stays inside the triangle.
        assert!(tri.contains(PhysPoint { x: -1275, y: 320 }));
        assert!(tri.contains(PhysPoint { x: -1210, y: 240 }));
        assert!(tri.should_delay_sibling_switch(PhysPoint { x: -1275, y: 320 }, 1200));
        // After hover_delay_ms (400 ms), sibling switch is no longer delayed.
        assert!(!tri.should_delay_sibling_switch(PhysPoint { x: -1275, y: 320 }, 1400));
        // Moving straight down outside the triangle immediately allows sibling switch.
        assert!(!tri.contains(PhysPoint { x: -1350, y: 420 }));
        assert!(!tri.should_delay_sibling_switch(PhysPoint { x: -1350, y: 420 }, 1050));

        // Opening to the left uses submenu.right as the near edge.
        let sub_left = PhysRect { left: 100, top: 100, right: 320, bottom: 400 };
        let tri_l = SafeTriangle::from_submenu(PhysPoint { x: 420, y: 250 }, sub_left, true, 500, 400);
        assert!(tri_l.contains(PhysPoint { x: 360, y: 200 }));
        assert!(!tri_l.contains(PhysPoint { x: 450, y: 250 }));
    }

    #[test]
    fn cascade_state_caps_at_depth_5_and_esc_left_close_only_one_level() {
        let mut st = CascadeState::new();
        let dummy = |i| CascadeLevelState {
            parent_item_idx: i,
            hovered: Some(0),
            scroll_offset: 0,
            rect: PhysRect { left: 0, top: 0, right: 200, bottom: 300 },
            needs_scroll: false,
            open_left: false,
        };
        for d in 0..MAX_CASCADE_DEPTH {
            assert!(st.open_level(d, dummy(d)), "level {d} should open");
        }
        assert_eq!(st.depth(), MAX_CASCADE_DEPTH);
        assert!(!st.open_level(MAX_CASCADE_DEPTH, dummy(99)), "depth 6 must be rejected");
        assert_eq!(st.handle_key(VK_KEY_RIGHT, 3, true), CascadeKeyAction::None);

        // Escape and Left each close only 1 level at a time.
        assert_eq!(st.handle_key(VK_KEY_ESCAPE, 3, false), CascadeKeyAction::ClosedLevel { remaining_depth: 4 });
        assert_eq!(st.handle_key(VK_KEY_LEFT, 3, false), CascadeKeyAction::ClosedLevel { remaining_depth: 3 });
        assert_eq!(st.depth(), 3);
        assert_eq!(st.handle_key(VK_KEY_RIGHT, 3, true), CascadeKeyAction::OpenSubmenu(0));
        assert_eq!(st.handle_key(VK_KEY_RETURN, 3, false), CascadeKeyAction::ActivateItem(0));
    }

    #[test]
    fn place_cascade_popup_flips_at_edges_and_enables_vertical_scroll() {
        let work = PhysRect { left: 0, top: 0, right: 1920, bottom: 1040 };
        // Near right edge -> flips left.
        let parent_right = PhysRect { left: 1700, top: 200, right: 1900, bottom: 232 };
        let (rc, scroll) = place_cascade_popup(parent_right, (240, 300), work, false);
        assert!(!scroll);
        assert!(rc.right <= parent_right.left + 2, "must flip left: {rc:?}");
        assert!(rc.left >= work.left && rc.right <= work.right);

        // Near left edge on negative monitor with open_left=true -> flips right.
        let left_mon = PhysRect { left: -1920, top: 0, right: 0, bottom: 1040 };
        let parent_left = PhysRect { left: -1910, top: 100, right: -1710, bottom: 132 };
        let (rc2, scroll2) = place_cascade_popup(parent_left, (240, 300), left_mon, true);
        assert!(!scroll2);
        assert_eq!(rc2.left, parent_left.right - 2);
        assert!(rc2.right <= left_mon.right);

        // Taller than work_area.height() - 16 -> clamps height and flags needs_scroll.
        let (rc3, scroll3) = place_cascade_popup(parent_left, (220, 2000), left_mon, false);
        assert!(scroll3);
        assert_eq!(rc3.height(), left_mon.height() - 16);
        assert!(rc3.top >= left_mon.top + 8 && rc3.bottom <= left_mon.bottom - 8);
    }

    #[test]
    fn root_hover_opens_with_delay_cancels_on_leave_and_closes_on_other_items() {
        let mut st = CascadeState::new();
        let popup_rect = PhysRect { left: 206, top: 500, right: 422, bottom: 820 };
        let apex = PhysPoint { x: 140, y: 800 };

        // Entering All Programs while closed schedules delayed open; staying on it does not re-schedule.
        assert_eq!(st.on_root_move(true, true, apex, 1000), RootHoverAction::ScheduleOpen);
        assert_eq!(st.on_root_move(true, false, apex, 1050), RootHoverAction::None);
        // Leaving All Programs before delay elapses cancels the pending open.
        assert_eq!(st.on_root_move(false, false, PhysPoint { x: 140, y: 740 }, 1100), RootHoverAction::CancelPending);

        // Open level 0 with a root safe triangle from apex -> popup left edge.
        assert!(st.open_level(0, CascadeLevelState {
            parent_item_idx: 0, hovered: Some(0), scroll_offset: 0,
            rect: popup_rect, needs_scroll: false, open_left: false,
        }));
        st.set_root_triangle(Some(SafeTriangle::from_submenu(apex, popup_rect, false, 1200, 350)));

        // Moving straight up to the app list (outside triangle) closes cascade immediately.
        assert_eq!(st.on_root_move(false, false, PhysPoint { x: 140, y: 720 }, 1250), RootHoverAction::CloseNow);
        // Moving diagonally toward the popup (inside triangle, within delay) schedules delayed close.
        assert_eq!(
            st.on_root_move(false, false, PhysPoint { x: 185, y: 720 }, 1300),
            RootHoverAction::ScheduleClose { delay_ms: 250 }
        );
        // Once the delay expires, even inside the triangle it closes immediately.
        assert_eq!(st.on_root_move(false, false, PhysPoint { x: 185, y: 720 }, 1550), RootHoverAction::CloseNow);
        // Returning to All Programs while open keeps it open and cancels any pending close.
        assert_eq!(st.on_root_move(true, true, apex, 1320), RootHoverAction::CancelPending);

        // Once the user enters the cascade popup, root_triangle is cleared; moving back to any root item closes immediately.
        st.set_root_triangle(None);
        assert_eq!(st.on_root_move(false, false, PhysPoint { x: 185, y: 720 }, 1330), RootHoverAction::CloseNow);
    }

    #[test]
    fn root_click_toggles_all_programs_and_highlight_clears_after_close() {
        let mut st = CascadeState::new();
        assert_eq!(st.on_root_click(false), RootClickAction::None);
        assert_eq!(st.on_root_click(true), RootClickAction::Open);
        assert!(!all_programs_highlight(false, st.is_open()));
        assert!(all_programs_highlight(true, st.is_open()));

        assert!(st.open_level(0, CascadeLevelState {
            parent_item_idx: 0, hovered: Some(0), scroll_offset: 0,
            rect: PhysRect { left: 206, top: 500, right: 422, bottom: 820 },
            needs_scroll: false, open_left: false,
        }));
        assert!(all_programs_highlight(false, st.is_open()));
        // Clicking All Programs while open toggles it closed; clicking anything else also closes it.
        assert_eq!(st.on_root_click(true), RootClickAction::Close);
        assert_eq!(st.on_root_click(false), RootClickAction::Close);

        st.clear();
        assert!(!st.is_open());
        assert!(!all_programs_highlight(false, st.is_open()));
        // Staying on All Programs right after click-closing does not re-arm hover open.
        assert_eq!(st.on_root_move(true, false, PhysPoint { x: 100, y: 800 }, 2000), RootHoverAction::None);
        assert_eq!(all_programs_hover_delay_ms(0), ALL_PROGRAMS_HOVER_MIN_MS);
        assert_eq!(all_programs_hover_delay_ms(300), 300);
        assert_eq!(all_programs_hover_delay_ms(400), ALL_PROGRAMS_HOVER_MAX_MS);
    }
}
