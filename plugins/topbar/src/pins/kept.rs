//! The pins' icons as the last run had them: at a sign-in the shell takes seconds to give them, and the bar has to wait
//! with its first picture until it has them. Some time later each is compared with the one the shell gives now.

use super::*;
use crate::fly::{AsIcon, Kept, Pictures};

const FILE: &str = "pin-icons.bin";
pub(crate) const TIMER: usize = 62;
const CHECK_AFTER_MS: u32 = 15_000; // the sign-in is over by then
const NEXT_MS: u32 = 250; // one at a time: the bar must not stand still for all of them

thread_local! {
    static PICTURES: RefCell<Option<Pictures>> = const { RefCell::new(None) }; // from the start until they are compared
    static NEXT: Cell<usize> = const { Cell::new(0) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// From here to the comparison `icon` gives kept pictures.
pub(crate) fn begin() { PICTURES.set(Some(winrust_common::pictures::load(FILE))); }

/// The shell's icon of a pin. The pin of our file manager shows that program, whatever its shortcut is for.
unsafe fn from_shell(lnk: &[u16], target: &str, manager: bool) -> HICON {
    if manager { lnk_icon(&wide(target), target) } else { lnk_icon(lnk, target) }
}

/// The icon of a pin: its kept picture during a start, else the shell's.
pub(super) unsafe fn icon(lnk: &[u16], target: &str, manager: bool) -> HICON {
    let px = icon_px();
    let kept = PICTURES.with_borrow(|p| p.as_ref().and_then(|p| p.get(lnk).filter(|k| k.asked == px).cloned()));
    if let Some(ic) = kept.map(|k| k.icon()).filter(|ic| !ic.is_null()) { return ic; }
    let ic = from_shell(lnk, target, manager);
    if PICTURES.with_borrow(|p| p.is_some()) && let Some(new) = Kept::of(ic, px) { note(lnk, new); }
    ic
}

fn note(lnk: &[u16], new: Kept) {
    PICTURES.with_borrow_mut(|p| if let Some(p) = p { p.insert(lnk.to_vec(), new); });
    CHANGED.set(true);
}

pub(crate) unsafe fn check_later(bar: HWND) { SetTimer(bar, TIMER, CHECK_AFTER_MS, None); }

/// TIMER: compares one pin's icon; after the last one the pictures go to the disk and out of memory.
pub(crate) unsafe fn check(bar: HWND) {
    let at = NEXT.get();
    let Some((lnk, target, manager)) = PINS.with_borrow(|p| p.get(at).map(|p| (p.lnk.clone(), p.target.clone(), p.file_manager))) else { return done(bar) };
    NEXT.set(at + 1);
    SetTimer(bar, TIMER, NEXT_MS, None);
    let px = icon_px();
    let ic = from_shell(&lnk, &target, manager);
    let Some(new) = Kept::of(ic, px) else {
        if !ic.is_null() { DestroyIcon(ic); }
        return; // the shell has none now: the pin stays as it is
    };
    if PICTURES.with_borrow(|p| p.as_ref().is_some_and(|p| p.get(&lnk) == Some(&new))) {
        DestroyIcon(ic);
        return;
    }
    note(&lnk, new);
    // by path again: loading an icon can pump messages, and the pins may have moved
    let old = PINS.with_borrow_mut(|p| p.iter_mut().find(|p| p.lnk == lnk).map(|p| std::mem::replace(&mut p.icon, ic)));
    match old {
        Some(old) if !old.is_null() => { mac::forget_icon(old); DestroyIcon(old); }
        Some(_) => {}
        None => { DestroyIcon(ic); return; }
    }
    icon_contrast::clear_cache();
    refresh_buttons();
    InvalidateRect(bar, null(), 0);
    second::invalidate();
}

unsafe fn done(bar: HWND) {
    KillTimer(bar, TIMER);
    let Some(mut all) = PICTURES.take() else { return };
    let n = all.len();
    PINS.with_borrow(|p| all.retain(|k, _| p.iter().any(|p| &p.lnk == k)));
    if (CHANGED.get() || all.len() != n) && let Some(f) = winrust_common::pictures::file(FILE) {
        crate::shared::spawn(move || { let _ = winrust_common::user_fs::run(|| winrust_common::pictures::save(&f, &all)); });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_takes_the_kept_picture_at_the_bars_size_only() {
        unsafe {
            let (lnk, px) = (wide(r"C:\no such folder\App.lnk"), icon_px());
            let kept = |asked| Kept { asked, w: 16, h: 16, px: [10, 20, 30, 255].repeat(256) };
            PICTURES.set(Some(Pictures::from([(lnk.clone(), kept(px))])));
            let ic = icon(&lnk, "", false);
            assert_eq!(Kept::of(ic, px), Some(kept(px)));
            DestroyIcon(ic);
            PICTURES.set(Some(Pictures::from([(lnk.clone(), kept(px + 1))])));
            let ic = icon(&lnk, "", false); // another size: whatever the shell has, never the kept one
            assert_ne!(Kept::of(ic, px + 1), Some(kept(px + 1)));
            if !ic.is_null() { DestroyIcon(ic); }
            PICTURES.set(None);
        }
    }

    /// `cargo test --release -p topbar pin_times -- --ignored --nocapture`
    #[test]
    #[ignore = "measures this PC's pins"]
    fn pin_times() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
            let files = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "lnk")).collect();
            let pins: Vec<_> = load_pin_files(files, None, false).into_iter().map(|p| (p.lnk, p.target)).collect();
            let t = std::time::Instant::now();
            let all: Pictures = pins.iter().filter_map(|(l, g)| { let ic = lnk_icon(l, g); let k = Kept::of(ic, icon_px()); DestroyIcon(ic); Some((l.clone(), k?)) }).collect();
            println!("shell: {} pins in {:?}", all.len(), t.elapsed());
            let f = std::env::temp_dir().join("winrust-pin-times.bin");
            winrust_common::pictures::save(&f, &all).unwrap();
            let t = std::time::Instant::now();
            let made: Vec<HICON> = winrust_common::pictures::parse(&std::fs::read(&f).unwrap()).values().map(|k| k.icon()).collect();
            println!("kept: {} pins in {:?}", made.len(), t.elapsed());
            made.into_iter().for_each(|i| { DestroyIcon(i); });
            std::fs::remove_file(f).unwrap();
        }
    }
}
