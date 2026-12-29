//! The columns: their names, what a row says in each, how wide they are, and the header.
use super::*;
use look::put;
use winrust_common::{backbuf::BackBuffer, file_text::{free_text, friendly_date, size_text}, paint::fill_rect_solid, tr, type_name::type_text};

const PAD: i32 = 10; // DIP before a text
const NAME: i32 = 220; // what the name has at least
pub(super) const SIZE_RIGHT: i32 = 16; // after a size, which ends inside the card

/// Folders are chosen by name and date alone.
pub(super) fn count(v: &View) -> usize { if v.folders { 2 } else { 4 } }

pub(super) fn label(v: &View, column: usize) -> &'static str {
    match column {
        0 => tr!("rust_explorer.name_3"),
        1 if v.list.drives.get() => tr!("rust_explorer.free_space"),
        1 => tr!("rust_explorer.date_modified_3"),
        2 => tr!("rust_explorer.type_2"),
        _ => tr!("rust_explorer.size_3"),
    }
}

/// Made for the rows on screen, never for all.
pub(super) fn cell(s: &List, r: &Row, column: usize) -> String {
    match (&r.drive, column) {
        (Some(d), 0) => d.title.clone(),
        (Some(d), 1) => d.cap.map_or_else(String::new, free_text),
        (Some(d), 2) => d.kind.into(),
        (Some(d), _) => d.cap.map_or_else(String::new, |c| size_text(c.1)),
        (None, 0) => r.name.clone(),
        (None, 1) => friendly_date(r.time, s.dates.get()),
        (None, 2) => type_text(&r.name, r.dir),
        _ if r.dir => String::new(),
        _ if s.kb.get() => format!("{} KB", r.size.div_ceil(1024)),
        _ => size_text(r.size),
    }
}

/// Names the columns and measures how wide the ones after the name want to be.
pub(super) unsafe fn dress(v: &View) {
    let (l, s, list) = (v.look(), &v.list, v.control(LIST));
    let mut wish = [0; 3];
    for k in 0..count(v) {
        let text = w(label(v, k));
        let c = LVCOLUMNW { mask: LVCF_TEXT, pszText: text.as_ptr() as _, ..Default::default() };
        SendMessageW(list, LVM_SETCOLUMNW, k, &c as *const _ as isize);
        if k == 0 { continue; }
        let texts = s.rows.borrow().iter().filter(|r| r.drive.is_some()).map(|r| l.width(l.small, &cell(s, r, k))).max().unwrap_or(0);
        wish[k-1] = l.px([150, 150, 90][k-1]).max(l.width(l.sorted, &format!("{}  ↓", label(v, k)))+l.px(2*PAD+4)).max(texts+l.px(2*PAD+4));
    }
    s.wish.set(wish);
}

/// Name takes what the others leave of `room`, and they go, the type first and the date last, before it gets less than `least`.
fn widths(room: i32, mut wish: [i32; 3], least: i32) -> [i32; 4] {
    for k in [1, 2, 0] { if room-wish.iter().sum::<i32>() < least { wish[k] = 0; } }
    [(room-wish.iter().sum::<i32>()).max(0), wish[0], wish[1], wish[2]]
}

/// The columns fill the list up to where the scroll bar is or would be: they stay where they are when a search makes it come and go, and there
/// is never anything to scroll sideways.
pub(crate) unsafe fn fit(v: &View) {
    let (l, list, mut r) = (v.look(), v.control(LIST), RECT::default());
    GetWindowRect(list, &mut r);
    let room = r.right-r.left-l.px(18).max(GetSystemMetrics(SM_CXVSCROLL)+1);
    if room > 0 { apply(v, list, widths(room, v.list.wish.get(), l.px(NAME))); }
}

unsafe fn apply(v: &View, list: HWND, new: [i32; 4]) {
    if v.list.widths.replace(new) == new { return; }
    v.list.sizing.set(true);
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    // the name first makes room and last takes what is left: for a moment too wide, and the list would show a bar to scroll sideways
    for (k, w) in std::iter::once((0, 0)).chain((1..count(v)).map(|k| (k, new[k]))).chain([(0, new[0])]) { SendMessageW(list, LVM_SETCOLUMNWIDTH, k, w as isize); }
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    v.list.sizing.set(false);
    repaint(list);
}

/// The rows and the header.
pub(super) unsafe fn repaint(list: HWND) { RedrawWindow(list, null(), null_mut(), RDW_INVALIDATE|RDW_ALLCHILDREN); }

