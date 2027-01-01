//! Mirrors for the Animations switch and the island seek bar style.

use super::{read_opt, reload_topbar, write_opt};

pub(super) const ANIMATIONS_FLAG: u8 = 118;

pub(super) fn flag_state(id: u8) -> Option<bool> {
    match id {
        ANIMATIONS_FLAG => Some(winrust_common::motion::user_enabled()),
        _ => None,
    }
}

pub(super) fn toggle_flag(id: u8) -> bool {
    if id != ANIMATIONS_FLAG {
        return false;
    }
    winrust_common::motion::set_user_enabled(!winrust_common::motion::user_enabled());
    reload_topbar(0);
    true
}

pub(super) fn choices(id: u8) -> Option<(Vec<String>, Option<usize>)> {
    Some(match id {
        40 => (
            vec![
                tr!("rust_settings.lines").into(),
                tr!("rust_settings.dot").into(),
                tr!("rust_settings.zigzag").into(),
            ],
            Some(read_opt("topbar-seek-style.txt").min(2) as usize),
        ),
        41 => (
            vec![
                tr!("rust_settings.small").into(),
                tr!("rust_settings.normal").into(),
                tr!("rust_settings.large").into(),
            ],
            Some(read_opt("topbar-seek-wave-amp.txt").min(2) as usize),
        ),
        42 => (
            vec![
                tr!("rust_settings.sparse").into(),
                tr!("rust_settings.normal").into(),
                tr!("rust_settings.dense").into(),
            ],
            Some(read_opt("topbar-seek-wave-freq.txt").min(2) as usize),
        ),
        _ => return None,
    })
}

pub(super) fn choose(id: u8, i: usize) -> bool {
    match id {
        40 => write_opt("topbar-seek-style.txt", i.min(2) as u32, 0),
        41 => write_opt("topbar-seek-wave-amp.txt", i.min(2) as u32, 0),
        42 => write_opt("topbar-seek-wave-freq.txt", i.min(2) as u32, 0),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_switch_is_the_only_motion_flag() {
        assert_eq!(flag_state(ANIMATIONS_FLAG), Some(winrust_common::motion::user_enabled()));
        assert_eq!(flag_state(117), None);
        assert!(choices(39).is_none());
        assert!(choices(43).is_none());
        for id in 40..=42 { assert!(choices(id).is_some()); }
    }
}
