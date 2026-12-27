//! A missing index is not a search result: it cannot be pinned, copied or opened by Enter.
use super::*;
use winrust_common::shortcuts::{Action, cached, current_mods};

mod elevate;
mod labels;

pub(super) const WM_DRIVES: u32 = WM_APP + 14;

struct Update {
    drives: Vec<char>,
    added: Option<bool>,
}

// One worker at most. WM_DRIVES only wakes the UI: window messages carry no pointers or commands.
static UPDATE: std::sync::Mutex<Option<Update>> = std::sync::Mutex::new(None);

pub(super) fn visible(s: &St) -> bool {
    !s.missing.is_empty() && !s.text.is_empty() && !s.run && s.rename.is_none() && s.menu.is_none() && s.purge.is_none()
}

fn rect(s: &St) -> RECT {
    let p = |v: i32| (s.scale * v as f32).round() as i32;
    let bottom = target_height(s).round() as i32 - p(PAD);
    RECT { left: p(PAD), top: bottom - p(FOOT_H), right: p(W - PAD), bottom }
}

pub(super) fn notice(s: &St) -> Option<(RECT, String)> {
    visible(s).then(|| {
        let key = cached(Action::SearchIndex);
        let hint = if key.is_none() { String::new() } else { format!("   {}", key.display()) };
        let drives = s.missing.iter().map(|d| format!("{d}:")).collect::<Vec<_>>().join(", ");
        (rect(s), format!("{}   ·   {}{hint}", labels::missing(&drives), Action::SearchIndex.label()))
    })
}

pub(super) unsafe fn key(h: HWND, vk: u32) -> bool {
    if !st(|s| visible(s) && s.ta > 0.0 && !s.busy) || !cached(Action::SearchIndex).matches(current_mods(), vk) {
        return false;
    }
    choose(h);
    true
}

pub(super) unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    if !st(|s| visible(s) && !s.busy && PtInRect(&rect(s), POINT { x, y }) != 0) { return false; }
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
        if id <= 0 { return; }
        drives[id as usize - 1]
    };
    if ask_box(h, &labels::confirm(drive), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES {
        check(h, Some(drive));
    }
}

/// Probe when the card opens, never per keystroke. Recheck the signed-in user's exclusions just
/// before UAC as another account may answer it. Only the local confirmation dialog can request a write.
pub(super) fn check(h: HWND, add: Option<char>) {
    if st(|s| std::mem::replace(&mut s.checking_drives, true)) { return; }
    let hw = h as usize;
    std::thread::spawn(move || {
        let mut drives = coverage::missing();
        let added = add.filter(|d| drives.contains(d)).and_then(|d| {
            let result = elevate::request(hw as HWND, d);
            drives = coverage::missing();
            result.map(|ok| ok && !drives.contains(&d))
        });
        *UPDATE.lock().unwrap() = Some(Update { drives, added });
        unsafe { PostMessageW(hw as HWND, WM_DRIVES, 0, 0); }
    });
}

pub(super) unsafe fn receive(h: HWND) {
    let Some(update) = UPDATE.lock().unwrap().take() else { return };
    let open = st(|s| {
        s.checking_drives = false;
        s.missing = update.drives;
        s.th = target_height(s);
        s.ta > 0.0 && !s.run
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
    fn drive_action_is_below_the_rows_and_keeps_the_selection() {
        for count in [0, 1, MAX_ROWS, MAX_ROWS + 20] {
            let s = St { scale: 1.25, text: vec![88], results: vec!["example".into(); count], missing: vec!['D', 'E'], ..St::default() };
            let (r, line) = notice(&s).unwrap();
            assert!(line.contains("D:, E:"));
            assert!(r.top >= ((INPUT_H + PAD + ROW_H * count.clamp(1, MAX_ROWS) as i32) as f32 * s.scale) as i32);
            assert!(r.bottom < target_height(&s) as i32);
            assert_eq!(s.results.len(), count);
        }
    }
}