/// What the header tells the list, or None: Windows decides. No column gets a width but from `apply`: a divider moves between its two columns.
pub(super) unsafe fn header(v: &View, list: HWND, n: *const NMHDR) -> Option<isize> {
    let s = &v.list;
    if (*n).code == NM_CUSTOMDRAW { return Some(draw(v, &*(n as *const NMCUSTOMDRAW))); }
    if s.sizing.get() || !matches!((*n).code, HDN_BEGINTRACKW | HDN_ITEMCHANGINGW | HDN_DIVIDERDBLCLICKW) { return None; }
    let (n, mut now) = (&*(n as *const NMHEADERW), s.widths.get());
    let k = n.iItem as usize;
    let next = (k+1..count(v)).find(|&next| now[next] > 0 && now[k] > 0);
    match n.hdr.code {
        HDN_BEGINTRACKW => return next.is_none().then_some(1),
        HDN_ITEMCHANGINGW if n.pitem.is_null() || (*n.pitem).mask & HDI_WIDTH == 0 => return None,
        HDN_ITEMCHANGINGW => if let Some(next) = next {
            let (l, both) = (v.look(), now[k]+now[next]);
            now[k] = (*n.pitem).cxy.min(both-l.px(60)).max(l.px(if k == 0 { NAME } else { 60 }));
            now[next] = both-now[k];
            let mut wish = s.wish.get();
            for k in [k, next] { if k > 0 { wish[k-1] = now[k]; } }
            s.wish.set(wish);
            apply(v, list, now);
        },
        _ => {}
    }
    Some(1)
}

unsafe fn draw(v: &View, d: &NMCUSTOMDRAW) -> isize {
    let (l, dc) = (v.look(), d.hdc);
    let clear = |r: RECT| {
        fill_rect_solid(dc, &r, l.c.bg);
        fill_rect_solid(dc, &RECT { top: r.bottom-1, ..r }, l.c.line);
    };
    match d.dwDrawStage {
        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW|CDRF_NOTIFYPOSTPAINT) as isize,
        CDDS_POSTPAINT => { // the theme has painted its own colour after the last column
            let mut r = RECT::default();
            GetClientRect(d.hdr.hwndFrom, &mut r);
            clear(RECT { left: v.list.widths.get().iter().sum(), ..r });
            0
        }
        CDDS_ITEMPREPAINT => {
            let (r, k) = (d.rc, d.dwItemSpec);
            clear(r);
            if v.list.widths.get()[k.min(3)..].iter().skip(1).any(|&w| w > 0) && r.right > r.left {
                fill_rect_solid(dc, &RECT { left: r.right-1, top: r.top+l.px(6), right: r.right, bottom: r.bottom-l.px(6) }, l.c.line);
            }
            let (column, down) = order(v);
            let on = column == k;
            let arrow = if !on { "" } else if down { "  ↓" } else { "  ↑" };
            let (font, ink) = (if on { l.sorted } else { l.small }, if on || d.uItemState & CDIS_HOT != 0 { l.c.text } else { l.c.dim });
            let (right, side) = if k == 3 { (SIZE_RIGHT, DT_RIGHT) } else { (4, DT_LEFT) };
            put(dc, font, &format!("{}{arrow}", label(v, k)), RECT { left: r.left+l.px(PAD), right: r.right-l.px(right), ..r }, ink, side);
            CDRF_SKIPDEFAULT as isize
        }
        _ => 0,
    }
}

/// The header clears itself and then draws its titles, which flickers while its size changes: it goes through a picture.
pub(super) unsafe extern "system" fn header_proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let (mut ps, mut r) = (PAINTSTRUCT::default(), RECT::default());
            GetClientRect(h, &mut r);
            let wdc = BeginPaint(h, &mut ps);
            let dc = FRAME.with(|f| f.get(wdc, r.right, r.bottom));
            if !dc.is_null() {
                below(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
                FRAME.with(|f| f.show(wdc, &r));
            }
            EndPaint(h, &ps);
            return 0;
        }
        _ => {}
    }
    below(h, m, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_fill_the_list_and_go_before_the_name_gets_short() {
        for (room, want) in [(1200, [810, 150, 150, 90]), (610, [220, 150, 150, 90]), (609, [369, 150, 0, 90]), (459, [309, 150, 0, 0]), (369, [369, 0, 0, 0]), (0, [0; 4])] {
            assert_eq!(widths(room, [150, 150, 90], 220), want);
        }
        assert_eq!(widths(400, [150, 0, 0], 220), [250, 150, 0, 0], "folders have two columns");
    }
}
