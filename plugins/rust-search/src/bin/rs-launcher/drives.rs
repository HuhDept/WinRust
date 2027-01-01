//! A missing index is not a search result: it cannot be pinned, copied or opened by Enter.
use super::*;
use winrust_common::shortcuts::{Action, cached, current_mods};

mod elevate;
mod labels;

pub(super) const WM_DRIVES: u32 = WM_APP + 14;

struct Update {
    report: coverage::Report,
    requested: bool,
    added: Option<bool>,
}

// One worker at most. WM_DRIVES only wakes the UI: window messages carry no pointers or commands.
static UPDATE: std::sync::Mutex<Option<Update>> = std::sync::Mutex::new(None);

pub(super) fn visible(s: &St) -> bool {
    !s.checking_drives && !s.missing.is_empty() && !s.text.is_empty() && !s.run && s.rename.is_none() && s.menu.is_none() && s.purge.is_none()
}

/// On short work areas scroll the results, keeping the action inside the card even at high DPI.
pub(super) fn rows(s: &St) -> usize {
    if !visible(s) || s.room <= 0 { return MAX_ROWS; }
    let fixed = history_h(s) + INPUT_H + 2 * (PAD + FOOT_H);
    (((s.room as f32 / s.scale) as i32 - fixed) / ROW_H).clamp(1, MAX_ROWS as i32) as usize
}

fn rect(s: &St) -> RECT {
    let p = |v: i32| (s.scale * v as f32).round() as i32;
    let bottom = target_height(s).round() as i32 - p(PAD);
    RECT { left: p(PAD), top: bottom - p(FOOT_H), right: p(W - PAD), bottom }
}

pub(super) fn notice(s: &St) -> Option<(RECT, String)> {
    visible(s).then(|| {
        let drives = s.missing.iter().map(|d| format!("{d}:")).collect::<Vec<_>>().join(", ");
        if s.needs_install { return (rect(s), format!("{}   ·   {}", labels::missing(&drives), labels::reinstall())); }
        let key = cached(Action::SearchIndex);
        let hint = if key.is_none() { String::new() } else { format!("   {}", key.display()) };
        (rect(s), format!("{}   ·   {}{hint}", labels::missing(&drives), Action::SearchIndex.label()))
    })
}

pub(super) unsafe fn key(h: HWND, vk: u32) -> bool {
    if !st(|s| visible(s) && s.open && !s.busy && !s.needs_install) || !cached(Action::SearchIndex).matches(current_mods(), vk) {
        return false;
    }
    choose(h);
    true
}

pub(super) unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    if !st(|s| visible(s) && !s.busy && !s.needs_install && PtInRect(&rect(s), POINT { x, y }) != 0) { return false; }
    choose(h);
    true
}

unsafe fn choose(h: HWND) {
    let (drives, r) = st(|s| (s.missing.clone(), rect(s)));
    let drive = if drives.len() == 1 {
        drives[0]
    } else {
        let menu = CreatePopupMenu();
        if menu.is_null() { return; }
        for (i, d) in drives.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, i + 1, wide(&format!("&{d}:")).as_ptr());
        }
        let mut p = POINT { x: r.left, y: r.bottom };
        ClientToScreen(h, &mut p);
        st(|s| s.busy = true);
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, h, null());
        st(|s| s.busy = false);
        DestroyMenu(menu);
        let Some(&d) = drives.get((id as usize).wrapping_sub(1)) else { return };
        d
    };
    if ask_box(h, &labels::confirm(drive), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES {
        check(h, Some(drive));
    }
}

