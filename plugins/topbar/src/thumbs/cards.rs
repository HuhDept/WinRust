//! Window card painting for Alt+Tab switcher and taskbar hover previews.

use super::*;
use super::icons::{Thumbnail, card_icon};

/// The card being dragged in the desktops view. Until `moved`, the card rests at its place and only shows the press
/// feedback (`lift`, 0..1). Once moved, the resting card becomes a faint silhouette and the ghost is painted at `rect`.
#[derive(Clone, Copy)]
pub(crate) struct DragPaint {
    pub(crate) card: usize,
    pub(crate) rect: RECT,
    pub(crate) lift: f32,
    pub(crate) moved: bool,
}

/// Paints the cards (background, title row with icon and close box, big icon where DWM shows no preview) of `host`.
/// `sel` gets the accent ring; a separately hovered Alt+Tab card also shows its close box.
pub(crate) unsafe fn paint(host: HWND, wins: &[HWND], rects: &[RECT], ids: &[Option<Thumbnail>], sel: Option<usize>, hover: Option<usize>) {
    paint_cards(host, wins, rects, ids, sel, hover, &[], None);
}

/// Paints the virtual desktops view: window cards in the top area and the desktop tiles in the bottom strip.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_desktops(
    host: HWND, wins: &[HWND], rects: &[RECT], ids: &[Option<Thumbnail>], sel: Option<usize>, hover: Option<usize>,
    panels: &[PanelPaint<'_>], drag: Option<DragPaint>, area: RECT,
) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(host, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(host, &mut r);
    paint_region(host, dc, r, ps.rcPaint, opt(Opt::PreviewGlass) != 0, wins, rects, ids, sel, hover, &[], None, |_, c| close_hot(host, c), panels, drag, Some(area));
    EndPaint(host, &ps);
}

