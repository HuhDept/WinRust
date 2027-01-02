//! topbar: Dynamic Island frame rendering.

use super::*;

/// Decodes `Opt::IslandOpacity`: `0` follows the taskbar, `1..=101` is an explicit `0..=100`%.
pub(crate) fn decode_island_opacity(raw: u32) -> Option<u8> {
    raw.checked_sub(1).map(|v| v.min(100) as u8)
}
/// Encodes an explicit opacity (`Some(0..=100)`) or "Follow taskbar" (`None` -> `0`) for `Opt::IslandOpacity`.
pub(crate) fn encode_island_opacity(pct: Option<u8>) -> u32 {
    pct.map_or(0, |v| v.min(100) as u32 + 1)
}
/// Resolves Dynamic Island opacity (`0..=100`) from taskbar opacity and `Opt::IslandOpacity`.
/// Unset (`0`) keeps the legacy behavior: follows `bar_opacity` (floored at 40% so a clear bar does not hide
/// the island), or 100% in the macOS/Oxid style. Explicit values (`1..=101`) apply verbatim in every style.
pub(crate) fn resolve_island_opacity(bar_opacity: u8, island_opt: u32, is_mac: bool) -> u8 {
    match decode_island_opacity(island_opt) {
        Some(explicit) => explicit,
        None if is_mac => 100,
        None => bar_opacity.clamp(40, 100),
    }
}
/// Converts an opacity percent (`0..=100`) to a byte alpha (`0..=255`).
pub(crate) fn opacity_to_alpha(pct: u8) -> u8 {
    ((pct.min(100) as u32 * 255 + 50) / 100) as u8
}

/// Applies pill mask coverage (`mask`) and animation fade (`anim_alpha`) on top of background/foreground
/// compositing (`bg_alpha < 255` fades only the pill background, keeping text and controls readable even at 0%).
pub(crate) fn composite_island_pixel(bg: u32, fg: u32, bg_alpha: u8, mask: u8, anim_alpha: u8) -> u32 {
    let scale = mask as u32 * anim_alpha as u32 / 255;
    if scale == 0 {
        return 0;
    }
    if bg_alpha == 255 {
        let (r, g, b) = (((fg >> 16) & 255) * scale / 255, ((fg >> 8) & 255) * scale / 255, (fg & 255) * scale / 255);
        return (scale << 24) | (r << 16) | (g << 8) | b;
    }
    let comp = crate::composite_pixel(bg, fg, bg_alpha);
    if scale == 255 {
        return comp;
    }
    let a = (comp >> 24) * scale / 255;
    let r = ((comp >> 16) & 255) * scale / 255;
    let g = ((comp >> 8) & 255) * scale / 255;
    let b = (comp & 255) * scale / 255;
    (a << 24) | (r << 16) | (g << 8) | b
}

/// The mods' pills side by side in `row`; the ones that do not fit are counted in a last "+2". `colors`: the badge, the text
/// and the count. `px`: padding of a pill, room kept for the count, the count's width, the corner radius, the gap.
unsafe fn mod_pills(dc: HDC, fonts: &Fonts, lines: &[String], row: RECT, colors: (u32, u32, u32), px: [i32; 5]) {
    let (badge, ink, dim) = colors;
    let [pad, keep, count_w, radius, gap] = px;
    let mut x = row.left;
    for (i, line) in lines.iter().enumerate() {
        let left = lines.len() - i;
        let need = crate::widgets::island_line_width(dc, fonts.small, line) + pad;
        if i > 0 && x + need > row.right - if left > 1 { keep } else { 0 } {
            let r = RECT { left: x, right: (x + count_w).min(row.right), ..row };
            if r.right - r.left >= count_w * 2 / 3 {
                round_fill(dc, r, badge, radius as f32);
                SelectObject(dc, fonts.small);
                text(dc, &format!("+{left}"), r, dim, DT_CENTER);
            }
            break;
        }
        let r = RECT { left: x, right: (x + need).min(row.right), ..row };
        if r.right - r.left < count_w { break; }
        round_fill(dc, r, badge, radius as f32);
        crate::widgets::island_paint(dc, fonts.small, line, RECT { left: r.left + pad / 2, right: r.right - pad / 2, ..row }, badge, ink);
        x = r.right + gap;
    }
}

