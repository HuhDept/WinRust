//! One geometry for painting, paging and dragging the navigation list.
use super::*;
use winrust_common::scrollbar::{Bar, Press};

pub(super) fn bar(list: &[Entry], ch: i32, dpi: i32) -> Bar {
    let p = |v: i32| v * dpi / 96;
    let height = ch * 96 / dpi.max(1);
    let top = p(NAV_TOP);
    Bar {
        top,
        len: ch - p(FOOT) - p(tokens::nav::FOOTER_GAP) - top,
        page: height - NAV_TOP - FOOT - tokens::nav::FOOTER_GAP,
        max: max_scroll(list, height),
        min_thumb: p(24),
    }
}

/// Only a thumb grab needs mouse capture. A click beside it moves one page.
pub(crate) fn press_track(a: &mut App, ch: i32, y: i32) -> bool {
    let track = bar(&entries(&a.pages, &a.nav_query), ch, a.dpi);
    a.nav_hover = None;
    match track.press(a.nav_scroll, y) {
        Some(Press::Grab(grab)) => { a.nav_thumb = Some(grab); true }
        Some(Press::Page(to)) => { a.nav_scroll = to; false }
        None => false,
    }
}

pub(crate) fn drag_thumb(a: &mut App, ch: i32, y: i32) -> bool {
    let Some(grab) = a.nav_thumb else { return false };
    let track = bar(&entries(&a.pages, &a.nav_query), ch, a.dpi);
    a.nav_scroll = track.drag(grab, y);
    true
}

pub(super) unsafe fn paint(g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics, a: &App, t: &Theme, track: Bar) {
    let Some((top, bottom)) = track.thumb(a.nav_scroll) else { return };
    let thumb = chrome::scroll_indicator(SIDE * a.dpi / 96, top, bottom, a.dpi);
    let color = if a.nav_thumb.is_some() || a.nav_hover == Some(Nav::Track) { t.dim } else { t.track() };
    unsafe { glass::fill_rounded_on(g, thumb, color, 1.0, if t.square { 0 } else { thumb.right - thumb.left }); }
}
