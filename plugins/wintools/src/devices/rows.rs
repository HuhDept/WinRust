//! The tree, painted by hand: a sign and a count per class, whole rows that light up, a dot at a device with a problem.
use super::{CLASSES, DEVS, ctl_h, details, icons, list::COMPUTER, properties, selected_param};
use crate::{anim::mix, draw, gui::*, theme::ui_font};
use windows_sys::Win32::Graphics::Gdi::*;
use winrust_common::style::{self, pal};

const INDENT: i32 = 24;
const TVS_EX_DOUBLEBUFFER: usize = 4;

pub(super) fn create(h: HWND) -> HWND {
    let tree = ctl(h, "SysTreeView32", "", WS_TABSTOP | TVS_HASBUTTONS | TVS_LINESATROOT | TVS_SHOWSELALWAYS | TVS_FULLROWSELECT | TVS_TRACKSELECT | TVS_NOHSCROLL, 0, 1);
    send(tree, TVM_SETEXTENDEDSTYLE, TVS_EX_DOUBLEBUFFER, TVS_EX_DOUBLEBUFFER as isize);
    send(tree, TVM_SETITEMHEIGHT, (px(30) & !1) as usize, 0); // the control wants an even height
    send(tree, TVM_SETINDENT, px(INDENT) as usize, 0);
    tree
}

/// The height of the rows that fit whole into `cy`.
pub(super) fn whole(cy: i32) -> i32 {
    let row = send(ctl_h(0), TVM_GETITEMHEIGHT, 0, 0).max(1) as i32;
    cy / row * row
}

struct Row {
    glyph: &'static str,
    name: String,
    right: String,
    dot: Option<u32>,
    faint: bool,
}

fn row(param: isize) -> Option<Row> {
    if param == COMPUTER {
        let count = DEVS.with_borrow(|v| v.len());
        return Some(Row { glyph: icons::COMPUTER, name: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into()), right: count.to_string(), dot: None, faint: false });
    }
    if param < 0 {
        return CLASSES.with_borrow(|v| v.get((-1 - param) as usize).map(|c| Row { glyph: c.glyph, name: c.name.clone(), right: c.count.to_string(), dot: if c.bad { Some(style::WARN) } else { c.off.then_some(pal().dim) }, faint: false }));
    }
    DEVS.with_borrow(|v| v.get(param as usize).map(|d| Row { glyph: "", name: d.name.clone(), right: String::new(), dot: details::colour(d).filter(|_| d.problem != 0), faint: d.absent }))
}

fn paint(c: &NMTVCUSTOMDRAW) {
    let Some(row) = row(c.nmcd.lItemlParam) else { return };
    let (p, r, dc) = (pal(), c.nmcd.rc, c.nmcd.hdc);
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    let item = c.nmcd.dwItemSpec as HTREEITEM;
    let (picked, hot) = (c.nmcd.uItemState & CDIS_SELECTED != 0, c.nmcd.uItemState & CDIS_HOT != 0);
    draw::fill(dc, &r, p.bg);
    if picked || hot {
        let body = RECT { top: r.top + 1, bottom: r.bottom - 1, ..r };
        draw::round(dc, &body, if style::style().square() { 0 } else { px(12) }, if picked { p.active } else { p.hover }, None);
        if picked {
            draw::fill(dc, &RECT { left: r.left, right: r.left + px(3), top: r.top + px(8), bottom: r.bottom - px(8) }, p.accent);
        }
    }
    let mut x = r.left + px(INDENT) * c.iLevel;
    if c.iLevel == 0 && c.nmcd.lItemlParam != COMPUTER {
        let open = send(ctl_h(0), TVM_GETITEMSTATE, item as usize, TVIS_EXPANDED as isize) as u32 & TVIS_EXPANDED != 0;
        draw::glyph(dc, unsafe { winrust_common::pointing(dc, if open { "\u{E70D}" } else { "\u{E76C}" }) }, RECT { left: x, right: x + px(INDENT), ..r }, p.dim, 7);
    }
    x += px(INDENT);
    if !row.glyph.is_empty() {
        draw::glyph(dc, row.glyph, RECT { left: x, right: x + px(20), ..r }, if picked { p.accent } else { mix(p.dim, p.text, 0.4) }, 11);
    }
    x += px(28);
    unsafe { SelectObject(dc, ui_font()) };
    let line = |s: &str, r: RECT, colour: u32, side: u32| unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        winrust_common::dwrite::draw_text(dc, s, r, colour, side | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    };
    let mut right = r.right - px(10);
    if !row.right.is_empty() {
        line(&row.right, RECT { left: right - px(40), right, ..r }, p.dim, DT_RIGHT);
        right -= px(44);
    }
    if let Some(colour) = row.dot {
        dot(dc, right - px(8), (r.top + r.bottom) / 2, colour);
        right -= px(18);
    }
    line(&row.name, RECT { left: x, right: right - px(4), ..r }, if row.faint { p.dim } else { p.text }, DT_LEFT);
}

/// A round mark with its left edge at `x`, around the height `y`.
pub(super) fn dot(dc: HDC, x: i32, y: i32, colour: u32) {
    let r = px(4);
    draw::round(dc, &RECT { left: x, right: x + 2 * r, top: y - r, bottom: y + r }, 2 * r, colour, None);
}

/// Opens or closes the class under the pointer; false when there is none, or its arrow was hit, which the control does itself.
fn toggle(tree: HWND) -> bool {
    let mut hit: TVHITTESTINFO = unsafe { std::mem::zeroed() };
    unsafe {
        GetCursorPos(&mut hit.pt);
        ScreenToClient(tree, &mut hit.pt);
    }
    let item = send(tree, TVM_HITTEST, 0, &mut hit as *mut _ as isize) as HTREEITEM;
    let on_row = hit.flags & (TVHT_ONITEM | TVHT_ONITEMRIGHT) != 0;
    if item == 0 || !on_row || tree_param(tree, item).is_none_or(|p| p >= 0 || p == COMPUTER) {
        return false;
    }
    send(tree, TVM_EXPAND, TVE_TOGGLE as usize, item);
    true
}

pub(super) fn notify(h: HWND, lp: LPARAM) -> LRESULT {
    let tree = ctl_h(0);
    match notification(lp) {
        (1, NM_CUSTOMDRAW) => {
            let c = unsafe { &*(lp as *const NMTVCUSTOMDRAW) };
            match c.nmcd.dwDrawStage {
                CDDS_PREPAINT => return CDRF_NOTIFYITEMDRAW as LRESULT,
                CDDS_ITEMPREPAINT => {
                    paint(c);
                    return CDRF_SKIPDEFAULT as LRESULT;
                }
                _ => {}
            }
        }
        (1, TVN_SELCHANGEDW) => details::update(),
        (1, NM_CLICK) => {
            toggle(tree);
        }
        // the first click has opened or closed the class already: 1 keeps the control from undoing it
        (1, NM_DBLCLK) => {
            if selected_param().is_some_and(|p| p >= 0) {
                properties::open(h);
            }
            return 1;
        }
        _ => {}
    }
    0
}