/// Draws the island into a 32-bit top-down DIB and hands it to the layered windows: `resting` is the picture of the
/// monitors whose island stays shut while another one is open.
pub(super) unsafe fn render(hwnd: HWND, m: Option<&crate::quick::Media>, alert: bool, resting: bool) {
    let (shape, phase, timer_end, active) = ST.with_borrow(|s| {
        (if resting { s.rest } else { Shape { w: s.w, h: s.h, alpha: s.alpha, hot: s.hot, hot_f: s.hot_f } }, s.phase, s.timer_end, s.active)
    });
    let Shape { w: lw, h: lh, alpha, hot, hot_f } = shape;
    let dash = winrust_common::style::caelestia() && lh > (COMPACT.1 + EXPANDED_IDLE.1) / 2.0;
    let zoom = if alert { alert_scale() } else if dash { 1.0 } else { island_scale() };
    let scaled = |px: i32| isc(px, zoom);
    let drag = ST.with_borrow(|s| s.seek_drag);
    let hud = ST.with_borrow(|s| s.hud.as_ref().filter(|_| !resting).map(|h| (h.glyph, h.text.clone(), h.level, h.accent)));
    let (w, h) = (sc(lw.round() as i32).max(2), sc(lh.round() as i32).max(2));
    let gap = top_y() - crate::barmon::top();

    let screen = GetDC(null_mut());
    let (dc, bits, mask_ptr) = super::canvas::prepare(screen, w, h);
    if dc.is_null() || bits.is_null() || mask_ptr.is_null() {
        ReleaseDC(null_mut(), screen);
        return;
    }
    let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);

    // 1. the mask: the pill (or the notch, its top corners square under the screen edge) in white, anti-aliased
    px.fill(0);
    let notched = notch() || dash; // the dashboard hangs from the frame: square top corners
    let radius = (h as f32).min(scaled(if notch() { 40 } else { 52 }) as f32); // corner diameter: a capsule while small, soft corners when open
    pill_mask(dc, w, h, radius, notched);
    let mask = std::slice::from_raw_parts_mut(mask_ptr, (w * h) as usize);
    for (dst, p) in mask.iter_mut().zip(px.iter()) {
        *dst = (p >> 8 & 0xFF) as u8; // green channel = coverage
    }
    if dash { super::dashboard::shape(mask, w, h); }

    // 2. the content: black in the macOS style (the island is, whatever the dock's glass), else the bar's colours
    let p = pal();
    let (bg, line, white, dim, accent) = if crate::mac() { (rgb(6, 6, 8), rgb(46, 46, 50), rgb(255, 255, 255), rgb(152, 152, 160), p.accent) } else { (p.bg, p.line, p.text, p.dim, p.accent) };
    // the line at rest is a neutral grey, seen on a light and on a dark screen alike; it turns into the pill as it grows
    let grown = ((lh - NUB.1) / (COMPACT.1 * zoom - NUB.1).max(1.0)).clamp(0.0, 1.0);
    let (bg, line) = (mix(mix(bg, white, 0.5), bg, grown), mix(mix(bg, white, 0.5), line, grown));
    let wash = |k: f32| mix(bg, white, k);
    let dib = |c: u32| (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255); // COLORREF -> DIB pixel
    let line = if dash { bg } else { line }; // no outline where it grows out of the frame
    px.fill(dib(line));
    let inset = sc(1).max(1) as f32;
    let (iy, ih) = if notched { (0.0, h as f32 - inset) } else { (inset, h as f32 - 2.0 * inset) };
    gp_rounded(dc, inset, iy, w as f32 - 2.0 * inset, ih, (radius - 2.0 * inset).max(1.0), notched, 0xFF00_0000 | dib(bg));
    let see = resolve_island_opacity(i18n::style::bar_opacity(), crate::opt(Opt::IslandOpacity), crate::mac());
    let bg_a = opacity_to_alpha(see);
    let interactive = !resting && ST.with_borrow(|s| !s.through);
    let eff_bg_a = if interactive { bg_a.max(1) } else { bg_a };
    let mut bg_snap = Vec::new();
    if bg_a < 255 {
        GdiFlush();
        for p in px.iter_mut() { *p &= 0x00FF_FFFF; }
        bg_snap.extend_from_slice(px);
    }
    let _pm = winrust_common::dwrite::premultiplied_scope(bg_a < 255);
    SetBkMode(dc, TRANSPARENT as i32);
    winrust_common::dwrite::begin_text_frame(dc, w, h); // one pass for all the labels: an open frame draws a dozen
    let fonts = island_fonts(zoom);
    let top_pad = if notch() { scaled(NOTCH_EXTRA as i32) } else { 0 };
    let mid = top_pad + (h - top_pad) / 2;
    let time = clock_time();
    let timer = timer_end != 0;
    let left_ms = timer_end.saturating_sub(now()) as i64 + 999;
    let asking = agent::lock().card.is_some();
    let status = agent::status(now());
    if asking && lh > (COMPACT.1 + 8.0) * zoom {
        card::draw(dc, w, h, top_pad, hot, fonts.semi, fonts.small, card::Colors { bg, white, dim, accent }, zoom);
    } else if !alert && !asking && (dash || lh > (COMPACT.1 + EXPANDED_IDLE.1) * zoom / 2.0) {
        if winrust_common::style::caelestia() {
            super::dashboard::draw(dc, w, m, hot, &fonts);
        } else {
        let y = |v: i32| top_pad + scaled(v);
        let mod_lines = if mod_expanded() { crate::widgets::mod_lines_open() } else { Vec::new() };
        let btns = buttons(w, h, m.is_some(), timer, DATE_W.get(), m.is_none() && !mod_lines.is_empty(), zoom);
        let muted = VOL.get().1;
        // what the button under the pointer does, in the place of the second line
        let label: Option<String> = match hot {
            Some(Btn::Seek) => m.filter(|m| m.len > 0).map(|m| format!("{} / {}", mmss(pos_now(m)), mmss(m.len))),
            Some(Btn::Source) => Some(tr!("topbar.open_the_player").to_string()),
            Some(Btn::Mute) => Some(if muted { tr!("topbar.unmute") } else { tr!("topbar.mute") }.to_string()),
            Some(Btn::Output) => Some(OUTPUT_NAME.with_borrow(|n| if n.is_empty() { tr!("topbar.sound_output").to_string() } else { n.clone() })),
            Some(Btn::Shot) => Some(tr!("topbar.screenshot").to_string()),
            Some(Btn::Timer) if timer => Some(tr!("topbar.k_5_min_right_click_stops").to_string()),
            Some(Btn::Timer) => Some(tr!("topbar.timer_5_min").to_string()),
            _ => None,
        };
        match m {
            Some(m) => {
                // top row: a tile in the accent's tint, title over artist, the equalizer while it plays
                if let Some((r, _)) = btns.iter().find(|(_, b)| *b == Btn::Source).filter(|_| hot == Some(Btn::Source) && has_controls(h, zoom)) {
                    round_fill(dc, *r, wash(0.1), scaled(24) as f32);
                }
                let art = RECT { left: scaled(14), top: y(12), right: scaled(50), bottom: y(48) };
                round_fill(dc, art, mix(bg, accent, 0.28), scaled(18) as f32);
                SelectObject(dc, fonts.art);
                text(dc, G_NOTE, art, accent, DT_CENTER);
                let right = w - scaled(if m.playing { 44 } else { 16 });
                SelectObject(dc, fonts.title);
                let title = if m.title.is_empty() { tr!("topbar.untitled_2") } else { &m.title };
                text(dc, title, RECT { left: scaled(60), top: y(12), right, bottom: y(31) }, white, DT_LEFT);
                SelectObject(dc, fonts.small);
                text(dc, label.as_deref().unwrap_or(&m.artist), RECT { left: scaled(60), top: y(31), right, bottom: y(47) }, dim, DT_LEFT);
                if m.playing {
                    equalizer(dc, w - scaled(36), y(30), phase, accent, zoom);
                }
            }
            None => {
                let end = btns.iter().filter(|(_, b)| *b != Btn::Date).map(|(r, _)| r.left).min().unwrap_or(w) - scaled(6);
                SelectObject(dc, fonts.big);
                text(dc, &time, RECT { left: scaled(16), top: y(8), right: end, bottom: y(42) }, white, DT_LEFT);
                // under them: the date and today's next reminder, the battery at the right
                let cy = h - scaled(19);
                SelectObject(dc, fonts.small);
                match label {
                    Some(l) => text(dc, &l, RECT { left: scaled(17), top: cy - scaled(10), right: w - scaled(16), bottom: cy + scaled(10) }, dim, DT_LEFT),
                    None => {
                        let (pct, ac) = BAT.get();
                        let line2 = match next_reminder() {
                            Some(r) => format!("{}   {r}", long_date()),
                            None => long_date(),
                        };
                        let right = w - scaled(if pct >= 0 { 92 } else { 16 });
                        DATE_W.set(text_size(dc, fonts.small, &line2).0.min(right - scaled(17)));
                        // the date opens the month: under the pointer it lights up like a button
                        let date_hot = hot == Some(Btn::Date);
                        if let Some((r, _)) = btns.iter().find(|(_, b)| *b == Btn::Date).filter(|_| date_hot && has_controls(h, zoom)) {
                            round_fill(dc, *r, wash(0.16), (r.bottom - r.top) as f32);
                        }
                        text(dc, &line2, RECT { left: scaled(17), top: cy - scaled(10), right, bottom: cy + scaled(10) }, if date_hot { white } else { dim }, DT_LEFT);
                        if pct >= 0 {
                            let bat_c = battery_color(pct, ac, SAVER.load(Relaxed), dim);
                            battery(dc, RECT { left: w - scaled(100), top: cy - scaled(10), right: w - scaled(16), bottom: cy + scaled(10) }, pct, ac, bat_c, dim, &fonts, zoom);
                        }
                    }
                }
                if !mod_lines.is_empty() && has_controls(h, zoom) {
                    mod_pills(dc, &fonts, &mod_lines, mod_row(w, h, zoom), (wash(0.1), white, dim), [16, 28, 26, 9, 5].map(scaled));
                }
            }
        }
        if has_controls(h, zoom) {
            for (r, b) in &btns {
                let d = (r.bottom - r.top) as f32;
                // the button under the pointer lights up smoothly instead of snapping on and off
                let hk = if hot == Some(*b) { hot_f.clamp(0.0, 1.0) } else { 0.0 };
                SelectObject(dc, fonts.glyph);
                match b {
                    Btn::Date | Btn::Source => {} // drawn with their lines above
                    Btn::Seek => {
                        let Some(m) = m.filter(|m| m.len > 0) else { continue };
                        let frac = (pos_now(m) as f64 / m.len as f64) as f32;
                        seek_track(dc, *r, frac, crate::opt(Opt::SeekStyle), hk, wash(0.18), mix(wash(0.85), accent, hk), phase, drag);
                    }
                    Btn::Play => {
                        round_fill(dc, *r, mix(accent, white, 0.15 * hk), d);
                        text(dc, if m.is_some_and(|m| m.playing) { "\u{E769}" } else { "\u{E768}" }, *r, on_accent(), DT_CENTER);
                    }
                    Btn::Prev | Btn::Next => {
                        if hk > 0.01 {
                            round_fill(dc, *r, wash(0.16 * hk), d);
                        }
                        text(dc, if *b == Btn::Prev { "\u{E892}" } else { "\u{E893}" }, *r, white, DT_CENTER);
                    }
                    Btn::Timer if timer => {
                        round_fill(dc, *r, mix(bg, accent, 0.45 + 0.15 * hk), d);
                        SelectObject(dc, fonts.semi);
                        text(dc, &mmss(left_ms), *r, white, DT_CENTER);
                    }
                    _ => {
                        let lit = *b == Btn::Mute && muted;
                        round_fill(dc, *r, if lit { mix(bg, accent, 0.45 + 0.15 * hk) } else { wash(0.11 + 0.11 * hk) }, d);
                        let g = match b {
                            Btn::Mute if muted => G_MUTE,
                            Btn::Mute => "\u{E767}",
                            Btn::Output => G_OUTPUT,
                            Btn::Shot => G_SHOT,
                            _ => G_TIMER,
                        };
                        text(dc, g, *r, white, DT_CENTER);
                    }
                }
            }
        }
        }
    } else if h > scaled(16) {
        // the clock at the right end of a pill that shows something else first; returns where that has to end
        let clock_right = || {
            let (left, before) = beside_clock(w, text_size(dc, fonts.semi, &time).0, zoom);
            SelectObject(dc, fonts.semi);
            text(dc, &time, RECT { left, top: top_pad, right: w, bottom: h }, white, DT_LEFT);
            before
        };
        if let Some((glyph, line1, level, hud_accent)) = hud {
            let icon_c = hud_accent.unwrap_or(white);
            let bar_c = icon_c;
            SelectObject(dc, fonts.glyph);
            text(dc, glyph, RECT { left: scaled(9), top: top_pad, right: scaled(33), bottom: h }, icon_c, DT_CENTER);
            if level >= 0 && line1.is_empty() {
                let (x0, x1, th) = (scaled(38), w - scaled(48), scaled(4).max(2));
                let bar = RECT { left: x0, top: mid - th / 2, right: x1, bottom: mid - th / 2 + th };
                round_fill(dc, bar, wash(0.2), th as f32);
                if level > 0 {
                    round_fill(dc, RECT { right: (x0 + (x1 - x0) * level.min(100) / 100).max(x0 + th), ..bar }, bar_c, th as f32);
                }
                SelectObject(dc, fonts.small);
                text(dc, &format!("{level}%"), RECT { left: w - scaled(46), top: top_pad, right: w - scaled(12), bottom: h }, dim, DT_RIGHT);
            } else if level >= 0 {
                // MacBook-style animated alert pill: colored icon + crisp text + capsule level bar on the right
                let bar_w = scaled(54).max(24);
                let th = scaled(5).max(3);
                let bx1 = w - scaled(14);
                let bx0 = (bx1 - bar_w).max(scaled(40));
                SelectObject(dc, fonts.semi);
                text(dc, &line1, RECT { left: scaled(36), top: top_pad, right: bx0 - scaled(8), bottom: h }, white, DT_LEFT);
                let bar = RECT { left: bx0, top: mid - th / 2, right: bx1, bottom: mid - th / 2 + th };
                round_fill(dc, bar, wash(0.22), th as f32);
                if level > 0 {
                    round_fill(dc, RECT { right: (bx0 + (bx1 - bx0) * level.min(100) / 100).max(bx0 + th), ..bar }, bar_c, th as f32);
                }
            } else {
                SelectObject(dc, fonts.semi);
                text(dc, &line1, RECT { left: scaled(38), top: top_pad, right: w - scaled(14), bottom: h }, white, DT_LEFT);
            }
        } else if timer {
            SelectObject(dc, fonts.glyph);
            text(dc, G_TIMER, RECT { left: scaled(8), top: top_pad, right: scaled(32), bottom: h }, accent, DT_CENTER);
            SelectObject(dc, fonts.semi);
            text(dc, &mmss(left_ms), RECT { left: scaled(30), top: top_pad, right: w - scaled(10), bottom: h }, white, DT_CENTER);
        } else if let Some(line) = status.filter(|_| lw > (COMPACT.0 + COMPACT_STATS.0) * zoom / 2.0) {
            round_fill(dc, RECT { left: scaled(12), top: mid - scaled(4), right: scaled(20), bottom: mid + scaled(4) }, accent, scaled(8) as f32);
            // only where the pill would show the clock without a session
            let right = if rest_mode() == 2 || stats() { clock_right() } else { w - scaled(12) };
            SelectObject(dc, fonts.small);
            text(dc, &line, RECT { left: scaled(28), top: top_pad, right, bottom: h }, white, DT_LEFT);
        } else if let Some(m) = m.filter(|m| m.playing) {
            // the clock pill with music: the equalizer, the title, the clock
            equalizer(dc, scaled(12), mid, phase, accent, zoom);
            let right = clock_right();
            SelectObject(dc, fonts.small);
            text(dc, &m.title, RECT { left: scaled(38), top: top_pad, right, bottom: h }, white, DT_LEFT);
        } else if mod_compact() && lw > (COMPACT.0 + 60.0) * zoom {
            // minimized island with selected mod widgets (coloured shapes & labels) right beside the clock
            SelectObject(dc, fonts.semi);
            text(dc, &time, RECT { left: scaled(12), top: top_pad, right: scaled(62), bottom: h }, white, DT_LEFT);
            let row = RECT { left: scaled(66), top: top_pad + scaled(4), right: w - scaled(10), bottom: h - scaled(4) };
            mod_pills(dc, &fonts, &crate::widgets::mod_lines_mini(), row, (wash(0.11), white, dim), [12, 26, 24, 8, 4].map(scaled));
        } else if stats() && lw > (COMPACT.0 + COMPACT_STATS.0) * zoom / 2.0 {
            // the clock, then the processor, the memory and the network
            SelectObject(dc, fonts.semi);
            text(dc, &time, RECT { left: scaled(14), top: top_pad, right: scaled(70), bottom: h }, white, DT_LEFT);
            SelectObject(dc, fonts.small);
            text(dc, &crate::widgets::island_stats(), RECT { left: scaled(70), top: top_pad, right: w - scaled(14), bottom: h }, dim, DT_RIGHT);
        } else {
            SelectObject(dc, fonts.semi);
            text(dc, &time, RECT { left: 0, top: top_pad, right: w, bottom: h }, white, DT_CENTER);
        }
    }

    winrust_common::dwrite::finish_text_frame();

    // 3. coverage -> premultiplied alpha; when bg_a < 255, only the pill background fades while content stays sharp
    GdiFlush();
    let anim_a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if bg_a < 255 {
        for (p, (&b, &c)) in px.iter_mut().zip(bg_snap.iter().zip(mask.iter())) {
            *p = composite_island_pixel(b, *p, eff_bg_a, c, anim_a);
        }
    } else {
        for (p, &c) in px.iter_mut().zip(mask.iter()) {
            *p = composite_island_pixel(0, *p, 255, c, anim_a);
        }
    }

    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let (size, src) = (SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    screens::each(hwnd, |surface, area| {
        if screens::takes(active, surface) == resting {
            return;
        }
        let dst = screens::origin(area, w, gap);
        UpdateLayeredWindow(surface, screen, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
        if IsWindowVisible(surface) == 0 {
            SetWindowPos(surface, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    });
    ST.with_borrow_mut(|s| s.shown = true);
    ReleaseDC(null_mut(), screen);
}
