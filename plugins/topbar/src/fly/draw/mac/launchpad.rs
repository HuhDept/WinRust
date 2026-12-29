//! topbar flyouts: Start's Launchpad: the search field and the tiles (where they are: start/launchpad.rs).
use super::*;
use super::folder::{folder_icon, name, ring};
use crate::fly::start::launch_drag::{self, folder, glide_key, state};
use crate::fly::start::launchpad::{ICON, Row, shown, side, tiles};

/// The search field across the top: a rounded one, lighter than the glass.
pub(super) unsafe fn search_field(dc: HDC, w: i32, hint: &str, f_gs: HFONT) {
    let rc = r(24, 18, w - 24, 56);
    crate::mac::field(dc, rc, 0.35, sc(19));
    SelectObject(dc, f_gs);
    text(dc, "\u{E721}", r(34, 18, 60, 56), pal().dim, DT_CENTER);
    let font = CreateFontW(-sc(16), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    SelectObject(dc, font);
    let field = r(66, 18, w - 66, 56);
    if !ime::paint(dc, &QUERY.with_borrow(|q| q.clone()), field) {
        text(dc, hint, field, pal().dim, DT_LEFT);
    }
    SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
    DeleteObject(font);
}

/// The captions and the tiles in view.
pub(super) unsafe fn draw(dc: HDC, w: i32, hot: &dyn Fn(Act) -> bool, [f_small, f_semi]: [HFONT; 2]) {
    let w = w - side(); // the places and tools are beside it
    launch_drag::step();
    let (hand, onto, mark) = state().unwrap_or((String::new(), None, None));
    let (now, mut pin) = (std::time::Instant::now(), 0);
    let line = crate::mac::hair();
    SelectObject(dc, f_semi);
    for (y, row) in shown() {
        let Row::Cap(part) = row else { continue };
        if y > list_y() {
            fill(dc, r(30, y + 2, w - 30, y + 3), line, 0);
        }
        text(dc, super::start::caption(part), r(30, y + 5, w - 30, y + 28), pal().dim, DT_LEFT);
    }
    let f = filtered();
    let seg = SEG.get();
    // the picture is drawn at the size it is loaded at
    let icon = sc(ICON);
    let places = tiles(w + side()); // before the lock: they ask for the list too
    let apps = lock_apps();
    let open = lock_open_group().clone();
    for (rc, i) in places {
        let Some(app) = f.get(i).and_then(|&a| apps.get(a)) else { continue };
        let pinned = i < seg.at;
        if pinned {
            pin = folder(&app.path_str).or_else(|| lock_pins().find(&app.path_str).map(|f| f.0)).unwrap_or(pin);
            if let Some(m) = mark.filter(|&m| m == pin || m == pin + 1 && (i + 1 == seg.at || rc.right > sc(w) - sc(30))) {
                // here the app in hand would stand
                let x = if m == pin { rc.left } else { rc.right };
                crate::mac::fill_round(dc, (x - sc(1)) as f32, (rc.top + sc(8)) as f32, sc(3) as f32, sc(ICON) as f32, sc(1) as f32, pal().accent, 1.0);
            }
            if app.path_str == hand {
                continue; // its place stays free
            }
        }
        let (gx, gy) = if pinned { tile_glide_offset(&glide_key(&app.path_str), now) } else { (0, 0) };
        let rc = RECT { left: rc.left + gx, top: rc.top + gy, right: rc.right + gx, bottom: rc.bottom + gy };
        let cell = RECT { left: rc.left + sc(4), right: rc.right - sc(4), top: rc.top + sc(1), bottom: rc.bottom - sc(1) };
        let held = crate::fly::start::hold::pressed(Act::App(i));
        let asked = crate::fly::start::ctx::is_for(&app.path_str); // its menu is open
        let under = hot(Act::App(i)) || asked;
        crate::mac::wash(dc, cell, if asked { 0.1 } else { 0.0 } + 0.2 * super::start::pulse(app), sc(16));
        let (x, y) = ((rc.left + rc.right - icon) / 2, rc.top + sc(9));
        let give = if held { icon as f32 * 0.04 } else { 0.0 }; // it gives a little under the press
        let at = RECT { left: x, top: y, right: x + icon, bottom: y + icon };
        if let Some(o) = onto.as_ref().filter(|o| o.0 == app.path_str) {
            ring(dc, at, o.1);
        }
        if let Some(g) = folder(&app.path_str) {
            folder_icon(dc, [x as f32 + give, y as f32 + give, icon as f32 - 2.0 * give], g, if under { 1.0 } else { 0.0 });
        } else if let Some(folder) = app.path_str.strip_prefix(GROUP) {
            folder_tile(dc, at, folder == open.as_str());
        } else {
            match ICONS.with_borrow(|m| m.get(&app.path).copied()) {
                Some(ic) if !ic.is_null() => crate::mac::draw_icon(dc, ic, x as f32 + give, y as f32 + give, icon as f32 - 2.0 * give, 0.0),
                Some(_) => {}
                None => {
                    crate::mac::wash(dc, at, 0.06, sc(12)); // on its way
                    enqueue_icon(app.path.clone(), icon);
                }
            }
        }
        SelectObject(dc, f_small);
        name(dc, &app.name, cell, y + icon + sc(5));
        if i >= seg.at && i < seg.at + seg.new {
            // installed lately, not opened yet
            let d = sc(8) as f32;
            crate::mac::fill_round(dc, (x + icon) as f32 - d * 0.5, y as f32 - d * 0.25, d, d, d / 2.0, pal().accent, 1.0);
        }
    }
}

/// A Start menu folder: a plate of glass the size of an icon with the folder on it.
unsafe fn folder_tile(dc: HDC, at: RECT, open: bool) {
    crate::mac::field(dc, at, if open { 1.0 } else { 0.3 }, sc(12));
    let font = CreateFontW(-sc(24), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::icon_face()).as_ptr());
    let old = SelectObject(dc, font);
    text(dc, if open { "\u{E838}" } else { "\u{E8B7}" }, at, mix(pal().accent, rgb(255, 255, 255), 0.25), DT_CENTER);
    SelectObject(dc, old);
    DeleteObject(font);
}
