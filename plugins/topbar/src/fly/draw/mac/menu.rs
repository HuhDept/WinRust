use super::*;

/// The line above an item that starts a group.
unsafe fn group_line(dc: HDC, rc: RECT) {
    fill(dc, RECT { left: rc.left + sc(8), top: rc.top - sc(5), right: rc.right - sc(8), bottom: rc.top - sc(5) + sc(1).max(1) }, crate::mac::hair(), 0);
}

/// A caption over the items under it.
pub(in crate::fly) unsafe fn mac_menu_head(dc: HDC, rc: RECT, it: &MItem, f_small: HFONT) {
    if it.sep {
        group_line(dc, rc);
    }
    SelectObject(dc, f_small);
    text(dc, &it.label, RECT { left: rc.left + sc(12), right: rc.right - sc(8), ..rc }, pal().dim, DT_LEFT);
}

/// The drop under the lit row of a menu, on its way from the one before.
pub(in crate::fly) unsafe fn mac_menu_drop(dc: HDC, mark: drops::Mark, row: Option<(RECT, &MItem)>) {
    let face = |it: &MItem| if it.danger { drops::Face::Danger } else { drops::Face::Accent };
    drops::glide(dc, mark, row.filter(|(_, it)| !it.off).map(|(rc, it)| (rc, sc(8), face(it))));
}

/// An item of one line in `rc`: its symbol or icon, its name, its shortcut in grey at the right. `lead`: room kept free in
/// front; `syms`: the names stand in line behind the symbols of the menu.
pub(in crate::fly) unsafe fn mac_menu_row(dc: HDC, rc: RECT, it: &MItem, lit: bool, lead: i32, syms: bool, [f_txt, f_small, f_glyph]: [HFONT; 3]) {
    if it.sep {
        group_line(dc, rc);
    }
    let lit = lit && !it.off; // the drop is under it already
    let white = rgb(255, 255, 255);
    let col = if lit { white } else if it.danger { readable(BAD) } else if it.off { mix(pal().dim, card(), 0.35) } else { pal().text };
    let mut lx = rc.left + sc(12) + lead;
    if !it.sym.is_empty() {
        SelectObject(dc, f_glyph);
        text(dc, it.sym, RECT { left: lx - sc(4), right: lx + sc(20), ..rc }, if lit || it.danger { col } else { mix(pal().text, pal().dim, 0.4) }, DT_CENTER);
    } else if !it.icon.is_null() {
        crate::mac::draw_icon(dc, it.icon, lx as f32, ((rc.top + rc.bottom) / 2 - sc(8)) as f32, sc(16) as f32, 0.0);
    }
    lx += if syms || !it.icon.is_null() { sc(26) } else { 0 };
    let right = rc.right - sc(if it.close { 34 } else { 12 }); // clear of its ×
    if !it.hint.is_empty() {
        SelectObject(dc, f_small);
        text(dc, &it.hint, RECT { left: lx, right, ..rc }, if lit { mix(white, pal().accent, 0.25) } else { pal().dim }, DT_RIGHT);
    }
    SelectObject(dc, f_txt);
    text(dc, &it.label, RECT { left: lx, right: right - match it.hint.chars().count() { 0 => 0, 1..=2 => sc(20), _ => sc(96) }, ..rc }, col, DT_LEFT);
}

/// The menu rows of the macOS style: plain text on the glass; the row under the pointer filled in the system blue with
/// white text (at once, as on a Mac), a check mark in front of the current choice, shortcuts in grey at the right. A row of
/// two lines has its icon where the check mark would be, so it is lit when current, as in the other styles.
pub(in crate::fly::draw) unsafe fn mac_menu_rows(dc: HDC, rs: &[(RECT, Act)], hot: &dyn Fn(Act) -> bool, [f_txt, f_small, f_gs, f_semi, f_glyph]: [HFONT; 5]) {
    menu_heads(dc, f_small, crate::mac::hair());
    MITEMS.with_borrow(|items| {
        let checks = items.iter().any(|it| it.on && it.sub.is_empty());
        let syms = items.iter().any(|it| !it.sym.is_empty());
        let (ground, rim) = lit(card());
        let white = rgb(255, 255, 255);
        let row = |rc: &RECT| RECT { top: rc.top + sc(1), bottom: rc.bottom - sc(1), ..*rc };
        let on = rs.iter().find_map(|(rc, a)| match *a { Act::Menu(i) if hot(*a) || hot(Act::MenuClose(i)) => Some((row(rc), &items[i as usize])), _ => None });
        mac_menu_drop(dc, drops::Mark::Menu, on);
        for (rc, a) in rs.iter() {
            let Act::Menu(i) = *a else { continue };
            let it = &items[i as usize];
            let rc = row(rc);
            let lit = hot(*a) || hot(Act::MenuClose(i));
            if !it.sub.is_empty() {
                if it.sep {
                    group_line(dc, rc);
                }
                if it.on && !lit {
                    panel(dc, rc, ground, rim, sc(10));
                }
                let dim = if lit { mix(white, pal().accent, 0.25) } else if it.on { lit_dim(pal().dim, pal().text) } else { pal().dim };
                menu_two_lines(dc, rc, it, (if lit { white } else { pal().text }, dim), [f_semi, f_small]);
                continue;
            }
            mac_menu_row(dc, rc, it, lit, if checks { sc(14) } else { 0 }, syms, [f_txt, f_small, f_glyph]);
            SelectObject(dc, f_gs);
            if it.on {
                text(dc, "\u{E73E}", RECT { left: rc.left + sc(6), right: rc.left + sc(24), ..rc }, if lit { white } else { icon_ink() }, DT_CENTER);
            }
            if let Some(&(xr, xa)) = rs.iter().find(|(_, b)| lit && *b == Act::MenuClose(i)) {
                text(dc, "\u{E711}", xr, if hot(xa) { white } else { mix(white, pal().accent, 0.35) }, DT_CENTER);
            }
        }
    });
}
