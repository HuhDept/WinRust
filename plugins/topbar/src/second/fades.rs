//! The hover fades of the other monitors' bars. The main bar keeps its own in `HV`, by the same button numbers, so each of
//! these bars has a map of its own that stands in for it while the bar is drawn.
use super::*;

type Fades = HashMap<i32, (f32, u64)>;

#[derive(Default)]
struct State {
    hover: Fades,
    press: Option<(i32, u64)>,
}

pub(super) unsafe fn press_app(hwnd: HWND, index: i32) {
    if index <= 0 { return; }
    let start = now_ms();
    KEPT.with_borrow_mut(|k| k.entry(hwnd as isize).or_default().press = Some((index, start)));
    InvalidateRect(hwnd, null(), 0);
}

thread_local! {
    static KEPT: RefCell<HashMap<isize, State>> = RefCell::new(HashMap::new());
}

/// Draws the bar `hwnd` with its own fades, and asks for another frame while one runs.
pub(super) unsafe fn with(hwnd: HWND, draw: impl FnOnce()) {
    let mut own = KEPT.with_borrow_mut(|k| k.remove(&(hwnd as isize))).unwrap_or_default();
    let main = (HV.replace(own.hover), PRESS.replace(own.press.unwrap_or((i32::MIN, 0))), crate::BUSY.replace(false));
    draw();
    if crate::BUSY.replace(main.2) {
        winrust_common::frames::next(hwnd, dock::FRAME_TIMER);
    }
    PRESS.set(main.1);
    own.hover = HV.replace(main.0);
    KEPT.with_borrow_mut(|k| k.insert(hwnd as isize, own));
}

/// Forgets the bar `hwnd`, which closes.
pub(super) fn forget(hwnd: HWND) {
    KEPT.with_borrow_mut(|k| k.remove(&(hwnd as isize)));
}
