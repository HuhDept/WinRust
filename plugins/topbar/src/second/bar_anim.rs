//! 副屏普通状态栏的自动隐藏与全屏平滑显隐动画。
//! 复用主屏普通状态栏的缓动曲线与时长设置（`topbar-hide-slide.txt` 和系统动画开关），支持四条屏幕边缘。

use super::*;
use super::dock_anim::Slide;
use crate::anim::{SlideSpeed, slide_durations_for, slide_speed};
use crate::workarea::Edge;

pub(super) const ANIM_TIMER: usize = 46;

/// 计算进度 `p`（0 = 完全移出边缘，1 = 停靠在 `home`）下副屏状态栏的左上角坐标。
pub(super) fn slide_pos(home: [i32; 4], edge: Edge, p: f32) -> (i32, i32) {
    let e = crate::ease(p.clamp(0.0, 1.0));
    let off = |size: i32| ((1.0 - e) * size.max(0) as f32) as i32;
    match edge {
        Edge::Bottom => (home[0], home[1] + off(home[3] - home[1])),
        Edge::Top => (home[0], home[1] - off(home[3] - home[1])),
        Edge::Left => (home[0] - off(home[2] - home[0]), home[1]),
        Edge::Right => (home[0] + off(home[2] - home[0]), home[1]),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BarAnim {
    pub(super) p: f32,
    pub(super) slide: Option<Slide>,
    pub(super) home: [i32; 4],
    pub(super) edge: Edge,
    pub(super) last_pos: Option<(i32, i32)>,
    pub(super) fullscreen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StepAction {
    pub(super) p: f32,
    pub(super) show: bool,
    pub(super) raise: bool,
    pub(super) move_to: Option<(i32, i32)>,
    pub(super) invalidate: bool,
    pub(super) hide: bool,
    pub(super) finished: bool,
}

impl BarAnim {
    pub(super) fn new(home: [i32; 4], edge: Edge, visible: bool) -> Self {
        Self {
            p: if visible { 1.0 } else { 0.0 },
            slide: None,
            home,
            edge,
            last_pos: None,
            fullscreen: false,
        }
    }

    pub(super) fn set_home(&mut self, home: [i32; 4], edge: Edge) {
        if self.home != home || self.edge != edge {
            self.last_pos = None;
        }
        self.home = home;
        self.edge = edge;
    }

    /// 更新目标可见性；若需要启动或立即执行动画步进则返回 `true`。
    pub(super) fn set_target(
        &mut self,
        show: bool,
        fullscreen: bool,
        is_visible: bool,
        now: u64,
        show_ms: f32,
        hide_ms: f32,
    ) -> bool {
        self.fullscreen = fullscreen;
        if self.slide.is_none() {
            if !is_visible && self.p >= 1.0 {
                self.p = 0.0;
            } else if is_visible && self.p <= 0.0 {
                self.p = 1.0;
            }
        }
        let target = if show { 1.0 } else { 0.0 };
        if self.p == target {
            self.slide = None;
            return false;
        }
        if self.slide.is_some_and(|s| s.target == target) {
            return false;
        }
        self.slide = Some(Slide { t0: now, p0: self.p, target, show_ms, hide_ms });
        true
    }

    /// 推进当前动画到 `now`，返回需要在状态借用之外执行的 Win32 操作。
    pub(super) fn step(&mut self, now: u64, is_visible: bool) -> Option<StepAction> {
        let slide = self.slide?;
        let p = slide.progress(now);
        self.p = p;
        let becoming_visible = p > 0.0 && !is_visible;
        let finished = p == slide.target;
        let waiting_to_show = p == 0.0 && slide.target > 0.0 && !is_visible;
        let pos = slide_pos(self.home, self.edge, p);
        let move_to = if !waiting_to_show && (becoming_visible || finished || self.last_pos != Some(pos)) {
            self.last_pos = Some(pos);
            Some(pos)
        } else {
            None
        };
        let hide = finished && p == 0.0;
        let invalidate = becoming_visible || finished;
        if finished {
            self.slide = None;
        }
        Some(StepAction {
            p,
            show: becoming_visible,
            raise: becoming_visible && !self.fullscreen,
            move_to,
            invalidate,
            hide,
            finished,
        })
    }
}

thread_local! {
    static ANIMS: RefCell<HashMap<isize, BarAnim>> = RefCell::new(HashMap::new());
}

/// 同步副屏普通状态栏的停靠区域与边缘，返回当前动画帧应放置的窗口左上角。
pub(super) fn sync_home(hwnd: HWND, home: [i32; 4], edge: Edge, visible: bool) -> (i32, i32) {
    ANIMS.with_borrow_mut(|m| {
        let a = m.entry(hwnd as isize).or_insert_with(|| BarAnim::new(home, edge, visible));
        a.set_home(home, edge);
        slide_pos(a.home, a.edge, a.p)
    })
}

/// 驱动副屏普通状态栏平滑显隐；关闭动画或速度设为 Off 时立即到位。
pub(super) unsafe fn set_target(hwnd: HWND, home: [i32; 4], edge: Edge, show: bool, fullscreen: bool) {
    let now = crate::now_ms();
    let is_visible = IsWindowVisible(hwnd) != 0;
    let speed = slide_speed();
    let animated = winrust_common::motion::enabled() && speed != SlideSpeed::Off;
    let (show_ms, hide_ms) = if animated { slide_durations_for(true, speed, false) } else { (0.0, 0.0) };
    let (start, canceled) = ANIMS.with_borrow_mut(|m| {
        let a = m.entry(hwnd as isize).or_insert_with(|| BarAnim::new(home, edge, is_visible));
        a.set_home(home, edge);
        let was_active = a.slide.is_some();
        let start = a.set_target(show, fullscreen, is_visible, now, show_ms, hide_ms);
        (start, was_active && a.slide.is_none())
    });
    if start {
        if animated {
            winrust_common::frames::next(hwnd, ANIM_TIMER);
        } else {
            step(hwnd);
        }
    } else if canceled {
        KillTimer(hwnd, ANIM_TIMER);
    }
}

/// 在副屏自身显示器 DPI 上下文中推进一帧动画。
pub(super) unsafe fn step(hwnd: HWND) {
    at_monitor(hwnd, || {
        let now = crate::now_ms();
        let is_visible = IsWindowVisible(hwnd) != 0;
        let action = ANIMS.with_borrow_mut(|m| m.get_mut(&(hwnd as isize))?.step(now, is_visible));
        let Some(act) = action else {
            KillTimer(hwnd, ANIM_TIMER);
            return;
        };
        if act.show {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        if let Some((px, py)) = act.move_to {
            let z = if act.raise { 0 } else { SWP_NOZORDER };
            SetWindowPos(hwnd, HWND_TOPMOST, px, py, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | z);
        }
        if act.invalidate {
            InvalidateRect(hwnd, null(), 0);
        }
        if act.finished {
            KillTimer(hwnd, ANIM_TIMER);
            if act.hide {
                ShowWindow(hwnd, SW_HIDE);
            }
        } else {
            winrust_common::frames::next(hwnd, ANIM_TIMER);
        }
    });
}

/// 停止定时器并清理副屏普通状态栏动画状态。
pub(super) unsafe fn forget(hwnd: HWND) {
    KillTimer(hwnd, ANIM_TIMER);
    ANIMS.with_borrow_mut(|m| {
        m.remove(&(hwnd as isize));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_pos_moves_bar_off_all_four_edges() {
        let h_bar = [1920, 1032, 3840, 1080];
        assert_eq!(slide_pos(h_bar, Edge::Bottom, 1.0), (1920, 1032));
        assert_eq!(slide_pos(h_bar, Edge::Bottom, 0.0), (1920, 1080));
        assert_eq!(slide_pos(h_bar, Edge::Bottom, 0.5), (1920, 1056));

        let top_bar = [1920, 0, 3840, 48];
        assert_eq!(slide_pos(top_bar, Edge::Top, 1.0), (1920, 0));
        assert_eq!(slide_pos(top_bar, Edge::Top, 0.0), (1920, -48));
        assert_eq!(slide_pos(top_bar, Edge::Top, 0.5), (1920, -24));

        let left_bar = [1920, 0, 1980, 1080];
        assert_eq!(slide_pos(left_bar, Edge::Left, 1.0), (1920, 0));
        assert_eq!(slide_pos(left_bar, Edge::Left, 0.0), (1860, 0));
        assert_eq!(slide_pos(left_bar, Edge::Left, 0.5), (1890, 0));

        let right_bar = [3780, 0, 3840, 1080];
        assert_eq!(slide_pos(right_bar, Edge::Right, 1.0), (3780, 0));
        assert_eq!(slide_pos(right_bar, Edge::Right, 0.0), (3840, 0));
        assert_eq!(slide_pos(right_bar, Edge::Right, 0.5), (3810, 0));
    }

    #[test]
    fn hide_and_mid_flight_reveal_match_main_bar_timing() {
        let home = [1920, 1032, 3840, 1080];
        let mut a = BarAnim::new(home, Edge::Bottom, true);

        assert!(a.set_target(false, false, true, 1_000, 380.0, 240.0));
        assert!(!a.set_target(false, false, true, 1_050, 380.0, 240.0)); // 不重置 t0
        let mid = a.step(1_120, true).unwrap();
        assert!((mid.p - 0.5).abs() < 0.001);
        assert_eq!(mid.move_to, Some((1920, 1056)));
        assert!(!mid.show && !mid.raise && !mid.hide && !mid.finished);

        // 隐藏一半时鼠标回到边缘，从当前进度反向滑回，剩余时长为 0.5 * 380 = 190 ms。
        assert!(a.set_target(true, false, true, 1_120, 380.0, 240.0));
        let rev_mid = a.step(1_215, true).unwrap();
        assert!((rev_mid.p - 0.75).abs() < 0.001);
        assert!(!rev_mid.finished);
        let rev_end = a.step(1_310, true).unwrap();
        assert_eq!(rev_end.p, 1.0);
        assert_eq!(rev_end.move_to, Some((1920, 1032)));
        assert!(rev_end.invalidate && rev_end.finished && !rev_end.hide);
    }

    #[test]
    fn fullscreen_hide_finishes_hidden_and_never_raises() {
        let home = [1920, 1032, 3840, 1080];
        let mut a = BarAnim::new(home, Edge::Bottom, false);
        assert!(a.set_target(true, true, false, 1_000, 380.0, 240.0));
        let same_ms = a.step(1_000, false).unwrap();
        assert!(!same_ms.show && !same_ms.raise && same_ms.move_to.is_none());

        let shown = a.step(1_190, false).unwrap();
        assert!(shown.show && !shown.raise);

        assert!(a.set_target(false, true, true, 2_000, 380.0, 240.0));
        let done = a.step(2_240, true).unwrap();
        assert_eq!(done.p, 0.0);
        assert_eq!(done.move_to, Some((1920, 1080)));
        assert!(done.hide && done.finished && done.invalidate);
    }

    #[test]
    fn instant_mode_and_visibility_drift_self_heal() {
        let home = [1920, 1032, 3840, 1080];
        let mut a = BarAnim::new(home, Edge::Bottom, true);
        assert!(a.set_target(true, false, false, 1_000, 0.0, 0.0)); // 外部隐藏后自动修正
        assert_eq!(a.p, 0.0);
        let done = a.step(1_000, false).unwrap();
        assert_eq!(done.p, 1.0);
        assert!(done.show && done.raise && done.finished && !done.hide);
    }
}
