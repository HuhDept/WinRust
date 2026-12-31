//! QQ can change its window or notification icon while the shell is flashing a button (#5030).
//! Keep the shortcut and window caches intact. Never query another process from the paint loop.
use super::*;

struct Frame(HICON);
impl Drop for Frame {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { DestroyIcon(self.0); } }
    }
}

struct Alert {
    window: HWND,
    pid: u32,
    started: u64,
    icon: Frame,
}

struct Tray {
    owner: HWND,
    uid: u32,
    pid: u32,
    normal: Vec<u32>,
    changed: Option<(u64, Frame)>,
}

thread_local! {
    static ALERTS: RefCell<Vec<Alert>> = const { RefCell::new(Vec::new()) };
    static TRAY: RefCell<Vec<Tray>> = const { RefCell::new(Vec::new()) };
}

// Icon handles can be copied or reused. Compare a small rendering, including alpha, on updates only.
unsafe fn pixels(icon: HICON) -> Option<Vec<u32>> {
    if icon.is_null() { return None; }
    let mut buf = crate::surface::Surface::default();
    if !buf.resize(null_mut(), 16, 16, true) || buf.bits.is_null() { return None; }
    buf.bits.write_bytes(0, 256);
    if DrawIconEx(buf.dc, 0, 0, icon, 16, 16, 0, null_mut(), DI_NORMAL) == 0 { return None; }
    windows_sys::Win32::Graphics::Gdi::GdiFlush();
    let p = std::slice::from_raw_parts(buf.bits, 256);
    p.iter().any(|&v| v != 0).then(|| p.to_vec())
}

/// NIM_MODIFY may precede HSHELL_FLASH. The tray frees each old handle as it blinks, so own a copy
/// of the last distinct image. Empty and normal frames must not make the application button blink.
pub(crate) unsafe fn tray_frame(x: &TIcon, add: bool) {
    if x.key != "qq.exe" || x.pid == 0 { return; }
    let active = ALERTS.with_borrow(|v| v.iter().any(|a| a.pid == x.pid));
    let pixels = pixels(x.icon);
    TRAY.with_borrow_mut(|t| {
        t.retain(|s| pid_of(s.owner) == s.pid);
        if let Some(s) = t.iter_mut().find(|s| s.owner == x.hwnd && s.uid == x.uid && s.pid == x.pid) {
            if add {
                s.normal = pixels.unwrap_or_default();
                s.changed = None;
            } else if pixels.is_some_and(|p| p != s.normal) {
                let copy = Frame(CopyIcon(x.icon));
                if !copy.0.is_null() { s.changed = Some((now_ms(), copy)); }
            } else if !active {
                s.changed = None;
            }
        } else if let Some(normal) = pixels {
            t.push(Tray { owner: x.hwnd, pid: x.pid, uid: x.uid, normal, changed: None });
        }
    });
    // An icon behind the chevron may not otherwise invalidate either taskbar.
    if active {
        let bar = BAR.load(Relaxed) as HWND;
        if !bar.is_null() { InvalidateRect(bar, null(), 0); second::invalidate(); }
    }
}

/// Exact window first. A hidden sender may stand for a single visible button, never another chat.
unsafe fn target(w: HWND, pid: u32, wins: &[HWND]) -> bool {
    if pid == 0 || pid_of(w) != pid { return false; }
    if wins.contains(&w) { return true; }
    if IsWindowVisible(w) != 0 || !wins.iter().any(|&h| pid_of(h) == pid) { return false; }
    BTNS.with_borrow(|b| !b.iter().any(|b| b.wins.iter().any(|&h| !wins.contains(&h) && pid_of(h) == pid)))
}

