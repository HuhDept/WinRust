//! topbar: what the open island's round buttons show. Under the pointer a button shows what a click does, as a picture.
use super::*;

const G_SOUND: &str = "\u{E767}";
const G_SWITCH: &str = "\u{E8AB}";
/// The player's window opens: in the place of the note while the pointer is on the track's name.
pub(super) const G_OPEN: &str = "\u{E8A7}";
const RED: u32 = rgb(224, 62, 54);

thread_local! {
    /// The button under the pointer was just clicked: until the pointer leaves it, it shows what is, not what a click would do.
    static CLICKED: Cell<bool> = const { Cell::new(false) };
}

/// A click on what `button_at` found, passed on. The button counts as pointed at from here on: a quick click comes before the
/// timer has looked where the pointer is, and its look must not take the button for a new one.
pub(super) fn clicked(at: Option<(RECT, Btn)>) -> Option<(RECT, Btn)> {
    ST.with_borrow_mut(|s| s.hot = at.map(|(_, b)| b));
    CLICKED.set(true);
    at
}

/// The timer under the pointer was stopped.
pub(super) fn stopped() -> u64 {
    CLICKED.set(true);
    0
}

/// The pointer went from one button to another; whether it did.
pub(super) fn moved(from: Option<Btn>, to: Option<Btn>) -> bool {
    if from != to {
        CLICKED.set(false);
    }
    from != to
}

/// The button under the pointer shows what a click does.
pub(super) fn asks(hot: Option<Btn>, b: Btn) -> bool {
    hot == Some(b) && !CLICKED.get()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tone {
    Rest,
    Hot,
    Off,    // the sound is off: a red tint
    Danger, // a click turns the sound off: red
    On,     // a click turns it on again: the accent
}

impl Tone {
    /// The circle and the glyph on it.
    pub(super) fn colors(self, bg: u32, white: u32, accent: u32) -> (u32, u32) {
        match self {
            Tone::Rest => (mix(bg, white, 0.11), white),
            Tone::Hot => (mix(bg, white, 0.22), white),
            Tone::Off => (mix(bg, RED, 0.5), white),
            Tone::Danger => (RED, rgb(255, 255, 255)),
            Tone::On => (accent, on_accent()),
        }
    }
}

/// The glyph and the colour of a round button; `ask`: the pointer is on it and it has not been clicked there yet.
pub(super) fn face(b: Btn, hot: bool, ask: bool, muted: bool) -> (&'static str, Tone) {
    let tone = if hot { Tone::Hot } else { Tone::Rest };
    match b {
        Btn::Mute if ask => if muted { (G_SOUND, Tone::On) } else { (G_MUTE, Tone::Danger) },
        Btn::Mute if muted => (G_MUTE, Tone::Off),
        Btn::Mute => (G_SOUND, tone),
        Btn::Output if ask => (G_SWITCH, tone),
        Btn::Output => (G_OUTPUT, tone),
        Btn::Shot => (G_SHOT, tone),
        _ => (G_TIMER, tone),
    }
}

/// What a click on the timer adds.
pub(super) fn five_more() -> &'static str {
    t!("+5 мин", "+5 min", ar: "+5 د", tw: "+5 分", zh: "+5 分", ja: "+5 分", ko: "+5분", es: "+5 min", uk: "+5 хв", fr: "+5 min", de: "+5 Min.", tr: "+5 dk", pt: "+5 min", pl: "+5 min")
}

/// The timer button's width at rest and with its text (the time left, or what a click adds), logical px.
const TIMER: (f32, f32) = (26.0, 54.0);

thread_local! {
    /// The timer button's width now and the one it goes to; the buttons left of it move along, the gaps stay.
    static WIDTH: Cell<(f32, f32)> = const { Cell::new((TIMER.0, TIMER.0)) };
}

/// The timer button's width now, window px.
pub(super) fn timer_w() -> i32 {
    (WIDTH.get().0 * crate::display_scale()).round() as i32
}

/// One frame of the timer button's growth: wide while it shows text.
pub(super) fn timer_step(wide: bool, dt: f32, animate: bool) {
    let to = if wide { TIMER.1 } else { TIMER.0 };
    let w = WIDTH.get().0 + (to - WIDTH.get().0) * (1.0 - 0.65f32.powf(dt / 0.016));
    WIDTH.set((if !animate || (w - to).abs() < 0.4 { to } else { w }, to));
}

pub(super) fn timer_moves() -> bool {
    WIDTH.get().0 != WIDTH.get().1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_under_the_pointer_shows_what_a_click_does() {
        assert_eq!(face(Btn::Mute, false, false, false), (G_SOUND, Tone::Rest));
        assert_eq!(face(Btn::Mute, true, true, false), (G_MUTE, Tone::Danger));
        assert_eq!(face(Btn::Mute, true, true, true), (G_SOUND, Tone::On));
        assert_eq!(face(Btn::Output, true, true, false).0, G_SWITCH);
    }

    #[test]
    fn a_clicked_button_shows_what_is() {
        assert_eq!(face(Btn::Mute, true, false, true), (G_MUTE, Tone::Off)); // just muted: not the loudspeaker again
        assert_eq!(face(Btn::Mute, true, false, false), (G_SOUND, Tone::Hot));
        assert_eq!(face(Btn::Output, true, false, false).0, G_OUTPUT);
    }

    #[test]
    fn a_click_holds_until_the_pointer_leaves() {
        assert!(moved(None, Some(Btn::Mute)) && asks(Some(Btn::Mute), Btn::Mute));
        assert!(clicked(Some((RECT { left: 0, top: 0, right: 1, bottom: 1 }, Btn::Mute))).is_some());
        assert!(!moved(Some(Btn::Mute), Some(Btn::Mute)) && !asks(Some(Btn::Mute), Btn::Mute));
        assert!(moved(Some(Btn::Mute), None) && moved(None, Some(Btn::Mute)) && asks(Some(Btn::Mute), Btn::Mute));
        ST.with_borrow_mut(|s| s.hot = None);
    }

    #[test]
    fn a_click_before_the_timer_looked_holds_too() {
        ST.with_borrow_mut(|s| s.hot = None); // the pointer has just come: not seen on the button yet
        let r = RECT { left: 0, top: 0, right: 26, bottom: 26 };
        assert!(clicked(Some((r, Btn::Timer))).is_some());
        let seen = ST.with_borrow(|s| s.hot);
        assert!(!moved(seen, Some(Btn::Timer)) && !asks(Some(Btn::Timer), Btn::Timer));
        ST.with_borrow_mut(|s| s.hot = None);
    }

    #[test]
    fn the_timer_grows_to_its_text_and_back() {
        for (wide, to) in [(true, TIMER.1), (false, TIMER.0)] {
            timer_step(wide, 0.016, true);
            assert!(timer_moves());
            for _ in 0..30 {
                timer_step(wide, 0.016, true);
            }
            assert!(!timer_moves() && WIDTH.get().0 == to);
        }
        timer_step(true, 0.016, false); // Windows' animation effects off: at once
        assert!(!timer_moves() && WIDTH.get().0 == TIMER.1);
    }
}
