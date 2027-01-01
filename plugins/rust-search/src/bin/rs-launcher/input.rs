use crate::*;

pub(crate) fn move_sel(delta: isize) {
    st(|s| {
        if s.results.is_empty() || s.rename.is_some() {
            return;
        }
        let mut sel = s.sel;
        let mut left = delta;
        while left != 0 {
            let Some(next) = lines::step_row(&s.lines, sel, left.signum() as i32) else { break };
            sel = next;
            left -= left.signum();
        }
        if std::mem::replace(&mut s.sel, sel) != sel {
            s.set_stale(false); // picked among the rows on screen: Enter opens that one
        }
        s.top = lines::reveal(&s.lines, s.top, drives::rows(s), content_h(s), s.sel);
    });
}

pub(crate) fn row_at(y: i32) -> Option<usize> {
    st(|s| {
        let rows_top = (history_h(s) + INPUT_H + PAD) as f32 * s.scale;
        let dy = (y as f32 - rows_top) / s.scale.max(f32::EPSILON);
        if s.purge.is_some() || dy < 0.0 {
            return None;
        }
        lines::row_at(&s.lines, s.top, drives::rows(s), content_h(s), dy)
    })
}

/// Whether device x lies in the result list pane (the details pane on the right does not select rows).
pub(crate) fn over_list(x: i32) -> bool {
    st(|s| x < (LIST_W as f32 * s.scale) as i32)
}

/// How many result rows one Page Up / Page Down moves: the rows the list window shows.
pub(crate) fn page() -> usize {
    st(|s| lines::page(&s.lines, s.top, drives::rows(s), content_h(s)))
}

/// A click on one of the details pane's buttons (Open / Show in folder).
pub(crate) fn detail_click(x: i32, y: i32) -> Option<detail::PaneAction> {
    st(|s| {
        if !s.open || s.results.is_empty() || s.purge.is_some() || s.menu.is_some() {
            return None;
        }
        // the pane is cut at the bottom of the list area on a short screen: nothing below it is clickable
        if y as f32 >= (history_h(s) + INPUT_H + PAD + content_h(s)) as f32 * s.scale {
            return None;
        }
        let has_folder = s.results.get(s.sel).is_some_and(|r| !s.run && has_folder(r));
        detail::hit(s.scale, has_folder, x, y)
    })
}

/// Win32 delivers a supplementary character as two WM_CHAR UTF-16 units. Insert both or neither.
const MAX_UNITS: usize = 200;

pub(crate) fn completion(q: &str) -> usize {
    quick::expression(q).map_or(0, |(_, count)| {
        if count > 0 && q.encode_utf16().count() + count <= MAX_UNITS && quick::calc(q).is_some() { count } else { 0 }
    })
}

pub(crate) fn append_input(s: &mut St, c: u16) -> bool {
    if (0xd800..0xdc00).contains(&c) {
        s.pending_input = Some(c);
        return false;
    }
    let prior = s.pending_input.take();
    let mut units = [c, 0];
    let len = if (0xdc00..0xe000).contains(&c) {
        let Some(high) = prior else { return false };
        units = [high, c];
        2
    } else {
        1
    };
    s.replace_edit(&units[..len])
}

pub(crate) unsafe fn on_char(h: HWND, c: u16) {
    if c >= 0x20 && c != 0x7f && st(|s| s.menu.is_none() && s.purge.is_none() && append_input(s, c)) {
        text_changed(h);
    }
}

pub(crate) unsafe fn text_changed(h: HWND) {
    st(|s| { s.pending_input = None; s.caret = true; });
    QUERY_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst); // any answer still in flight is for older text
    if st(|s| s.rename.is_some()) {
        // editing a file name: the results must stay put
    } else if st(|s| s.run) {
        // Run mode: the history is local and quick; the entries of a typed folder come later (WM_FOLDER)
        read_typed_folder(h);
        let (res, src): (Vec<_>, Vec<_>) = st(|s| run::suggest(&String::from_utf16_lossy(&s.text), &run::history(), &s.programs, Some(&s.folder))).into_iter().unzip();
        apply_results(h, res);
        st(|s| s.run_src = src);
    } else if st(|s| s.text.is_empty()) {
        KillTimer(h, T_DEBOUNCE);
        apply_recent(h);
    } else {
        st(|s| s.set_stale(true));
        SetTimer(h, T_DEBOUNCE, 70, None); // wait for a pause in typing before asking
    }
    ime_follow(h); // the caret moved with the text: keep the candidate list under it
    InvalidateRect(h, null(), 0);
}

