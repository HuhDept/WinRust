//! Where the parts of the window are, in pixels of its client area. Pure.
use windows_sys::Win32::Foundation::RECT;

pub(crate) const MIN: (i32, i32) = (680, 440); // DIP, of the whole window
pub(crate) const START: (i32, i32) = (1040, 700);

/// Pixels the texts need, which depends on the language and the font.
#[derive(Clone, Copy, Default)]
pub(crate) struct Texts { pub(crate) new: i32, pub(crate) name: i32, pub(crate) native: i32, pub(crate) ok: i32, pub(crate) cancel: i32 }

#[derive(Clone, Copy, Default)]
pub(crate) struct Parts {
    pub(crate) back: RECT,
    pub(crate) forward: RECT,
    pub(crate) up: RECT,
    pub(crate) refresh: RECT,
    pub(crate) new: RECT, // folders only
    pub(crate) address: RECT,
    pub(crate) search: RECT,
    pub(crate) places: RECT,
    pub(crate) list: RECT,
    pub(crate) label: RECT,
    pub(crate) name: RECT,
    pub(crate) types: RECT, // files only
    pub(crate) native: RECT,
    pub(crate) status: RECT,
    pub(crate) ok: RECT,
    pub(crate) cancel: RECT,
    /// 1 px lines: under the toolbar, right of the pane, over the footer.
    pub(crate) lines: [RECT; 3],
}

const fn at(x: i32, y: i32, w: i32, h: i32) -> RECT { RECT { left: x, top: y, right: x+w, bottom: y+h } }

pub(crate) fn parts((w, h): (i32, i32), px: impl Fn(i32) -> i32, folders: bool, t: Texts) -> Parts {
    let (edge, gap, tool) = (px(12), px(8), px(36));
    let mut p = Parts::default();

    let y = px(8);
    let mut x = edge;
    for r in [&mut p.back, &mut p.forward, &mut p.up, &mut p.refresh] {
        *r = at(x, y, tool, tool);
        x += tool+px(4);
    }
    if folders {
        p.new = at(x+px(2), y, t.new, tool);
        x = p.new.right+px(4);
    }
    x += px(4);
    let search = (w/4).clamp(px(if folders { 150 } else { 200 }), px(260));
    p.search = at(w-edge-search, y, search, tool);
    p.address = at(x, y, (p.search.left-gap-x).max(px(80)), tool);

    let (top, foot) = (px(52), h-px(104));
    let pane = if w < px(760) { px(204) } else { px(232) };
    p.lines = [at(0, top, w, 1), at(pane, top+1, 1, foot-top-1), at(0, foot, w, 1)];
    p.places = at(0, top+1, pane, foot-top-1);
    p.list = at(pane+1, top+1, w-pane-1, foot-top-1);

    let y = foot+px(13);
    let types = if folders { 0 } else { (w/4).clamp(px(170), px(280)) };
    p.label = at(edge+px(2), y, t.name, tool);
    p.types = at(w-edge-types, y, types, tool);
    let end = if folders { w-edge } else { p.types.left-gap };
    p.name = at(p.label.right+gap, y, end-p.label.right-gap, tool);

    let (y, tall) = (foot+px(60), px(32));
    p.cancel = at(w-edge-t.cancel.max(px(96)), y, t.cancel.max(px(96)), tall);
    p.ok = at(p.cancel.left-gap-t.ok.max(px(110)), y, t.ok.max(px(110)), tall);
    p.native = at(edge, y, t.native, tall);
    let left = p.native.right+px(14);
    p.status = at(left, y, (p.ok.left-px(14)-left).max(0), tall);
    p
}

/// Where a text field of the height `line` sits inside its rounded box, after `lead` pixels for a glyph.
pub(crate) fn field(r: RECT, lead: i32, line: i32, px: impl Fn(i32) -> i32) -> RECT {
    let top = (r.top+r.bottom-line)/2;
    at(r.left+px(12)+lead, top, (r.right-r.left-px(24)-lead).max(1), line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps_or_leaves_the_window_at_any_size_and_scale() {
        for dpi in [96, 120, 144, 192, 240] {
            let px = |x: i32| (x*dpi+48)/96;
            // the longest labels: Russian and French
            let t = Texts { new: px(170), name: px(110), native: px(200), ok: px(190), cancel: px(100) };
            for (w, h) in [(MIN.0-16, MIN.1-40), (759, 600), (760, 600), START, (1900, 1000)].map(|(w, h)| (px(w), px(h))) {
                for folders in [true, false] {
                    let p = parts((w, h), px, folders, t);
                    let mut all = vec![p.back, p.forward, p.up, p.refresh, p.address, p.search, p.places, p.list, p.label, p.name, p.native, p.status, p.ok, p.cancel];
                    all.push(if folders { p.new } else { p.types });
                    for (i, a) in all.iter().enumerate() {
                        let what = format!("part {i} at {dpi} dpi, {w}x{h}, folders {folders}: {} {} {} {}", a.left, a.top, a.right, a.bottom);
                        assert!(a.left >= 0 && a.top >= 0 && a.right <= w && a.bottom <= h, "outside: {what}");
                        assert!(a.right >= a.left && a.bottom > a.top, "no room: {what}");
                        for b in &all[i+1..] {
                            assert!(a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top, "overlap: {what} and {} {}", b.left, b.top);
                        }
                    }
                }
            }
        }
    }
}
