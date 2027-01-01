//! Mirrors for the icon hover growth, the Animations switch and the island seek bar style.

use super::{read_opt, reload_topbar, write_opt};

pub(super) const ANIMATIONS_FLAG: u8 = 118;
const HOVER_SIZES: [u32; 3] = [110, 120, 130];

/// Index of the stored hover percentage in `HOVER_SIZES`; legacy values clamp to the nearest offered step.
pub(super) fn hover_size_index(raw: u32) -> usize {
    match raw {
        0 => 1,
        v if v <= 115 => 0,
        v if v >= 125 => 2,
        _ => 1,
    }
}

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
        39 => (
            HOVER_SIZES.iter().map(|v| format!("{v} %")).collect(),
            Some(hover_size_index(read_opt("topbar-icon-hover-size.txt"))),
        ),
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
        43 => (
            vec![
                tr!("rust_settings.smooth").into(),
                tr!("rust_settings.snappy").into(),
            ],
            Some(read_opt("topbar-icon-hover-motion.txt").min(1) as usize),
        ),
        _ => return None,
    })
}

pub(super) fn choose(id: u8, i: usize) -> bool {
    match id {
        39 => {
            if let Some(&v) = HOVER_SIZES.get(i) {
                write_opt("topbar-icon-hover-size.txt", if v == 120 { 0 } else { v }, 0);
            }
        }
        40 => write_opt("topbar-seek-style.txt", i.min(2) as u32, 0),
        41 => write_opt("topbar-seek-wave-amp.txt", i.min(2) as u32, 0),
        42 => write_opt("topbar-seek-wave-freq.txt", i.min(2) as u32, 0),
        43 => write_opt("topbar-icon-hover-motion.txt", i.min(1) as u32, 0),
        _ => return false,
    }
    true
}