/// Fonts and frame in the Windows 11 look: at start, when the topbar broadcasts a style change, and when Windows'
/// app mode (light / dark) flipped since the last open. Sizes are the Segoe UI Variable ramp of Windows 11.
pub(crate) unsafe fn apply_style(main: HWND) {
    native::refresh_from_system();
    let scale = st(|s| s.scale);
    let font = |px: i32, weight: i32, face: &str| {
        CreateFontW(-((px as f32 * scale).round() as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, wide(face).as_ptr()) as isize
    };
    // Segoe UI Variable Text on Windows 11 (the Windows message face otherwise), the real Fluent Icons face for glyphs.
    let face = winrust_common::style::sans_face();
    let icons = winrust_common::style::icon_face();
    let fonts = [
        font(18, 400, face),  // F_INPUT    search box text
        font(14, 400, face),  // F_NAME     result title, purge body
        font(12, 400, face),  // F_PATH     path line, chips, menu items, property rows
        font(16, 400, icons), // F_ICON     Fluent glyphs in rows
        font(12, 400, face),  // F_HINT     footer hints, tags
        font(14, 600, face),  // F_STRONG   section headings, buttons, purge titles
        font(16, 600, face),  // F_TILE     details pane name
        font(22, 400, icons), // F_ICON_BIG large glyph in the details tile
    ];
    for f in st(|s| std::mem::replace(&mut s.fonts, fonts)) {
        if f != 0 {
            DeleteObject(f as _);
        }
    }
    // Windows 11: 8 px rounded corners, dark/light frame from the native palette, 1 px border colour. Windows 10
    // rejects the corner attribute (the card then clips itself with a region, see `step`).
    let round = 2i32;
    let dark = !native::is_light() as i32;
    let border = rgb(n_border()) as i32;
    let hr = DwmSetWindowAttribute(main, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(main, 20, &dark as *const _ as _, 4);
    DwmSetWindowAttribute(main, 34, &border as *const _ as _, 4);
    st(|s| s.round_with_region = use_region_fallback(hr, false));
    SetWindowRgn(main, null_mut(), 1);
}


pub(crate) unsafe fn handle_pointer(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let res = match m {
        WM_LBUTTONDOWN => {
            editor::press(h, lp as i16 as i32, (lp >> 16) as i16 as i32, false);
            0
        }
        WM_LBUTTONDBLCLK => {
            editor::press_word(h, lp as i16 as i32, (lp >> 16) as i16 as i32);
            0
        }
        WM_CAPTURECHANGED => { st(|s| s.edit.drag = false); 0 }
        WM_MOUSEMOVE => {
            // Windows also sends this when the content under a *still* cursor changes (window appears,
            // rows move), and a resting hand jitters: only a real movement (>= 8 px) may take the
            // selection away from the keyboard.
            let pos = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            if st(|s| s.edit.drag) { editor::press(h, pos.0, pos.1, true); return Some(0); }
            if st(|s| s.purge.is_some()) {
                if let Some(i) = purge_hit(pos.0, pos.1) {
                    let changed = st(|s| match s.purge.as_mut() {
                        Some(Purge::Confirm { hot, .. } | Purge::Done { hot, .. }) => std::mem::replace(hot, i) != i,
                        _ => false,
                    });
                    if changed {
                        InvalidateRect(h, null(), 0);
                    }
                }
                return Some(0);
            }
            if let Some(hit) = menu_hit(pos.0, pos.1) {
                if let Some(i) = hit {
                    if st(|s| s.menu.as_mut().is_some_and(|m| std::mem::replace(&mut m.hot, i) != i)) {
                        InvalidateRect(h, null(), 0);
                    }
                }
                return Some(0);
            }
            let moved = st(|s| {
                let far = (pos.0 - s.mouse.0).abs() + (pos.1 - s.mouse.1).abs() >= 8;
                if far {
                    s.mouse = pos;
                }
                far
            });
            // only the result list selects rows; the details pane on the right never changes the selection
            if let Some(i) = moved.then(|| over_list(pos.0).then(|| row_at(pos.1)).flatten()).flatten() {
                if st(|s| std::mem::replace(&mut s.sel, i)) != i {
                    start_anim(h);
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            if st(|s| s.menu.is_some() || s.purge.is_some()) {
                return Some(0);
            }
            thread_local!(static WHEEL: std::cell::Cell<i32> = const { std::cell::Cell::new(0) }); // a touchpad sends parts of a notch
            let d = i32::from((wp >> 16) as i16);
            let sum = if WHEEL.get().signum() * d < 0 { d } else { WHEEL.get() + d }; // turning back starts over
            WHEEL.set(sum % 120);
            if sum / 120 != 0 {
                move_sel(-(sum / 120) as _);
                start_anim(h);
            }
            0
        }
        winrust_common::touch::WM_GESTURENOTIFY => {
            winrust_common::touch::allow_vertical_pan(h);
            DefWindowProcW(h, m, wp, lp)
        }
        winrust_common::touch::WM_GESTURE => {
            if let Some(steps) = winrust_common::touch::vertical_pan_steps(h, lp, 28) {
                if steps != 0 && !st(|s| s.menu.is_some() || s.purge.is_some()) {
                    move_sel(steps as isize);
                    start_anim(h);
                }
                0
            } else {
                DefWindowProcW(h, m, wp, lp)
            }
        }
        WM_LBUTTONUP => {
            if st(|s| std::mem::take(&mut s.edit.drag)) { ReleaseCapture(); return Some(0); }
            if st(|s| s.purge.is_some()) {
                if let Some(i) = purge_hit((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32) {
                    purge_press(h, i);
                }
                return Some(0);
            }
            match menu_hit((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32) {
                Some(Some(i)) => { run_menu(h, i); return Some(0); }
                Some(None) => { close_menu(h); return Some(0); }
                None => {}
            }
            if st(|s| !s.open) { return Some(0); } // hidden: a double click's second press must not open the row again
            let (cx, cy) = (lp as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            if let Some(act) = detail_click(cx, cy) {
                match act {
                    detail::PaneAction::Open => open(h, false),
                    detail::PaneAction::Folder => open(h, true),
                }
                return Some(0);
            }
            if drives::click(h, cx, cy) { return Some(0); }
            if over_list(cx) && let Some(i) = row_at(cy) {
                st(|s| s.sel = i);
                open(h, false);
            }
            0
        }
        WM_RBUTTONUP => {
            finish_ime(h);
            let (x, y) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            match row_at(y).filter(|_| over_list(x)) {
                Some(i) if st(|s| s.rename.is_none() && s.purge.is_none() && s.results.get(i).is_some_and(|r| s.run || quick::split(r).is_none())) => open_menu(h, i, x, y),
                _ => close_menu(h),
            }
            0
        }
        _ => return None,
    };
    Some(res)
}
