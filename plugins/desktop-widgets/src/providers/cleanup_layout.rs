//! Hit-testable geometry of the PC Boost card in all three sizes.

use winrust_common::widgets::Size;
use crate::theme::Ui;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    #[cfg(test)]
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    #[cfg(test)]
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    #[cfg(test)]
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Scan,
    Clean,
    Settings,
}

pub struct Layout {
    pub banner: Rect,
    pub gauge: (f32, f32, f32),
    pub banner_title: Rect,
    pub banner_sub: Option<Rect>,
    pub badge: (f32, f32, f32),
    pub title: Rect,
    pub rescan: (f32, f32, f32),
    pub set_link: Rect,
    pub helper: Option<Rect>,
    pub mem: Rect,
    pub tmp: Rect,
    pub status: Option<Rect>,
    pub boost: Rect,
}

pub fn layout(size: Size) -> Layout {
    match size {
        Size::One => Layout {
            banner: Rect::new(8.0, 4.0, 116.0, 22.0),
            gauge: (17.0, 15.0, 7.0),
            banner_title: Rect::new(26.0, 6.0, 94.0, 14.0),
            banner_sub: None,
            badge: (14.0, 36.5, 6.0),
            title: Rect::new(22.0, 28.0, 44.0, 17.0),
            rescan: (73.0, 36.5, 6.5),
            set_link: Rect::new(82.0, 28.0, 42.0, 17.0),
            helper: None,
            mem: Rect::new(8.0, 46.0, 56.0, 44.0),
            tmp: Rect::new(68.0, 46.0, 56.0, 44.0),
            status: Some(Rect::new(9.0, 90.0, 114.0, 14.0)),
            boost: Rect::new(8.0, 105.0, 116.0, 22.0),
        },
        Size::Wide => Layout {
            banner: Rect::new(14.0, 4.0, 248.0, 22.0),
            gauge: (24.0, 15.0, 7.5),
            banner_title: Rect::new(36.0, 7.0, 217.0, 14.0),
            banner_sub: None,
            badge: (20.0, 37.5, 7.0),
            title: Rect::new(31.0, 28.0, 76.0, 19.0),
            rescan: (115.0, 37.5, 8.0),
            set_link: Rect::new(134.0, 28.0, 128.0, 19.0),
            helper: Some(Rect::new(14.0, 47.0, 248.0, 13.0)),
            mem: Rect::new(14.0, 61.0, 120.0, 41.0),
            tmp: Rect::new(142.0, 61.0, 120.0, 41.0),
            status: None,
            boost: Rect::new(14.0, 104.0, 248.0, 23.0),
        },
        Size::Tall => Layout {
            banner: Rect::new(14.0, 12.0, 248.0, 44.0),
            gauge: (32.0, 34.0, 12.0),
            banner_title: Rect::new(48.0, 15.0, 212.0, 15.0),
            banner_sub: Some(Rect::new(48.0, 31.0, 212.0, 13.0)),
            badge: (24.0, 69.0, 8.5),
            title: Rect::new(36.0, 57.0, 76.0, 24.0),
            rescan: (123.0, 69.0, 9.5),
            set_link: Rect::new(136.0, 57.0, 126.0, 24.0),
            helper: Some(Rect::new(16.0, 81.0, 244.0, 14.0)),
            mem: Rect::new(14.0, 100.0, 120.0, 86.0),
            tmp: Rect::new(142.0, 100.0, 120.0, 86.0),
            status: Some(Rect::new(16.0, 190.0, 244.0, 17.0)),
            boost: Rect::new(14.0, 214.0, 248.0, 44.0),
        },
    }
}

pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<Hit> {
    let l = layout(ui.size);
    if l.banner.contains(x, y) || l.set_link.contains(x, y) {
        return Some(Hit::Settings);
    }
    let (sx, sy, sr) = l.rescan;
    let (dx, dy) = (x - sx, y - sy);
    if dx * dx + dy * dy <= (sr + 2.0) * (sr + 2.0) {
        return Some(Hit::Scan);
    }
    if l.boost.contains(x, y) {
        return Some(Hit::Clean);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::widgets::Kind;

    fn ui(size: Size) -> Ui {
        let (w, h) = crate::geom::window_px(size, 96);
        Ui::new(Kind::Cleanup, size, 96, w, h)
    }

    #[test]
    fn boost_scan_and_smart_boost_areas_are_hit_testable() {
        for size in [Size::One, Size::Wide, Size::Tall] {
            let u = ui(size);
            let l = layout(size);
            let (bx, by) = l.boost.center();
            assert_eq!(hit(&u, bx, by), Some(Hit::Clean));
            assert_eq!(hit(&u, l.rescan.0, l.rescan.1), Some(Hit::Scan));
            let (nx, ny) = l.banner.center();
            assert_eq!(hit(&u, nx, ny), Some(Hit::Settings));
            let (lx, ly) = l.set_link.center();
            assert_eq!(hit(&u, lx, ly), Some(Hit::Settings));
            assert_eq!(hit(&u, 0.0, 0.0), None);
        }
    }

    #[test]
    fn card_parts_stay_inside_each_size() {
        for size in [Size::One, Size::Wide, Size::Tall] {
            let u = ui(size);
            let l = layout(size);
            for r in [l.banner, l.title, l.set_link, l.mem, l.tmp, l.boost] {
                assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= u.cw + 0.01 && r.bottom() <= u.ch + 0.01, "{size:?}: {r:?}");
            }
            if let Some(r) = l.helper {
                assert!(r.right() <= u.cw && r.bottom() <= u.ch);
            }
            if let Some(r) = l.status {
                assert!(r.right() <= u.cw && r.bottom() <= u.ch);
            }
            assert!(l.mem.right() <= l.tmp.x);
            assert!(l.title.right() <= l.rescan.0 - l.rescan.2);
            assert!(l.rescan.0 + l.rescan.2 <= l.set_link.x + 0.01);
        }
    }
}
