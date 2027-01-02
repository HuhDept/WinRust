//! Which key does what: Explorer's shortcuts from the shared table, and its fallbacks while nothing else has their key. Pure.
use winrust_common::shortcuts::{ALL, Action, MOD_ALT, MOD_CONTROL, MOD_WIN, Table, Tool};

/// `typing` = the key goes to a text field, which keeps everything but function keys and chords with Ctrl or Alt.
pub(crate) fn picker_shortcut(table: &Table, vk: u32, mods: u32, typing: bool) -> Option<Action> {
    if typing && mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 && !matches!(vk, 0x70..=0x87) { return None; }
    let is = |a: Action| table[a as usize].matches(mods, vk);
    let own = [Action::ExplorerBack, Action::ExplorerForward, Action::ExplorerParent, Action::ExplorerRefresh, Action::ExplorerAddress,
        Action::ExplorerSearch, Action::ExplorerNewFolder, Action::ExplorerToggleHidden].into_iter().find(|&a| is(a));
    if own.is_some() || ALL.iter().any(|&a| a.tool() == Tool::Explorer && is(a)) { return own; }
    let (fallback, to) = match (mods, vk) {
        (MOD_ALT, 0x26) => (true, Action::ExplorerParent), // Alt+Up
        (0, 0x72) => (true, Action::ExplorerSearch), // F3
        (0, 0x73) | (MOD_ALT, 0x44) => (true, Action::ExplorerAddress), // F4, Alt+D
        _ => (false, Action::ExplorerBack),
    };
    (fallback && !table[to as usize].is_none()).then_some(to) // switched off in the settings: its fallback too
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::shortcuts::{MOD_SHIFT, NONE, Shortcut, defaults};

    #[test]
    fn shortcuts_follow_the_registry_and_leave_typing_alone() {
        let t = defaults();
        let key = |vk, mods, typing| picker_shortcut(&t, vk, mods, typing);
        assert_eq!(key(0x08, 0, false), Some(Action::ExplorerParent));
        assert_eq!(key(0x08, 0, true), None, "Backspace deletes in a field");
        assert_eq!(key(0x74, 0, true), Some(Action::ExplorerRefresh));
        assert_eq!(key(0x4C, MOD_CONTROL, true), Some(Action::ExplorerAddress));
        assert_eq!(key(0x46, MOD_CONTROL, true), Some(Action::ExplorerSearch));
        assert_eq!(key(0x25, MOD_ALT, true), Some(Action::ExplorerBack));
        assert_eq!(key(0x27, MOD_ALT, false), Some(Action::ExplorerForward));
        assert_eq!(key(0x4E, MOD_CONTROL | MOD_SHIFT, true), Some(Action::ExplorerNewFolder));
        assert_eq!(key(0x41, MOD_CONTROL, true), None, "Ctrl+A is the field's");
    }

    #[test]
    fn fallbacks_yield_to_a_shortcut_on_their_key_and_go_with_a_switched_off_one() {
        let mut t = defaults();
        for (vk, mods, to) in [(0x26, MOD_ALT, Action::ExplorerParent), (0x72, 0, Action::ExplorerSearch), (0x73, 0, Action::ExplorerAddress), (0x44, MOD_ALT, Action::ExplorerAddress)] {
            assert_eq!(picker_shortcut(&t, vk, mods, true), Some(to));
        }
        t[Action::ExplorerSearch as usize] = Shortcut::new(MOD_CONTROL | MOD_SHIFT, 0x46);
        assert_eq!(picker_shortcut(&t, 0x46, MOD_CONTROL, false), None);
        assert_eq!(picker_shortcut(&t, 0x46, MOD_CONTROL | MOD_SHIFT, false), Some(Action::ExplorerSearch));
        t[Action::ExplorerProperties as usize] = Shortcut::new(0, 0x72);
        assert_eq!(picker_shortcut(&t, 0x72, 0, false), None, "F3 is another command's now");
        t[Action::ExplorerParent as usize] = NONE;
        assert_eq!(picker_shortcut(&t, 0x26, MOD_ALT, false), None);
    }
}
