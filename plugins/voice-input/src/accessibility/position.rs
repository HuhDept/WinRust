use super::*;

pub fn fit_to_monitor(x: i32, y: i32, width: i32, height: i32, bounds: Option<Rect>) -> (i32, i32) {
    unsafe {
        let anchor = bounds.map_or(Point { x, y }, |b| Point {
            x: b.left + (b.right - b.left) / 2,
            y: b.top,
        });
        let monitor = MonitorFromPoint(anchor, 2);
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        if monitor == 0 || GetMonitorInfoW(monitor, &mut info) == 0 {
            return (x, y);
        }
        let r = info.work;
        let x = if x + width > r.right {
            bounds.map_or(r.right - width, |b| b.right - width - 4)
        } else {
            x
        };
        (
            x.clamp(r.left, (r.right - width).max(r.left)),
            y.clamp(r.top, (r.bottom - height).max(r.top)),
        )
    }
}
