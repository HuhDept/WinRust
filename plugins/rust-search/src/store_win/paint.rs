use super::*;

/// A soft colour per mod for its icon tile, picked from its name.
fn tile(name: &str) -> Rgb {
    const T: [Rgb; 6] = [(0xE8, 0x5D, 0x75), (0x4F, 0x8D, 0xF7), (0x2E, 0xB8, 0x8A), (0xF2, 0x9E, 0x38), (0x9B, 0x6B, 0xF2), (0x1F, 0xB2, 0xC9)];
    T[name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as usize % T.len()]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

pub(super) unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc0 = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = FRAME.with(|f| f.get(dc0, rc.right, rc.bottom));
    if dc.is_null() {
        EndPaint(h, &ps);
        return;
    }
    draw(dc, rc.right, rc.bottom);
    FRAME.with(|f| f.show(dc0, &rc));
    EndPaint(h, &ps);
}

thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });

unsafe fn draw(dc: HDC, w: i32, hgt: i32) {
    let (scale, fonts, hover, tab, filter, scroll, busy, local) = ss(|s| (s.scale, s.fonts.clone(), s.hover, s.tab, s.filter.clone(), s.scroll, s.busy.clone(), s.local.clone()));
    if fonts.len() < 7 {
        return;
    }
    let p = |v: i32| (v as f32 * scale).round() as i32;
    let rect = |(l, t, r, b): (i32, i32, i32, i32)| RECT { left: p(l), top: p(t), right: p(r), bottom: p(b) };
    let (bg, txt, dim, acc, line) = (c_bg(), c_text(), c_dim(), c_accent(), c_border());
    let card_bg = mix(bg, line, 0.38);
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, 0, 0, w, hgt, bg);
    let rr = |g: *mut GpGraphics, (l, t, r, b): (i32, i32, i32, i32), rad: i32, c: Rgb| round_rect(g, p(l) as f32, p(t) as f32, (p(r) - p(l)) as f32, (p(b) - p(t)) as f32, p(rad) as f32, c);

    let all: Vec<(Entry, bool)> = ss(|s| s.list.clone().flatten().unwrap_or_default());
    let counts = [all.len(), all.iter().filter(|x| x.1).count(), all.iter().filter(|x| mods::installed(&x.0.file)).count() + local.len()];

    // the grid first, clipped to its area
    let vis = shown();
    // Snapshot filesystem/install status once per visible row so GDI+ fills and text labels never diverge mid-frame.
    let vis_meta: Vec<(bool, bool, bool, bool)> = vis.iter().map(|&row| match row {
        Row::Local(_) => (false, false, false, false),
        Row::Mod(i) => {
            let file = &all[i].0.file;
            let inst = mods::installed(file);
            let doing = busy.as_deref() == Some(file.as_str());
            let tools = if inst { tools_of(row) } else { None };
            let has_settings = tools.as_ref().is_some_and(|c| c.settings_file().exists());
            (inst, doing, tools.is_some(), has_settings)
        }
    }).collect();
    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, p(GRID_TOP - 4), w, p(SH - FOOT_H));
    let state = ss(|s| s.list.as_ref().map(|l| l.is_some()));
    let centre = rect((SIDE, GRID_TOP + 60, SW - SIDE, GRID_TOP + 120));
    match state {
        None => text(dc, fonts[F_NAME], dim, centre, tr!("rust_search.loading_the_catalog"), DT_SINGLELINE | DT_VCENTER | DT_CENTER),
        Some(false) => text(dc, fonts[F_NAME], dim, centre, tr!("rust_search.no_connection_to_github_installed"), DT_SINGLELINE | DT_VCENTER | DT_CENTER),
        Some(true) if all.is_empty() && vis.is_empty() => {
            text(dc, fonts[F_NAME], txt, centre, tr!("rust_search.no_mods_in_the_store"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            text(dc, fonts[F_BODY], dim, rect((SIDE, GRID_TOP + 120, SW - SIDE, GRID_TOP + 150)), tr!("rust_search.make_the_first_one_make"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
        Some(true) if vis.is_empty() => text(dc, fonts[F_NAME], dim, centre, tr!("rust_search.nothing_found_2"), DT_SINGLELINE | DT_VCENTER | DT_CENTER),
        _ => {}
    }
    with_aa_graphics(dc, |g| {
        GdipSetClipRectI(g, 0, p(GRID_TOP - 4), w, p(SH - FOOT_H) - p(GRID_TOP - 4), CombineModeReplace);
        if state == Some(false) {
            let b = retry_rect();
            rr(g, b, 18, if hover == Some(Hit::Retry) { mix(acc, txt, 0.18) } else { acc });
        }
        for (k, row) in vis.iter().enumerate() {
            let r = card_rect(k, scroll);
            if r.3 < GRID_TOP - 4 || r.1 > SH - FOOT_H { continue; }
            let hot = matches!(hover, Some(Hit::Card(x) | Hit::Button(x)) if x == k);
            rr(g, r, 16, if hot { mix(card_bg, txt, 0.06) } else { card_bg });
            let tl = (r.0 + 18, r.1 + 18, r.0 + 70, r.1 + 70);
            let badge = (r.2 - 18 - 128, r.1 + 18, r.2 - 18, r.1 + 44);
            match *row {
                Row::Local(li) => {
                    rr(g, tl, 14, tile(&local[li].name));
                    rr(g, badge, 13, mix(card_bg, txt, 0.08));
                }
                Row::Mod(i) => {
                    let (e, ok) = &all[i];
                    let (inst, doing, has_tools, has_settings) = vis_meta[k];
                    rr(g, tl, 14, tile(&e.name));
                    rr(g, badge, 13, if *ok { mix(card_bg, acc, 0.2) } else { mix(card_bg, txt, 0.08) });
                    let b = button_rect(r);
                    let bhot = hover == Some(Hit::Button(k));
                    let fill_c = if doing {
                        mix(card_bg, txt, 0.1)
                    } else if inst {
                        if bhot { mix(card_bg, (0xE8, 0x11, 0x23), 0.35) } else { mix(card_bg, txt, 0.1) }
                    } else if bhot { mix(acc, txt, 0.18) } else { acc };
                    rr(g, b, 17, fill_c);
                    if has_tools {
                        for (n, (hit, show)) in [(Hit::Logs(k), true), (Hit::Settings(k), has_settings)].into_iter().enumerate() {
                            if show {
                                rr(g, tool_rect(r, n as i32), 17, if hover == Some(hit) { mix(card_bg, txt, 0.18) } else { mix(card_bg, txt, 0.08) });
                            }
                        }
                    }
                }
            }
        }
        if let Some((t, b)) = view(vis.len()).thumb() {
            rr(g, (SW - 12, t, SW - 7, b), 3, mix(bg, txt, 0.25));
        }
    });
    if state == Some(false) {
        text(dc, fonts[F_BUTTON], bg, rect(retry_rect()), tr!("rust_search.retry"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
    for (k, row) in vis.iter().enumerate() {
        let r = card_rect(k, scroll);
        if r.3 < GRID_TOP - 4 || r.1 > SH - FOOT_H { continue; }
        let tl = (r.0 + 18, r.1 + 18, r.0 + 70, r.1 + 70);
        let badge = (r.2 - 18 - 128, r.1 + 18, r.2 - 18, r.1 + 44);
        let i = match *row {
            Row::Mod(i) => i,
            Row::Local(li) => {
                let l = &local[li];
                text(dc, fonts[F_ICON], (255, 255, 255), rect(tl), if l.script { "\u{E943}" } else { "\u{EA86}" }, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                text(dc, fonts[F_SMALL], dim, rect(badge), tr!("rust_search.local_mod"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                text(dc, fonts[F_NAME], txt, rect((r.0 + 86, r.1 + 18, badge.0 - 10, r.1 + 44)), &l.name, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                text(dc, fonts[F_SMALL], dim, rect((r.0 + 86, r.1 + 46, r.2 - 18, r.1 + 68)), &l.file, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                text(dc, fonts[F_BODY], mix(dim, txt, 0.25), rect((r.0 + 18, r.1 + 82, r.2 - 18, r.3 - 18)), tr!("rust_search.added_by_hand_to_the"), DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
                continue;
            }
        };
        let (e, ok) = &all[i];
        let (inst, doing, has_tools, has_settings) = vis_meta[k];
        let script = e.file.ends_with(".rhai");
        let (bt, bc) = if *ok { (tr!("rust_search.checked"), acc) } else { (tr!("rust_search.not_checked"), dim) };
        let b = button_rect(r);
        let (label, lc) = if doing { (tr!("rust_search.downloading"), dim) } else if inst { (tr!("rust_search.remove_2"), txt) } else { (tr!("rust_search.install_2"), bg) };
        text(dc, fonts[F_ICON], (255, 255, 255), rect(tl), if script { "\u{E943}" } else { "\u{EA86}" }, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        text(dc, fonts[F_SMALL], bc, rect(badge), bt, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        text(dc, fonts[F_BUTTON], lc, rect(b), label, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        text(dc, fonts[F_NAME], txt, rect((r.0 + 86, r.1 + 18, badge.0 - 10, r.1 + 44)), &e.name, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        let kind = if script { tr!("rust_search.script") } else { tr!("rust_search.commands") };
        let by = if e.author.is_empty() { kind.to_string() } else { trf!("rust_search.label", e.author, kind = kind) };
        text(dc, fonts[F_SMALL], dim, rect((r.0 + 86, r.1 + 46, r.2 - 18, r.1 + 68)), &by, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        text(dc, fonts[F_BODY], mix(dim, txt, 0.25), rect((r.0 + 18, r.1 + 82, r.2 - 18, b.1 - 6)), &e.desc, DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
        let mut free = b.0 - 10;
        if has_tools {
            for (n, (glyph, show)) in [("\u{E9D9}", true), ("\u{E713}", has_settings)].into_iter().enumerate() {
                if !show { continue; }
                let tr = tool_rect(r, n as i32);
                text(dc, fonts[F_GLYPH], txt, rect(tr), glyph, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                free = tr.0 - 10;
            }
        }
        if inst {
            text(dc, fonts[F_SMALL], acc, rect((r.0 + 18, b.1, free, b.3)), &format!("\u{25CF}  {}", tr!("rust_search.installed")), DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }
    RestoreDC(dc, saved);

    // the header and the footer go over the grid on their own background
    fill(dc, 0, 0, w, p(GRID_TOP - 4), bg);
    fill(dc, 0, p(SH - FOOT_H), w, hgt, bg);
    if hover == Some(Hit::Close) {
        fill(dc, p(SW - 46), 0, p(SW), p(TITLE_H), (0xE8, 0x11, 0x23));
    } else if hover == Some(Hit::Min) {
        fill(dc, p(SW - 92), 0, p(SW - 46), p(TITLE_H), c_sel());
    }
    let sb = (SW - SIDE - 280, 62, SW - SIDE, 102);
    with_aa_graphics(dc, |g| {
        rr(g, sb, 20, if hover == Some(Hit::Search) || !filter.is_empty() { c_sel() } else { c_menu_bg() });
        for i in 0..3u8 {
            let l = SIDE + i as i32 * (TAB_W + 10);
            let r = (l, 130, l + TAB_W, 166);
            rr(g, r, 18, if tab == i { acc } else if hover == Some(Hit::Tab(i)) { c_sel() } else { c_menu_bg() });
        }
    });
    text(dc, fonts[F_GLYPH], acc, rect((SIDE - 14, 0, SIDE + 10, TITLE_H)), "\u{E719}", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    text(dc, fonts[F_SMALL], dim, rect((SIDE + 16, 0, SW / 2, TITLE_H)), "WinRust", DT_SINGLELINE | DT_VCENTER);
    text(dc, fonts[F_GLYPH], txt, rect((SW - 92, 0, SW - 46, TITLE_H)), "\u{E921}", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    text(dc, fonts[F_GLYPH], txt, rect((SW - 46, 0, SW, TITLE_H)), "\u{E8BB}", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    text(dc, fonts[F_TITLE], txt, rect((SIDE, 50, SW - 340, 92)), tr!("rust_search.mod_store"), DT_SINGLELINE | DT_VCENTER);
    text(dc, fonts[F_BODY], dim, rect((SIDE, 92, SW - 340, 116)), tr!("rust_search.features_made_by_the_winrust"), DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    text(dc, fonts[F_GLYPH], dim, rect((sb.0 + 14, sb.1, sb.0 + 40, sb.3)), "\u{E721}", DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    let (st_text, st_col) = if filter.is_empty() { (tr!("rust_search.search_mods").to_string(), c_faint()) } else { (format!("{filter}\u{2502}"), txt) };
    text(dc, fonts[F_BODY], st_col, rect((sb.0 + 46, sb.1, sb.2 - 14, sb.3)), &st_text, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    let names = [tr!("rust_search.all"), tr!("rust_search.checked_2"), tr!("rust_search.installed_2")];
    for i in 0..3u8 {
        let l = SIDE + i as i32 * (TAB_W + 10);
        let r = (l, 130, l + TAB_W, 166);
        text(dc, fonts[F_BUTTON], if tab == i { bg } else { txt }, rect(r), &format!("{}  {}", names[i as usize], counts[i as usize]), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }


    // footer
    fill(dc, p(SIDE), p(SH - FOOT_H), p(SW - SIDE), p(SH - FOOT_H) + 1, line);
    for (hit, glyph, label, l, r) in [

        (Hit::Folder, "\u{E838}", tr!("rust_search.mods_folder"), SIDE, SIDE + 160),
        (Hit::Howto, "\u{E897}", tr!("rust_search.how_to_write_mods"), SIDE + 172, SIDE + 380),
        (Hit::NewMod, "\u{E70F}", tr!("rust_search.new_mod"), SIDE + 392, SIDE + 560),
        (Hit::Issue, "\u{E9CE}", tr!("rust_search.report_an_issue"), SIDE + 572, SIDE + 760),
    ] {
        let c = if hover == Some(hit) { acc } else { dim };
        text(dc, fonts[F_GLYPH], c, rect((l, SH - FOOT_H, l + 22, SH)), glyph, DT_SINGLELINE | DT_VCENTER);
        text(dc, fonts[F_BODY], c, rect((l + 26, SH - FOOT_H, r, SH)), label, DT_SINGLELINE | DT_VCENTER);
    }
    if !all.is_empty() || !local.is_empty() {
        let n = trf!("rust_search.mods_installed", all.len() + local.len(), counts[2]);
        text(dc, fonts[F_SMALL], c_faint(), rect((SW / 2, SH - FOOT_H, SW - SIDE, SH)), &n, DT_SINGLELINE | DT_VCENTER | DT_RIGHT);
    }
}