unsafe fn window_frame(w: HWND, pid: u32) -> Frame {
    let normal = BTNS.with_borrow(|buttons| buttons.iter().find(|b| target(w, pid, &b.wins)).map_or(null_mut(), |b| {
        b.pin.and_then(|i| PINS.with_borrow(|pins| pins.get(i).map(|p| p.icon))).unwrap_or(b.icon)
    }));
    let base = pixels(normal);
    for kind in [0, 2, 1] { // ICON_SMALL, ICON_SMALL2, ICON_BIG
        let mut h = 0;
        if SendMessageTimeoutW(w, WM_GETICON, kind, 0, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 20, &mut h) == 0 { break; }
        if h == 0 || h == GetClassLongPtrW(w, GCLP_HICON) || h == GetClassLongPtrW(w, GCLP_HICONSM) { continue; }
        if pixels(h as HICON).is_some_and(|p| Some(&p) != base.as_ref()) {
            return Frame(CopyIcon(h as HICON));
        }
    }
    Frame(null_mut())
}

pub(crate) unsafe fn refresh(w: HWND) {
    if exe_of(w).rsplit('\\').next() != Some("qq.exe") { return; }
    let pid = pid_of(w);
    if pid == 0 { return; }
    let icon = window_frame(w, pid);
    // WM_GETICON can pump messages. Recheck the request before saving the copy.
    if pid_of(w) != pid || !FLASH.with_borrow(|f| f.contains(&w)) { return; }
    update_window(w, pid, icon);
}

fn update_window(w: HWND, pid: u32, icon: Frame) {
    ALERTS.with_borrow_mut(|v| {
        if let Some(i) = v.iter().position(|a| a.window == w) {
            let mut old = v.remove(i);
            if old.pid == pid {
                // HSHELL_REDRAW can report the normal class icon between two attention pulses.
                if !icon.0.is_null() { old.icon = icon; }
                v.push(old);
                return;
            }
        }
        v.push(Alert { window: w, pid, started: unsafe { now_ms() }, icon });
    });
}

pub(crate) fn prune() {
    ALERTS.with_borrow_mut(|v| v.retain(|a| {
        if FLASH.with_borrow(|f| f.contains(&a.window)) { return true; }
        TRAY.with_borrow_mut(|t| t.iter_mut().filter(|s| s.pid == a.pid).for_each(|s| s.changed = None));
        false
    }));
}

