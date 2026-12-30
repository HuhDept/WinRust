//! Short choices side by side, on the Oxid glass: the drop lies on the chosen one. What does not fit stays a drop-down list.

use super::values::{value, Value};
use super::*;
use std::rc::Rc;

const MOST: usize = 4;
pub(super) const HEIGHT: i32 = 34;

/// The names a row offers side by side, how wide the widest is (device px), and which is chosen.
#[derive(Clone)]
pub(super) struct Names { list: Rc<(Vec<String>, i32)>, cur: Option<usize> }

/// Values that may be a slip of the mouse away. Never what changes the screen or picks a device: those need care, or can
/// change while one looks.
pub(super) fn may(op: Op) -> bool {
    matches!(op, Op::Look(_) | Op::BarOpt(_) | Op::PictureFit | Op::Night | Op::Plan | Op::PowerMode | Op::Screen | Op::Sleep | Op::Lid { .. } | Op::SaverAt)
}

/// The names of row `i`, if they are few enough.
pub(super) fn names(mem: HDC, a: &App, i: usize, op: Op, t: &Theme) -> Option<Names> {
    if !t.liquid || !may(op) { return None; }
    // kept with the row's other values, under a number no row has
    match value(usize::MAX / 2 + i, || Value::Names(choices(op).filter(|(n, _)| (2..=MOST).contains(&n.len())).map(|(n, cur)| {
        let wide = n.iter().map(|s| unsafe { text_width(mem, a.fonts[0], s) }).max().unwrap_or(0);
        Names { list: Rc::new((n, wide)), cur }
    }))) {
        Value::Names(n) => n,
        _ => None,
    }
}

/// Where `n` names, the widest `wide` px, go at the right end of `inner`, with room for the row's own `label` px.
pub(super) fn place(inner: RECT, n: usize, wide: i32, label: i32, p: &dyn Fn(i32) -> i32) -> Option<RECT> {
    let w = n as i32 * (wide + p(26)).max(p(64));
    let (room, cy) = (inner.right + p(6) - inner.left, (inner.top + inner.bottom) / 2);
    (w <= room * 13 / 20 && label + p(20) + w <= room).then(|| RECT { left: inner.right + p(6) - w, right: inner.right + p(6), top: cy - p(HEIGHT) / 2, bottom: cy - p(HEIGHT) / 2 + p(HEIGHT) })
}

pub(super) unsafe fn paint(mem: HDC, ink: &mut Ink, a: &App, t: &Theme, i: usize, r: RECT, names: &Names) {
    let list = &names.list.0;
    unsafe { glass::with_canvas(mem, |g| glass::drops::choice(g, r, list.len(), names.cur, t, a.dpi, i)) };
    let (w, n) = (r.right - r.left, list.len() as i32);
    for (j, s) in list.iter().enumerate() {
        let c = RECT { left: r.left + w * j as i32 / n, right: r.left + w * (j as i32 + 1) / n, ..r };
        ink.body(14.0, s, c, if names.cur == Some(j) { t.fg } else { mix(t.dim, t.fg, 0.35) }, DT_CENTER);
    }
}

impl Names { pub(super) fn size(&self) -> (usize, i32) { (self.list.0.len(), self.list.1) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_needs_care_is_side_by_side() {
        for op in [Op::Res, Op::Hz, Op::Scale, Op::Orient, Op::Monitor, Op::Topology, Op::OutDev, Op::InDev, Op::AppOut(1), Op::PictureScreen, Op::LiveScreen, Op::DnsAdapter, Op::DnsPreset, Op::UiLang] {
            assert!(!may(op));
        }
        assert!(may(Op::PowerMode) && may(Op::Look(0)) && may(Op::BarOpt(1)));
    }

    #[test]
    fn names_that_do_not_fit_stay_a_list() {
        for dpi in [96, 120, 144, 192] {
            let p = |v: i32| v * dpi / 96;
            let inner = RECT { left: p(100), top: 0, right: p(700), bottom: p(ROW_H) };
            let r = place(inner, 3, p(60), p(150), &p).unwrap();
            assert!(r.left >= inner.left + p(150) && r.right <= inner.right + p(6) && r.top >= 0 && r.bottom <= inner.bottom);
            assert!(place(inner, 3, p(60), p(360), &p).is_none(), "the label needs the room");
            assert!(place(inner, 4, p(120), p(20), &p).is_none(), "too wide");
        }
    }
}
