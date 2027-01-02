use super::*;

pub fn fit_to_monitor(f: &Focused, width: i32, height: i32) -> Option<(i32, i32)> {
    unsafe {
        let hwnd = f.target.0;
        let field = f.bounds.filter(|b| b.left < b.right && b.top < b.bottom);
        let anchor = if let Some(b) = field {
            Point { x: b.left.midpoint(b.right), y: b.top.midpoint(b.bottom) }
        } else {
            let mut g = GuiInfo {
                cbSize: std::mem::size_of::<GuiInfo>() as u32,
                ..Default::default()
            };
            let tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            let mut r = Rect::default();
            if tid != 0 && GetGUIThreadInfo(tid, &mut g) != 0 && !g.hwndCaret.is_null() {
                let mut pt = Point { x: g.rcCaret.right, y: g.rcCaret.bottom };
                if ClientToScreen(g.hwndCaret as Handle, &mut pt) == 0 {
                    return None;
                }
                pt
            } else if GetWindowRect(hwnd, &mut r) != 0 {
                Point { x: r.right - width, y: r.top + height }
            } else {
                return None;
            }
        };
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        let fallback = (anchor.x, anchor.y);
        let monitor = MonitorFromPoint(anchor, 2);
        if monitor == 0 || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        fit(field, fallback, width, height, info.work, &f.protected)
    }
}

fn fit(field: Option<Rect>, fallback: (i32, i32), w: i32, h: i32, work: Rect,
    protected: &[Rect]) -> Option<(i32, i32)>
{
    if w <= 0 || h <= 0 || work.right - work.left < w || work.bottom - work.top < h {
        return None;
    }
    let gap = (w / 10).max(1);
    let (x, y) = fallback;
    let b = field.unwrap_or(Rect { left: x, right: x, top: y, bottom: y });
    let mut xs = vec![b.right - w, b.left, b.right + gap, b.left - w - gap];
    let mut ys = vec![b.top - h - gap, b.bottom + gap, b.top, b.bottom - h];
    if field.is_none() {
        xs.insert(0, x + gap);
        ys.insert(0, y + gap);
    }
    // Obstacle edges also cover narrow gaps between neighboring controls.
    for r in protected.iter().chain(field.iter()) {
        xs.extend([r.left - w - gap, r.right + gap]);
        ys.extend([r.top - h - gap, r.bottom + gap]);
    }
    let mut best = None;
    for y in ys {
        let y = y.clamp(work.top, work.bottom - h);
        for &x in &xs {
            let x = x.clamp(work.left, work.right - w);
            if protected.iter().chain(field.iter()).any(|r|
                x < r.right + gap && x + w > r.left - gap
                    && y < r.bottom + gap && y + h > r.top - gap)
            {
                continue;
            }
            let dx = (b.left - x - w).max(x - b.right).max(0);
            let dy = (b.top - y - h).max(y - b.bottom).max(0);
            let distance = dx.max(gap) + dy.max(gap);
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, (x, y)));
            }
        }
    }
    best.map(|(_, point)| point)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_actions() {
        let field = Rect { left: 50, top: 550, right: 700, bottom: 590 };
        let action = Rect { left: 700, top: 540, right: 760, bottom: 600 };
        for right in [720, 800] {
            let work = Rect { left: 0, top: 0, right, bottom: 600 };
            let (x,y) = fit(Some(field), (0,0), 40, 36, work, &[action]).unwrap();
            assert!(y + 36 <= 550 || x + 40 <= 50 || x >= 760, "{x},{y}");
            assert!(x + 40 <= 700 || y + 36 <= 540 || x >= 760);
            assert!(x >= 0 && x + 40 <= right && y >= 0 && y + 36 <= 600);
        }
    }

    #[test]
    fn scaled_top_edge_and_blocked_alternative() {
        let work = Rect { left: -1200, top: -300, right: 0, bottom: 600 };
        let field = Rect { left: -800, top: -300, right: 0, bottom: -240 };
        let below = Rect { left: -800, top: -240, right: 0, bottom: 0 };
        let (x, y) = fit(Some(field), (0,0), 80, 72, work, &[below]).unwrap();
        assert!(x >= -1200 && x + 80 <= -800 && y >= -300 && y + 72 <= 600);
        assert!(fit(Some(work), (0,0), 80, 72, work, &[]).is_none());
    }

    #[test]
    fn missing_bounds_use_current_anchor() {
        let work = Rect { left: 0, top: 0, right: 800, bottom: 600 };
        assert_eq!(fit(None, (795,590), 40, 36, work, &[]), Some((760,564)));
        assert_eq!(fit(None, (30,60), 40, 36, work, &[]), Some((34,64)));
    }
}