/// Alert lifetime is independent of the lit phase. Respect quiet mode and disabled attention.
pub(crate) unsafe fn for_button(wins: &[HWND]) -> HICON {
    ALERTS.with_borrow(|v| {
        if v.is_empty() || wins.is_empty() || attention_mode() == attention::Mode::Off { return null_mut(); }
        let Some(a) = v.iter().rev().find(|a| target(a.window, a.pid, wins)) else { return null_mut() };
        // Never carry a previous conversation's frame into an unrelated request.
        if v.iter().any(|b| b.pid == a.pid && !target(b.window, b.pid, wins)) { return a.icon.0; }
        let since = a.started.saturating_sub(1500);
        TRAY.with_borrow(|t| t.iter().filter(|s| s.pid == a.pid).filter_map(|s| {
            let (time, frame) = s.changed.as_ref()?;
            if *time < since { return None; }
            TAPPS.with_borrow(|icons| icons.iter().any(|x| {
                x.hwnd == s.owner && x.uid == s.uid && x.pid == a.pid && x.key == "qq.exe"
            })).then_some((*time, frame.0))
        }).max_by_key(|&(time, _)| time).map_or(a.icon.0, |(_, icon)| icon))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_compare_by_image_instead_of_handle() {
        unsafe {
            let source = LoadIconW(null_mut(), IDI_INFORMATION);
            let copy = Frame(CopyIcon(source));
            assert!(pixels(copy.0).is_some());
            assert_eq!(pixels(source), pixels(copy.0));
            assert_ne!(pixels(LoadIconW(null_mut(), IDI_WARNING)), pixels(copy.0));
            assert_eq!(pixels(null_mut()), None);
        }
    }

    #[test]
    fn only_a_changed_frame_from_the_flashing_owner_can_replace_the_button() {
        unsafe {
            let w = GetDesktopWindow();
            let pid = pid_of(w);
            let mut x = TIcon {
                hwnd: w, uid: 7, guid: [0; 16], pid, icon: LoadIconW(null_mut(), IDI_INFORMATION),
                cb: 0, ver: 0, hidden: false, standard_tip: false, tip: String::new(),
                key: "qq.exe".into(), overflow_key: String::new(),
            };
            tray_frame(&x, true);
            let old = TAPPS.replace(Vec::new());
            let change = |x: &mut TIcon, h| {
                x.icon = h;
                tray_frame(x, false);
            };
            change(&mut x, LoadIconW(null_mut(), IDI_WARNING));
            let changed = x.icon;
            TAPPS.set(vec![x]);
            assert!(for_button(&[w]).is_null());
            ALERTS.set(vec![Alert { window: w, pid, started: now_ms(), icon: Frame(null_mut()) }]);
            let saved = for_button(&[w]);
            assert_ne!(saved, changed);
            assert_eq!(pixels(saved), pixels(changed));
            TAPPS.with_borrow_mut(|t| t[0].pid = 0);
            assert!(for_button(&[w]).is_null());
            TAPPS.with_borrow_mut(|t| {
                t[0].pid = pid;
                change(&mut t[0], LoadIconW(null_mut(), IDI_INFORMATION));
            });
            assert_eq!(for_button(&[w]), saved);
            TAPPS.with_borrow_mut(|t| change(&mut t[0], null_mut()));
            assert_eq!(for_button(&[w]), saved);
            let next = LoadIconW(null_mut(), IDI_ERROR);
            TAPPS.with_borrow_mut(|t| change(&mut t[0], next));
            assert_eq!(pixels(for_button(&[w])), pixels(next));
            prune();
            assert!(for_button(&[w]).is_null());
            update_window(w, pid, Frame(null_mut()));
            assert!(for_button(&[w]).is_null());
            TAPPS.set(old);
            TRAY.set(Vec::new());
            ALERTS.set(Vec::new());
        }
    }

    #[test]
    fn only_the_highlight_blinks_and_a_blank_redraw_keeps_the_sender() {
        unsafe {
            let w = GetDesktopWindow();
            let pid = pid_of(w);
            let sender = LoadIconW(null_mut(), IDI_WARNING);
            let normal = LoadIconW(null_mut(), IDI_INFORMATION);
            let old = FLASH.replace(vec![w]);
            update_window(w, pid, Frame(CopyIcon(sender)));
            let mut buf = crate::surface::Surface::default();
            assert!(buf.resize(null_mut(), 16, 16, true));
            let draw = |lit| {
                buf.bits.write_bytes(0, 256);
                task_icon(buf.dc, normal, 0, 0, 16, lit, &[w]);
                windows_sys::Win32::Graphics::Gdi::GdiFlush();
                std::slice::from_raw_parts(buf.bits, 256).to_vec()
            };
            let on = draw(true);
            assert_eq!(Some(&on), pixels(sender).as_ref());
            update_window(w, pid, Frame(null_mut()));
            assert_eq!(draw(false), on);
            assert_eq!(draw(true), on);
            FLASH.set(Vec::new());
            prune();
            assert_ne!(draw(false), on);
            FLASH.set(old);
        }
    }

    #[test]
    fn clearing_attention_drops_the_temporary_icon() {
        unsafe {
            let w = GetDesktopWindow();
            let pid = pid_of(w);
            let icon = Frame(CopyIcon(LoadIconW(null_mut(), IDI_INFORMATION)));
            let saved = icon.0;
            ALERTS.with_borrow_mut(|v| v.push(Alert { window: w, pid, started: now_ms(), icon }));
            let old = FLASH.replace(vec![w]);
            assert_ne!(saved, null_mut());
            assert_eq!(for_button(&[null_mut(), w]), saved);
            assert!(for_button(&[]).is_null());
            FLASH.set(Vec::new());
            prune();
            assert!(for_button(&[w]).is_null());
            FLASH.set(old);
        }
    }
}
