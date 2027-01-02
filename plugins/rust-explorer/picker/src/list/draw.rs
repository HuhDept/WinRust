//! The rows, painted like the explorer's details view (its ui/list_draw.rs).
use super::*;
use look::{focus_card, put};
use winrust_common::{paint::{fill, fill_rect_solid}, style::mix, tr}; // `fill` of the list is another

/// NM_CUSTOMDRAW of the list.
pub(super) unsafe fn list(v: &View, d: &NMLVCUSTOMDRAW) -> isize {
    let (dc, list) = (d.nmcd.hdc, d.nmcd.hdr.hwndFrom);
    match d.nmcd.dwDrawStage {
        CDDS_PREPAINT if IsRectEmpty(&d.nmcd.rc) == 0 => (CDRF_NOTIFYITEMDRAW|CDRF_NOTIFYPOSTPAINT) as isize, // empty: it only measures
        CDDS_ITEMPREPAINT => { row(v, list, dc, d.nmcd.dwItemSpec); CDRF_SKIPDEFAULT as isize }
        CDDS_POSTPAINT => { rest(v, list, dc); 0 }
        _ => 0,
    }
}

pub(super) unsafe fn bounds(list: HWND, i: usize) -> Option<RECT> {
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..Default::default() };
    (SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) != 0).then_some(r)
}

pub(super) const NAME: i32 = 44; // DIP, where the name begins: after the icon

unsafe fn row(v: &View, list: HWND, dc: HDC, i: usize) {
    let (l, s, mut client) = (v.look(), &v.list, RECT::default());
    let (c, px) = (l.c, |x: i32| l.px(x));
    let Some(r) = bounds(list, i) else { return };
    GetClientRect(list, &mut client);
    let line = RECT { left: 0, right: client.right, ..r };
    fill_rect_solid(dc, &line, c.list);
    let state = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED|LVIS_FOCUSED) as isize) as u32;
    let (sel, focus) = (state & LVIS_SELECTED != 0, GetFocus() == list);
    let (card, ink, dim) = c.row(c.list, sel, s.hot.get() == i as i32, focus);
    let gap = px(if s.compact.get() { 1 } else { 2 });
    let r = RECT { left: px(6), top: line.top+gap, right: client.right-px(6), bottom: line.bottom-gap };
    let outline = focus && state & LVIS_FOCUSED != 0 && (!sel || c.contrast) && s.marked();
    if outline { focus_card(dc, &l, r, card, px(10)); }
    else if card != c.list { fill(dc, r, card, px(10)); }
    if sel {
        let bar = if c.contrast { c.on_accent } else if focus { c.accent } else { c.dim };
        let left = r.left+if outline { px(4) } else { 0 };
        fill(dc, RECT { left, top: r.top+px(8), right: left+px(3), bottom: r.bottom-px(8) }, bar, px(3));
    }
    let edit = s.edit.get().filter(|e| e.1 == i);
    if let Some((_, _, at)) = edit { focus_card(dc, &l, RECT { left: at.left-px(6), top: at.top-px(3), right: at.right+px(6), bottom: at.bottom+px(3) }, c.pill, px(8)); }
    s.row(i, |row| {
        let icon = icons::of(v, row, true);
        if icon >= 0 { look::icon(dc, &l, icon, px(16), (r.top+r.bottom)/2); }
        let mut x = 0;
        for (k, w) in s.widths.get().into_iter().enumerate() {
            let at = RECT { left: x+px(10), right: x+w-px(8), ..r };
            x += w;
            match k {
                _ if w == 0 || k == 0 && edit.is_some() => {}
                0 => put(dc, l.text, &columns::cell(s, row, 0), RECT { left: px(NAME), ..at }, ink, DT_LEFT),
                3 => put(dc, l.small, &columns::cell(s, row, 3), RECT { right: x-px(columns::SIZE_RIGHT), ..at }, dim, DT_RIGHT),
                _ => put(dc, l.small, &columns::cell(s, row, k), at, dim, DT_LEFT),
            }
        }
    });
}

/// What is not a row: the space below the last one, where Windows draws lines of its own, the lines between the columns, and the words of an empty list.
unsafe fn rest(v: &View, list: HWND, dc: HDC) {
    let (l, s, mut client, mut top) = (v.look(), &v.list, RECT::default(), RECT::default());
    GetClientRect(list, &mut client);
    GetClientRect(SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND, &mut top);
    let n = s.shown.borrow().len();
    let below = if n == 0 { top.bottom } else { bounds(list, n-1).map_or(client.bottom, |r| r.bottom.max(top.bottom)) };
    if below < client.bottom { fill_rect_solid(dc, &RECT { top: below, ..client }, l.c.list); }
    let mut x = 0;
    for w in s.widths.get() {
        if w > 0 && x > 0 && n > 0 { fill_rect_solid(dc, &RECT { left: x-1, top: top.bottom, right: x, bottom: client.bottom }, l.c.line); }
        x += w;
    }
    if n > 0 { return; }
    let (middle, px) = (client.bottom/3, |x: i32| l.px(x));
    let glyph = if l.c.contrast { l.c.text } else { mix(l.c.list, l.c.dim, 0.5) };
    put(dc, l.big, "\u{E8B7}", RECT { top: middle-px(40), bottom: middle+px(10), ..client }, glyph, DT_CENTER);
    put(dc, l.text, empty(v), RECT { top: middle+px(14), bottom: middle+px(40), ..client }, l.c.dim, DT_CENTER);
}

/// What a list without rows says.
pub(crate) fn empty(v: &View) -> &'static str {
    if v.list.loading.get() { strings::loading() } else if v.list.left_out.get() {
        tr!("rust_explorer.nothing_found")
    } else {
        tr!("rust_explorer.this_folder_is_empty")
    }
}
