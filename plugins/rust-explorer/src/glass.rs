//! rust-explorer: see-through folder windows, "Transparency" in the View menu. Off unless chosen.
//!
//! Dark looks get frosted glass: GDI leaves the alpha of what it paints at 0, so Windows adds the window's dark colours
//! to the blurred picture behind it and the text stays crisp. On a light look the same sum turns the background white and
//! dark text into holes, so there the whole window fades a little instead, without a blur.
use super::*;
use crate::ui::pal;
use std::{cell::Cell, sync::{OnceLock, atomic::AtomicU8}};
use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};

pub(super) const FIRST: usize = date_format::LAST + 1;
pub(super) const LAST: usize = FIRST + STEPS.len() - 1;
/// How see-through, in percent, in menu order.
const STEPS: [u8; 4] = [0, 25, 50, 75];
static LEVEL: AtomicU8 = AtomicU8::new(0);

/// What a window wears for a choice.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    Solid,
    /// Blur under a grey tint this bright. Acrylic evens out the brightness of what is behind to that of the tint, so
    /// the tint's brightness sets how much shows, and its alpha hardly anything (measured on Windows 11 26300).
    Frosted(u8),
    /// The whole window at this alpha.
    Faded(u8),
}

/// Anything but one of the offered steps is off.
fn parse(text: &str) -> u8 { text.trim().parse().ok().filter(|v| STEPS.contains(v)).unwrap_or(0) }

fn picked(id: usize) -> Option<u8> { id.checked_sub(FIRST).and_then(|i| STEPS.get(i)).copied() }

fn luma(c: u32) -> u32 { ((c & 0xFF) * 299 + (c >> 8 & 0xFF) * 587 + (c >> 16 & 0xFF) * 114) / 1000 }

/// Goes by the colours in use, not by the style's name: a look may have a background of its own.
fn look(level: u8, bg: u32, text: u32) -> Look {
    let dark = luma(text) > luma(bg);
    match level {
        0 => Look::Solid,
        1..=25 => if dark { Look::Frosted(0x10) } else { Look::Faded(0xF0) },
        26..=50 => if dark { Look::Frosted(0x28) } else { Look::Faded(0xE0) },
        _ => if dark { Look::Frosted(0x40) } else { Look::Faded(0xCC) },
    }
}

fn file() -> std::io::Result<PathBuf> {
    env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
        .map(|p| p.join("rust-explorer").join("transparency.txt"))
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
}

pub(super) fn reload() -> bool {
    let v = file().and_then(fs::read_to_string).map_or(0, |s| parse(&s));
    LEVEL.swap(v, Relaxed) != v
}

fn msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustExplorerTransparency").as_ptr()) })
}

/// Another folder window (of any process) took a new choice, and this one did not have it yet.
pub(super) fn changed(m: u32) -> bool { m >= 0xc000 && m == msg() && reload() }

/// Dresses the top-level window `h`: when it is made, and after each change of the choice or the colours.
pub(super) fn apply(h: HWND) {
    if desk() { return; } // the desktop has the wallpaper for a background
    thread_local!(static WORN: Cell<Look> = const { Cell::new(Look::Solid) }); // a thread has one folder window
    let next = look(LEVEL.load(Relaxed), pal().bg, pal().text);
    let was = WORN.replace(next);
    if was == Look::Solid && next == Look::Solid { return; }
    unsafe {
        match next {
            Look::Frosted(v) => winrust_common::style::set_glass(h, winrust_common::style::rgb(v, v, v), Some(0x33)),
            _ => winrust_common::style::set_glass(h, 0, None),
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if let Look::Faded(a) = next {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            SetLayeredWindowAttributes(h, 0, a, LWA_ALPHA);
        } else if ex & WS_EX_LAYERED as isize != 0 {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        }
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

pub(super) fn pick(h: HWND, id: usize) {
    let Some(next) = picked(id) else { return };
    if next == LEVEL.load(Relaxed) { return; }
    if let Err(e) = file().and_then(|path| winrust_common::style::write_atomic_bytes(&path, format!("{next}\n").as_bytes())) {
        warn(h, &e.to_string());
        return;
    }
    LEVEL.store(next, Relaxed);
    apply(h);
    let m = msg();
    if m != 0 { unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0); } }
}

pub(super) unsafe fn append(m: HMENU) {
    let now = LEVEL.load(Relaxed);
    unsafe {
        let sub = CreatePopupMenu();
        if sub.is_null() { return; }
        for (i, v) in STEPS.into_iter().enumerate() {
            let percent = format!("{v} %");
            let label = if v == 0 { tr!("rust_explorer.transparency_off") } else { &percent };
            menu::item(sub, FIRST + i, "", label, v == now);
        }
        menu::submenu(m, "\u{E81E}", tr!("rust_explorer.transparency"), sub);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: (u32, u32) = (0x0018_1616, 0x00FF_FFFF);
    const LIGHT: (u32, u32) = (0x00F3_F3F3, 0x001A_1A1A);

    #[test]
    fn an_unknown_choice_is_off() {
        for s in ["", "off", "30", "-25", "300"] { assert_eq!(parse(s), 0, "{s}"); }
        for v in STEPS { assert_eq!(parse(&format!("{v}\n")), v); }
    }

    #[test]
    fn menu_ids_name_the_steps_and_nothing_else() {
        assert_eq!((FIRST..=LAST).filter_map(picked).collect::<Vec<_>>(), STEPS);
        assert_eq!((picked(FIRST - 1), picked(LAST + 1)), (None, None));
        const { assert!(FIRST > date_format::LAST && LAST < ownstyle::FIRST); }
    }

    #[test]
    fn dark_looks_frost_and_light_ones_fade_more_with_each_step() {
        assert_eq!((look(0, DARK.0, DARK.1), look(0, LIGHT.0, LIGHT.1)), (Look::Solid, Look::Solid));
        let frost = STEPS[1..].iter().map(|&v| match look(v, DARK.0, DARK.1) { Look::Frosted(v) => v, l => panic!("{l:?}") }).collect::<Vec<_>>();
        let fade = STEPS[1..].iter().map(|&v| match look(v, LIGHT.0, LIGHT.1) { Look::Faded(a) => a, l => panic!("{l:?}") }).collect::<Vec<_>>();
        assert!(frost.is_sorted_by(|a, b| a < b) &&fade.is_sorted_by(|a, b| a > b));
        assert!(fade.iter().all(|&a| a >= 0xCC), "the text fades with the window: it must stay readable");
    }
}
