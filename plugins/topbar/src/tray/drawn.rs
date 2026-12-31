//! topbar: tray: what the bars draw of it, and the end of an icon.
use super::*;
use std::hash::{Hash, Hasher};

/// Hashes what the bars draw of the tray: the icons kept on them, in their order, and whether the chevron is there. The icons
/// behind the chevron change as often as their apps like (a temperature, a processor meter): each change used to paint the
/// whole bar again, with nothing new on it.
pub(crate) unsafe fn drawn_sig(h: &mut impl Hasher) {
    chevron_shown().hash(h);
    let bars = [bar_idx(), second::tray_drawn()];
    TAPPS.with_borrow(|t| for bar in &bars {
        bar.len().hash(h);
        bar.iter().filter_map(|&i| t.get(i)).for_each(|x| (x.hwnd as usize, x.uid, x.icon as usize).hash(h));
    });
}

/// Frees our copy of a tray icon and what was drawn from it: Windows may give its handle to the next icon.
pub(crate) unsafe fn free_icon(icon: HICON) {
    if !icon.is_null() {
        crate::icon_contrast::forget(icon);
        DestroyIcon(icon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(uid: u32, key: &str) -> TIcon {
        TIcon {
            hwnd: null_mut(), uid, guid: [0; 16], pid: 0, icon: (uid as usize * 100) as HICON, cb: 0, ver: 0, hidden: false,
            standard_tip: false, tip: String::new(), key: key.into(), overflow_key: uid.to_string(),
        }
    }

    fn sig() -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        unsafe { drawn_sig(&mut h) };
        h.finish()
    }

    /// One icon kept on the bar, two behind the chevron.
    fn with_tray(f: impl FnOnce()) {
        let apps = TAPPS.replace(vec![icon(1, "kept.exe"), icon(2, "meter.exe"), icon(3, "sensor.exe")]);
        let shown = SHOWN.replace(Some(vec!["kept.exe".into()]));
        let all = TEST_SHOW_ALL.replace(Some(false));
        f();
        TEST_SHOW_ALL.set(all);
        SHOWN.set(shown);
        TAPPS.set(apps);
    }

    #[test]
    fn an_icon_behind_the_chevron_never_repaints_the_bar() {
        with_tray(|| {
            let before = sig();
            TAPPS.with_borrow_mut(|t| (t[1].icon, t[1].tip) = (999usize as HICON, "CPU 61%".into()));
            assert_eq!(sig(), before, "a meter behind the chevron is not on the bar");
            TAPPS.with_borrow_mut(|t| drop(t.remove(2)));
            assert_eq!(sig(), before, "the chevron still has an icon to show");
        });
    }

    #[test]
    fn what_the_bar_draws_of_the_tray_repaints_it() {
        with_tray(|| {
            let before = sig();
            TAPPS.with_borrow_mut(|t| t[0].icon = 999usize as HICON);
            let replaced = sig();
            assert_ne!(replaced, before, "an icon on the bar was replaced");
            TAPPS.with_borrow_mut(|t| t[0].tip = "one new message".into());
            assert_eq!(sig(), replaced, "the text shows on hover only");
            TAPPS.with_borrow_mut(|t| t.truncate(1));
            assert_ne!(sig(), replaced, "nothing is hidden any more: the chevron goes");
            let alone = sig();
            TAPPS.with_borrow_mut(|t| t[0].hidden = true);
            assert_ne!(sig(), alone, "its app took the icon back");
        });
    }
}
