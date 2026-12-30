//! What a button press in Start holds: apps and buttons act when the button comes up over them, as in Windows' own
//! Start. Moving away before that calls it off.
use super::*;

struct Held {
    act: Act,
    app: String, // the app's path: the list may be loaded again meanwhile, and the place then be another app's
}
thread_local! { static HELD: RefCell<Option<Held>> = const { RefCell::new(None) }; }

fn waits(a: Act) -> bool {
    matches!(a, Act::App(_) | Act::Fav(_) | Act::Power(_) | Act::PowerGo(_) | Act::Store | Act::Link(_) | Act::Settings(_) | Act::Keyboard | Act::Ctx(_))
}

fn app_of(a: Act) -> String {
    let at = match a {
        Act::App(i) => filtered().get(i).copied(),
        Act::Fav(i) => Some(i),
        _ => None,
    };
    at.and_then(|i| lock_apps().get(i).map(|a| a.path_str.clone())).unwrap_or_default()
}

/// The button went down on `a`. False: it acts at once.
pub(in crate::fly) fn press(a: Act) -> bool {
    if !waits(a) {
        return false;
    }
    HELD.set(Some(Held { act: a, app: app_of(a) }));
    true
}

/// The button came up over `a`: whether that is a click on it.
pub(in crate::fly) fn release(a: Option<Act>) -> bool {
    HELD.take().is_some_and(|h| a == Some(h.act) && h.app == app_of(h.act))
}

pub(in crate::fly) fn any() -> bool { HELD.with_borrow(|h| h.is_some()) }

pub(in crate::fly) fn cancel() { HELD.set(None); }

/// `a` is held down with the pointer still on it: it is drawn pressed.
pub(in crate::fly) fn pressed(a: Act) -> bool {
    OVER.get() == Some(a) && HELD.with_borrow(|h| h.as_ref().is_some_and(|h| h.act == a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_a_press_and_a_release_on_the_same_thing() {
        assert!(press(Act::Power(3)));
        assert!(any());
        assert!(release(Some(Act::Power(3))));
        assert!(!release(Some(Act::Power(3)))); // once
        press(Act::Power(3));
        assert!(!release(Some(Act::Power(2))));
        press(Act::Power(3));
        assert!(!release(None)); // let go beside it
        press(Act::Power(3));
        cancel(); // another window took the mouse
        assert!(!release(Some(Act::Power(3))));
        assert!(!press(Act::VolSlide));
    }

    #[test]
    fn a_held_button_looks_pressed_only_under_the_pointer() {
        press(Act::Store);
        OVER.set(Some(Act::Store));
        assert!(pressed(Act::Store));
        OVER.set(None);
        assert!(!pressed(Act::Store));
        cancel();
        OVER.set(None);
    }
}