/// Probe when the card opens, never per keystroke. Recheck the signed-in user's exclusions just
/// before UAC as another account may answer it. Only the local confirmation dialog can request a write.
pub(super) fn check(h: HWND, add: Option<char>) {
    if st(|s| std::mem::replace(&mut s.checking_drives, true)) { return; }
    if add.is_some() {
        st(|s| s.busy = true);
        unsafe { start_anim(h); }
    }
    let hw = h as usize;
    std::thread::spawn(move || {
        let mut report = coverage::missing();
        let added = add.filter(|d| !report.needs_install && report.drives.contains(d)).and_then(|d| {
            let result = elevate::request(hw as HWND, d);
            report = coverage::missing();
            result.map(|ok| ok && !report.drives.contains(&d))
        });
        *UPDATE.lock().unwrap() = Some(Update { report, added, requested: add.is_some() });
        unsafe { PostMessageW(hw as HWND, WM_DRIVES, 0, 0); }
    });
}

pub(super) unsafe fn receive(h: HWND) {
    let Some(update) = UPDATE.lock().unwrap().take() else { return };
    let open = st(|s| {
        s.checking_drives = false;
        if update.requested { s.busy = false; }
        s.missing = update.report.drives;
        s.needs_install = update.report.needs_install;
        if visible(s) {
            s.top = lines::reveal(&s.lines, s.top, rows(s), content_h(s), s.sel);
        }
        s.open && !s.run
    });
    if open {
        start_anim(h);
        InvalidateRect(h, null(), 0);
        if let Some(ok) = update.added {
            let icon = if ok { MB_ICONINFORMATION } else { MB_ICONWARNING };
            ask_box(h, labels::outcome(ok), MB_OK | icon);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_offer_a_stale_action_while_checking() {
        let s = St { text: vec![88], checking_drives: true, missing: vec!['D'], ..St::default() };
        assert!(!visible(&s));
    }

    #[test]
    fn no_index_owner_means_no_action() {
        let s = St { scale: 1.0, text: vec![88], needs_install: true, missing: vec!['D'], ..St::default() };
        let (r, text) = notice(&s).unwrap();
        assert!(text.contains(labels::reinstall()));
        st(|state| *state = s);
        assert!(!unsafe { click(null_mut(), r.left + 1, r.top + 1) });
        st(|state| *state = St::default());
    }

    #[test]
    fn notice_stays_reachable_in_a_small_work_area() {
        for scale in [1.25, 1.5, 2.0] {
            let mut s = St { scale, text: vec![88], results: (0..12).map(|i| format!(r"C:\x\f{i}.txt")).collect(), missing: vec!['D'], ..St::default() };
            s.rebuild();
            let (_, y) = s.card_position(RECT { left: -1920, top: -720, right: 0, bottom: 0 });
            s.edit.history.push("old query".into());
            assert!(y + rect(&s).bottom <= 0);
            st(|state| *state = s);
            move_sel(11);
            // the last row (index 11) is selected and visible in the list window, whatever the room
            st(|s| {
                assert_eq!(s.sel, 11);
                let win = lines::window(&s.lines, s.top, rows(s), content_h(s));
                assert!(win.iter().any(|sh| s.lines[sh.line] == lines::Line::Row(11)), "selected row not visible");
            });
            assert_eq!(row_at(st(|s| rect(s).top)), None);
            st(|state| *state = St::default());
        }
    }

    #[test]
    fn drive_action_is_below_the_rows_and_keeps_the_selection() {
        for count in [0, 1, MAX_ROWS, MAX_ROWS + 20] {
            let mut s = St { scale: 1.25, text: vec![88], results: (0..count).map(|i| format!(r"C:\x\example{i}.txt")).collect(), missing: vec!['D', 'E'], ..St::default() };
            s.rebuild();
            let (r, line) = notice(&s).unwrap();
            assert!(line.contains("D:, E:"));
            // the notice sits under the footer, never over the rows or the empty-state message
            // empty results show the empty-state message and no footer; otherwise the footer ends the content area
            let above = if count == 0 { INPUT_H + PAD + EMPTY_H } else { INPUT_H + PAD + CONTENT_H + FOOT_H };
            assert!(r.top >= (above as f32 * s.scale) as i32 - 1, "count {count}: notice top {}", r.top);
            assert!(r.bottom < target_height(&s) as i32);
            assert_eq!(s.results.len(), count);
        }
    }
}