/// `media` says which cards belong to the playing media session and carry the transport strip (#572).
unsafe fn paint_cards(host: HWND, wins: &[HWND], rects: &[RECT], ids: &[Option<Thumbnail>], sel: Option<usize>, hover: Option<usize>, media: &[bool], media_hot: Option<(usize, u8)>) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(host, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(host, &mut r);
    paint_cards_region(host, dc, r, ps.rcPaint, opt(Opt::PreviewGlass) != 0, wins, rects, ids, sel, hover, media, media_hot, |_, c| close_hot(host, c));
    EndPaint(host, &ps);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn paint_cards_region(
    host: HWND,
    dc: HDC,
    r: RECT,
    rc_paint: RECT,
    glass: bool,
    wins: &[HWND],
    rects: &[RECT],
    ids: &[Option<Thumbnail>],
    sel: Option<usize>,
    hover: Option<usize>,
    media: &[bool],
    media_hot: Option<(usize, u8)>,
    is_close_hot: impl Fn(usize, &RECT) -> bool,
) {
    paint_region(host, dc, r, rc_paint, glass, wins, rects, ids, sel, hover, media, media_hot, is_close_hot, &[], None, None);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_region(
    host: HWND,
    dc: HDC,
    r: RECT,
    rc_paint: RECT,
    glass: bool,
    wins: &[HWND],
    rects: &[RECT],
    ids: &[Option<Thumbnail>],
    sel: Option<usize>,
    hover: Option<usize>,
    media: &[bool],
    media_hot: Option<(usize, u8)>,
    is_close_hot: impl Fn(usize, &RECT) -> bool,
    panels: &[PanelPaint<'_>],
    drag: Option<DragPaint>,
    area: Option<RECT>,
) {
    let frame = if area.is_some() {
        preview_material::Frame::translucent(host, dc, r, rc_paint, 0)
    } else {
        preview_material::Frame::new(host, dc, r, rc_paint, glass)
    };
    let Some(frame) = frame else { return; };
    let mem = frame.dc();
    let paint = frame.paint();
    let pad = card_paint_pad();
    fill(mem, r, pal().line, sc(18));
    let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
    fill(mem, inner, pal().bg, sc(18));
    crate::paint::atmosphere::paper(mem, inner, sc(18));
    let f = CreateFontW(-sc(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let of = SelectObject(mem, f);
    SetBkMode(mem, TRANSPARENT as i32);
    for p in panels {
        let bg = if p.target {
            mix(pal().bg, pal().accent, 0.34)
        } else if p.available {
            mix(pal().bg, pal().accent, 0.14)
        } else if p.current {
            mix(pal().bg, pal().accent, 0.12)
        } else {
            mix(pal().bg, pal().text, 0.06)
        };
        frame.set_alpha(p.rect, sc(10), 236);
        fill(mem, p.rect, bg, sc(10));
        if p.target || p.available {
            // the landing tile carries a clear accent ring; the other available tiles a quieter one
            let ring = if p.target { pal().accent } else { mix(pal().accent, pal().bg, 0.45) };
            let w = if p.target { sc(2) } else { sc(1) }.max(1);
            let outer = RECT { left: p.rect.left, top: p.rect.top, right: p.rect.right, bottom: p.rect.bottom };
            fill(mem, outer, ring, sc(10));
            let hole = RECT { left: outer.left + w, top: outer.top + w, right: outer.right - w, bottom: outer.bottom - w };
            fill(mem, hole, bg, sc(8));
        }
        let screen_bg = if p.current || p.target {
            mix(pal().bg, pal().accent, 0.20)
        } else if p.available {
            mix(pal().bg, pal().accent, 0.10)
        } else {
            mix(pal().bg, pal().text, 0.10)
        };
        fill(mem, p.preview, screen_bg, sc(6));
        if p.current || p.target {
            fill(mem, p.preview, if p.target { pal().accent } else { mix(pal().accent, pal().bg, 0.25) }, sc(6));
            let inset = RECT { left: p.preview.left + sc(2), top: p.preview.top + sc(2), right: p.preview.right - sc(2), bottom: p.preview.bottom - sc(2) };
            fill(mem, inset, screen_bg, sc(4));
        }
        // a small monitor mark: the tiles stand for the desktops, not for their apps
        let cw = p.preview.right - p.preview.left;
        let ch = p.preview.bottom - p.preview.top;
        let mw = sc(34).min(cw / 2);
        let mh = sc(22).min(ch / 2);
        if mw > 8 && mh > 6 {
            let mr = RECT {
                left: p.preview.left + (cw - mw) / 2,
                top: p.preview.top + (ch - mh) / 2 - sc(3),
                right: p.preview.left + (cw + mw) / 2,
                bottom: p.preview.top + (ch + mh) / 2 - sc(3),
            };
            let ink = if p.current || p.target { pal().accent } else { mix(pal().text, pal().bg, 0.35) };
            fill(mem, mr, ink, sc(3));
            let scr = RECT { left: mr.left + sc(2), top: mr.top + sc(2), right: mr.right - sc(2), bottom: mr.bottom - sc(2) };
            fill(mem, scr, screen_bg, sc(2));
            let stand = RECT { left: p.preview.left + (cw - sc(10)) / 2, top: mr.bottom, right: p.preview.left + (cw + sc(10)) / 2, bottom: mr.bottom + sc(2) };
            fill(mem, stand, ink, 0);
            let base = RECT { left: p.preview.left + (cw - sc(18)) / 2, top: stand.bottom, right: p.preview.left + (cw + sc(18)) / 2, bottom: stand.bottom + sc(2) };
            fill(mem, base, ink, sc(1));
        }
        let lr = RECT { left: p.label.left + sc(4), top: p.label.top, right: p.label.right - sc(4), bottom: p.label.bottom };
        text_clipped(mem, p.name, lr, paint, if p.current || p.target { pal().accent } else { pal().text }, DT_CENTER);
        if p.current {
            let bar = RECT { left: p.rect.left + sc(10), top: p.rect.bottom - sc(3), right: p.rect.right - sc(10), bottom: p.rect.bottom - sc(1) };
            fill(mem, bar, pal().accent, sc(1));
        }
    }
    if let Some(area) = area.filter(|_| wins.is_empty()) {
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let (pw, ph) = (sc(150), sc(34));
        let pill = RECT {
            left: area.left + (aw - pw) / 2,
            top: area.top + (ah - ph) / 2,
            right: area.left + (aw + pw) / 2,
            bottom: area.top + (ah + ph) / 2,
        };
        frame.set_alpha(pill, sc(10), 220);
        fill(mem, pill, mix(pal().bg, pal().text, 0.08), sc(10));
        let empty = tr!("topbar.no_windows");
        text_clipped(mem, empty, pill, paint, pal().text, DT_CENTER);
    }

    // Draws one card at `c`: its ring, background, icon, title and (when asked) its close box with the given look.
    let draw_card = |k: usize, w: HWND, c: &RECT, on: bool, pointed: bool, dragged: bool, lift: f32, close: Option<(f32, f32)>| unsafe {
        let media_here = media.get(k).copied().unwrap_or(false);
        frame.set_alpha(*c, sc(12), 255);
        let inner = RECT { left: c.left + sc(2), top: c.top + sc(2), right: c.right - sc(2), bottom: c.bottom - sc(2) };
        let lift = lift.clamp(0.0, 1.0);
        if on || dragged {
            fill(mem, *c, pal().accent, sc(12));
        } else if pointed {
            fill(mem, *c, mix(pal().hover, pal().text, 0.25), sc(12));
            frame.opaque(*c, sc(12));
        } else if lift > 0.01 {
            fill(mem, *c, mix(pal().line, pal().accent, lift), sc(12));
            frame.opaque(*c, sc(12));
        } else {
            frame.opaque(inner, sc(10));
        }
        let base_bg = if on || dragged {
            pal().active
        } else if lift > 0.01 {
            mix(pal().hover, pal().accent, 0.10 * lift)
        } else {
            pal().hover
        };
        fill(mem, inner, base_bg, sc(10));
        let ic = card_icon(host, k);
        let ic = if ic.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { ic };
        let t = sc(TITLE);
        DrawIconEx(mem, c.left + sc(8), c.top + (t - sc(16)) / 2, ic, sc(16), sc(16), 0, null_mut(), DI_NORMAL);
        let x = close_rect(c);
        text_clipped(mem, &win_title(w), RECT { left: c.left + sc(30), top: c.top, right: x.left - sc(4), bottom: c.top + t }, paint, pal().text, 0);
        if let Some((hot_t, press_t)) = close {
            // the close box turns red under the pointer, smooth and with a deeper shade while pressed (#610)
            if hot_t > 0.001 || press_t > 0.001 {
                let red = mix(0x001C_2BC4, 0x0000_0000, 0.22 * press_t.clamp(0.0, 1.0));
                fill(mem, x, mix(base_bg, red, hot_t.clamp(0.0, 1.0)), sc(4));
                frame.opaque(x, sc(4));
            }
            close_glyph(mem, x, paint, mix(pal().text, 0x00FF_FFFF, hot_t.clamp(0.0, 1.0)));
        }
        // Some windows register a thumbnail without supplying pixels. Paint the large icon anyway,
        // entirely under the destination so a frame, when available, covers it without a second icon showing.
        let a = ids.get(k).and_then(Option::as_ref).map_or_else(|| preview_area_with(c, media_here), |thumb| thumb.destination);
        let s = sc(48).min(a.right - a.left).min(a.bottom - a.top);
        if s > 0 {
            DrawIconEx(mem, (a.left + a.right - s) / 2, (a.top + a.bottom - s) / 2, ic, s, s, 0, null_mut(), DI_NORMAL);
        }
        if media_here {
            let playing = crate::quick::MEDIA.lock().unwrap().as_ref().is_some_and(|m| m.playing);
            let sep_y = c.bottom - sc(MEDIA_H);
            fill(mem, RECT { left: c.left + sc(8), top: sep_y, right: c.right - sc(8), bottom: sep_y + 1 }, pal().line, 0);
            let fg = CreateFontW(-sc(13), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::icon_face()).as_ptr());
            SelectObject(mem, fg);
            for (j, br) in media_rects(c).into_iter().enumerate() {
                let hot_btn = media_hot == Some((k, j as u8));
                let bg = if hot_btn && j == 1 {
                    Some(pal().accent)
                } else if hot_btn {
                    Some(mix(pal().hover, pal().text, 0.14))
                } else if j == 1 {
                    Some(mix(pal().hover, pal().text, 0.07))
                } else {
                    None
                };
                if let Some(bg) = bg {
                    fill(mem, br, bg, sc(6));
                }
                let glyph = match j { 0 => "\u{E892}", 2 => "\u{E893}", _ if playing => "\u{E769}", _ => "\u{E768}" };
                let ink = if hot_btn && j == 1 { on_accent() } else { pal().text };
                text_clipped(mem, glyph, br, paint, ink, DT_CENTER);
            }
            SelectObject(mem, f);
            DeleteObject(fg);
        }
    };

    let pressed_w = crate::switcher::SW_CLOSE_PRESS.get();
    for (k, (&w, c)) in wins.iter().zip(rects).enumerate() {
        let on = sel == Some(k);
        let pointed = hover == Some(k);
        let dragging = drag.filter(|d| d.card == k);
        let shown = (on || pointed) && dragging.is_none();
        // Instant, no easing frames: red as soon as the pointer is on the close box, darker while pressed.
        let hot_target = shown && is_close_hot(k, c);
        let is_pressed = pressed_w == Some(w) && shown;
        let close = shown.then_some((f32::from(u8::from(hot_target)), f32::from(u8::from(is_pressed))));
        if let Some(d) = dragging {
            if !rects_intersect(inflate_rect(*c, pad), paint) {
                continue;
            }
            if d.moved {
                // a faint silhouette where the card rests, while the ghost carries the card itself
                frame.set_alpha(*c, sc(12), 90);
                fill(mem, *c, mix(pal().line, pal().bg, 0.35), sc(12));
                let inner = RECT { left: c.left + sc(2), top: c.top + sc(2), right: c.right - sc(2), bottom: c.bottom - sc(2) };
                fill(mem, inner, mix(pal().bg, pal().line, 0.4), sc(10));
            } else {
                draw_card(k, w, c, on, pointed, false, d.lift, None);
            }
            continue;
        }
        if !rects_intersect(inflate_rect(*c, pad), paint) {
            continue;
        }
        draw_card(k, w, c, on, pointed, false, 0.0, close);
    }
    if let Some(d) = drag.filter(|d| d.moved && d.card < wins.len()) {
        let gr = d.rect;
        if rects_intersect(inflate_rect(gr, sc(12)), paint) {
            let shadow = RECT { left: gr.left - sc(2), top: gr.top + sc(1), right: gr.right + sc(2), bottom: gr.bottom + sc(6) };
            frame.set_alpha(shadow, sc(14), 70);
            fill(mem, shadow, 0x0000_0000, sc(14));
            draw_card(d.card, wins[d.card], &gr, false, false, true, 0.0, None);
        }
    }
    SelectObject(mem, of);
    DeleteObject(f);
    frame.present(dc);
}

