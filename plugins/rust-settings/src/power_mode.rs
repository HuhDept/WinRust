//! The "Power mode" row of the Power page: Windows' power mode, or why there is none to choose now.
use crate::power;
use winrust_common::power_mode::{self as mode, Mode};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// This Windows or PC has no power modes.
    Missing,
    /// Energy saver is on and decides instead.
    Saver,
    /// The active power plan is not Balanced or made from it: Windows ignores the mode then.
    Plan,
    /// The mode in force (None: one this list does not have).
    Mode(Option<Mode>),
}

/// `personality`: the kind of the active plan, 0 power saver, 1 high performance, 2 balanced (None: could not be read).
fn decide(in_force: Option<Option<Mode>>, supported: bool, saver: bool, personality: Option<u32>) -> State {
    match in_force {
        Some(m) if supported => match personality {
            _ if saver => State::Saver,
            None | Some(2) => State::Mode(m),
            _ => State::Plan,
        },
        _ => State::Missing,
    }
}

fn state() -> State {
    // Windows 10 has the calls on a PC without a battery too, but no settings behind the modes there
    let supported = winrust_common::win11() || power::has_battery();
    decide(mode::in_force(), supported, mode::battery_saver(), power::plan_personality())
}

fn name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr!("rust_settings.best_power_efficiency"),
        Mode::Balanced => tr!("rust_settings.balanced"),
        Mode::Performance => tr!("rust_settings.best_performance"),
    }
}

fn state_text(s: State) -> String {
    match s {
        State::Missing => tr!("rust_settings.not_available_on_this_pc").into(),
        State::Saver => tr!("rust_settings.energy_saver_is_on").into(),
        State::Plan => tr!("rust_settings.only_with_a_balanced_plan").into(),
        State::Mode(m) => m.map_or("?", name).into(),
    }
}

/// Reads the current power mode once for the background cache: (display text, choosable).
pub fn snapshot() -> (String, bool) {
    let s = state();
    (state_text(s), matches!(s, State::Mode(_)))
}

/// A mode can be chosen now (otherwise the row only says why not).
pub fn choosable() -> bool {
    matches!(state(), State::Mode(_))
}

pub fn text() -> String {
    state_text(state())
}

/// The modes and the index of the one in force; no modes when none can be chosen.
pub fn choices() -> (Vec<String>, Option<usize>) {
    let State::Mode(m) = state() else { return (vec![], None) };
    (Mode::ALL.map(|m| name(m).to_string()).into(), Mode::ALL.iter().position(|&x| Some(x) == m))
}

/// Applies entry `i` of `choices()`.
pub fn choose(i: usize) -> bool {
    Mode::ALL.get(i).is_some_and(|&m| choosable() && mode::set(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_is_offered_only_where_windows_uses_it() {
        let on = Some(Some(Mode::Performance));
        assert_eq!(decide(on, true, false, Some(2)), State::Mode(Some(Mode::Performance)));
        assert_eq!(decide(on, true, false, None), State::Mode(Some(Mode::Performance)));
        assert_eq!(decide(Some(None), true, false, Some(2)), State::Mode(None));
        assert_eq!(decide(on, true, false, Some(1)), State::Plan);
        assert_eq!(decide(on, true, false, Some(0)), State::Plan);
        assert_eq!(decide(on, true, true, Some(1)), State::Saver);
        assert_eq!(decide(on, false, false, Some(2)), State::Missing);
        assert_eq!(decide(None, true, true, Some(2)), State::Missing);
    }
}
