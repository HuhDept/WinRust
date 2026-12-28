//! topbar: macOS dock paint pass.

use super::*;

const LIFT: i32 = -71; // in HV: how far the dragged icon is lifted

thread_local! { static LIFTED: RefCell<Option<DragButton>> = const { RefCell::new(None) }; } // the icon in hand, or coming down

/// The icon being dragged and where its cell's left edge is now.
fn in_hand() -> Option<(DragButton, f32)> {
    if second::lent() {
        return None;
    }
    BUTTON_DRAG.with_borrow(|d| d.as_ref().filter(|d| d.moved).map(|d| (d.button.clone(), (d.cur_x - d.grab) as f32)))
}

/// Paints the bar over its glass.
pub(crate) unsafe fn paint(dc: HDC, cr: RECT, fonts: [HFONT; 4]) {
    let [f_txt, ..] = fonts;
    groups::settle();
    let h = cr.bottom;
    winrust_common::dwrite::begin_text_frame(dc, cr.right, h); // one pass for all the labels: each on its own cost 2 ms
    let _l = liquid::Span::new("    layout");
    let l = layout(cr.right);
    if !second::lent() {
        tray::note_notify_span(argus::tray_start(l.apps.0, l.sys.0), l.clock.1, cr.right, false);
    }
    drop(_l);
    let fg = GetForegroundWindow();
    let hot = HOT.get();
    let (ink, mark) = (pal().text, icon_ink());
    let rest = icon_rest();
    // Start, search and Task View: a part of the app icons' size, or the size of their own setting
    let symbol = |part: f32| navigation_px(RECT { left: 0, top: 0, right: cell(), bottom: h }).map_or(rest * part, |px| px as f32);
    let mid = h / 2;
    let n = primary_n() as i32;
    let tile = |x: i32, w: i32| {
        let m = (w / 6).min(sc(4));
        RECT { left: x + m, top: sc(3), right: x + w - m, bottom: h - sc(3) }
    };
    let lit = |k: i32, on: bool| hv(k, on) * 0.1 + press_t(k) * 0.07;
    let wave = zoom::wave(&l, cr.right);
    let hand = in_hand();
    if let Some((key, _)) = &hand {
        LIFTED.set(Some(key.clone()));
    }
    let lift = if second::lent() { 0.0 } else { hv(LIFT, hand.is_some()) };
    let mut on = zoom::Stage::new(dc, wave.up() || lift > 0.0);
    // the tile behind the cell from `a` to `b`, where the wave has it
    let veil = |on: &mut zoom::Stage, a: f32, b: f32, s: f32| {
        let m = ((b - a) / 6.0).floor().min(sc(4) as f32);
        let (l, r) = (wave.x(a) + m, wave.x(b) - m);
        let (c, s) = wash_of(s);
        on.fill([l, sc(3) as f32, r - l, (h - 2 * sc(3)) as f32], sc(9) as f32, c, s);
    };

    // Start
    let start_w = l.btn_width(0);
    if start_w > 0 {
        let (a, b) = (l.start_x as f32, (l.start_x + start_w) as f32);
        veil(&mut on, a, b, lit(0, (hot == 0 && !wave.up()) || fly::is_open(fly::Kind::Start)));
        let (cx, k) = wave.cell(a, b);
        let cy = (h as f32 + rest) / 2.0 - rest * k / 2.0; // it stands on the icons' foot
        for q in start_tiles(cx, cy, symbol(0.68) * k, wave.still) {
            on.fill([q[0], q[1], q[2], q[2]], q[2] * 0.22, mark, 0.9 - 0.3 * press_t(0));
        }
    }

    // search: a pill, or just the magnifier
    let (sx, sw, pill) = search();
    if sw > 0 && !pill {
        wash(dc, tile(sx - sc(2), sw + sc(4)), lit(SEARCH, hot == SEARCH), sc(9));
        magnifier(dc, (sx + sw / 2) as f32, mid as f32, symbol(0.6).round(), mark, 0.9 - 0.3 * press_t(SEARCH));
    }
    // Task View: two windows, one behind the other
    let (tx, tw) = taskview();
    if tw > 0 {
        wash(dc, tile(tx - sc(2), tw + sc(4)), lit(TASKVIEW, hot == TASKVIEW || IsWindowVisible(SWWND.get()) != 0), sc(9));
        windows_mark(dc, (tx + tw / 2) as f32, mid as f32, symbol(0.62).round(), mark, 0.9 - 0.3 * press_t(TASKVIEW));
    }
    if sw > 0 && pill {
        let r = RECT { left: sx, top: sc(6), right: sx + sw, bottom: h - sc(6) };
        field(dc, r, hv(SEARCH, hot == SEARCH) + press_t(SEARCH), (r.bottom - r.top) / 2);
        magnifier(dc, (r.left + sc(19)) as f32, mid as f32, sc(13) as f32, mark, 0.6);
        SelectObject(dc, f_txt);
        text(dc, t!("Поиск", "Search", ar: "البحث", ja: "検索", pt: "Pesquisar", zh: "搜索", es: "Buscar", tw: "搜尋", uk: "Пошук", fr: "Rechercher", de: "Suchen", tr: "Ara", pl: "Szukaj"), RECT { left: r.left + sc(34), right: r.right - sc(10), ..r }, pal().dim, DT_LEFT);
    }
    if n > 1 && apps_x0() > pad() {
        divider(dc, apps_x0() - divider_room() / 2, h);
    }
    let _a = liquid::Span::new("    apps");

    // the apps: a tile behind the one in front, a dot under each running one
    let a0 = apps_x0();
    let apps_limit = apps_limit(&l).max(a0);
    let app_rest = if l.bw >= cell() {
        rest
    } else {
        let air = ((cell() as f32 - rest) * l.bw as f32 / cell().max(1) as f32).round().clamp(sc(4) as f32, sc(18) as f32);
        rest.min((l.bw as f32 - air).max(sc(10) as f32))
    };
    let saved = SaveDC(dc);
    IntersectClipRect(dc, a0, 0, apps_limit, h);
    glide_frame();
    BTNS.with_borrow(|btns| {
        let row = btns.iter().take(PRIMARY_N.get()).enumerate().skip(1);
        let held = |b: &Btn| hand.is_some() && key_for_button(b).as_ref() == hand.as_ref().map(|h| &h.0);
        // the one in hand last: it passes over the others
        for (i, b) in row.clone().filter(|(_, b)| !held(b)).chain(row.filter(|(_, b)| held(b))) {
            let k = i as i32;
            if l.btn_pos(k) >= apps_limit {
                continue;
            }
            let id = key_for_button(b);
            let x = match hand.as_ref().filter(|h| Some(&h.0) == id.as_ref()) {
                Some((_, x)) => put_at(&id, *x),
                None if second::lent() => l.btn_pos(k) as f32,
                None => slide_to(&id, l.btn_pos(k)),
            };
            let up = if lift > 0.0 && LIFTED.with_borrow(|l| *l == id) { lift } else { 0.0 };
            let (cx, grown) = wave.cell(x, x + l.bw as f32);
            let act = b.wins.contains(&fg);
            let tp = press_t(k);
            let key = b.pin.map(|p| -(p as isize) - 1).or_else(|| b.wins.first().map(|&w| w as isize)).unwrap_or(0);
            let att = !act && flash_phase() && flashing_in(&b.wins);
            veil(&mut on, x, x + l.bw as f32, (if act { 0.13 } else { 0.0 } + lit(k, hot == k && !wave.up())) * (1.0 - up));
            let s = wave.snap(app_rest * (0.7 + 0.3 * appear(key)) * grown * (1.0 + 0.14 * up));
            let high = hop(key, !b.wins.is_empty(), att && attention_mode() == attention::Mode::Blink) * sc(4) as f32 + up * sc(5) as f32;
            let ic = match b.pin {
                Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                None => b.icon,
            };
            let ic = if ic.is_null() { b.wins.first().map_or(ic, |&w| icon_of(w)) } else { ic };
            let ic = second::icon_for(b, ic);
            // it stands on its foot, however tall it grows
            let (ix, iy) = (wave.snap(cx - s / 2.0), wave.snap((h as f32 + app_rest) / 2.0 - sc(1) as f32 - high - s));
            let near = group_drag::ring(&id);
            if near > 0.0 {
                let m = s * 0.13 * near;
                on.fill([ix - m, iy - m, s + 2.0 * m, s + 2.0 * m], (s + 2.0 * m) * 0.24, if style().light() { 0 } else { rgb(255, 255, 255) }, 0.24 * near);
            }
            if let Some(g) = groups::of(b) {
                groups::tile(&mut on, &g, [ix, iy, s], tp);
                progress::on_glass(ix, iy, s, &b.wins, |at, rad, c, a| on.fill(at, rad, c, a));
            } else if !ic.is_null() {
                on.icon(ic, [ix, iy, s], tp);
                progress::on_glass(ix, iy, s, &b.wins, |at, rad, c, a| on.fill(at, rad, c, a));
            }
            if !b.wins.is_empty() && i18n::style::glass_cfg().dots {
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let d = (sc(6) as f32 * 0.5).max(3.0);
                let (c, a) = if att { (pal().accent, 1.0) } else { (ink, if act { 0.95 } else if min { 0.35 } else { 0.6 }) };
                on.fill([cx - d / 2.0, h as f32 - sc(4) as f32 * 0.5 - d, d, d], d / 2.0, c, a * (1.0 - up));
            }
        }
        if !second::lent() {
            forget_slides(btns);
        }
    });
    RestoreDC(dc, saved);
    let bin = bin::at(&l);
    if let Some((a, b)) = bin {
        veil(&mut on, a as f32, b as f32, lit(TRASH, hot == TRASH && !wave.up()));
        let (cx, grown) = wave.cell(a as f32, b as f32);
        let s = wave.snap(rest * grown);
        let ic = bin::icon();
        if !ic.is_null() {
            on.icon(ic, [wave.snap(cx - s / 2.0), wave.snap((h as f32 + rest) / 2.0 - sc(1) as f32 - s), s], press_t(TRASH));
        }
    }
    on.done();
    let apps_right = if n > 1 { (a0 + (n - 1) * l.bw).min(apps_limit) } else { a0 - divider_room() };
    drop(_a);
    if let Some((a, _)) = bin {
        divider(dc, a - divider_room() / 2, h);
    }
    if menubar::part() != menubar::Part::Dock {
        if crate::opt(crate::Opt::NoTrayLine) == 0 { divider(dc, bin.map_or(apps_right, |b| b.1) + divider_room() / 2, h); }
        right_group(dc, cr, &l, fonts, sc(6));
    }
    winrust_common::dwrite::finish_text_frame();
}
