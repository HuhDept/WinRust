//! Mirrors for the macOS-like icon hover growth, the WinRust animations switch and the island seek bar style.

use super::{read_opt, reload_topbar, write_opt};

pub(super) const HOVER_ICON_FLAG_BASE: u8 = 115;
pub(super) const HOVER_ICONS_FILE: &str = "topbar-icon-hover-icons.txt";
pub(super) const ANIMATIONS_FLAG: u8 = 114;

const HOVER_SIZES: [u32; 7] = [110, 120, 130, 140, 150, 175, 200];

/// A per-icon hover switch: bit clear = this icon grows (a missing file means all ten are checked).
fn hover_icon_state(bit: u8) -> bool {
    read_opt(HOVER_ICONS_FILE) & (1u32 << bit) == 0
}

fn toggle_hover_icon(bit: u8) {
    write_opt(HOVER_ICONS_FILE, read_opt(HOVER_ICONS_FILE) ^ (1u32 << bit), 0);
}

pub(super) fn flag_state(id: u8) -> Option<bool> {
    match id {
        ANIMATIONS_FLAG => Some(winrust_common::motion::user_enabled()),
        HOVER_ICON_FLAG_BASE..=124 => Some(hover_icon_state(id - HOVER_ICON_FLAG_BASE)),
        _ => None,
    }
}

pub(super) fn toggle_flag(id: u8) -> bool {
    match id {
        ANIMATIONS_FLAG => {
            winrust_common::motion::set_user_enabled(!winrust_common::motion::user_enabled());
            reload_topbar(0);
        }
        HOVER_ICON_FLAG_BASE..=124 => toggle_hover_icon(id - HOVER_ICON_FLAG_BASE),
        _ => return false,
    }
    true
}

pub(super) fn choices(id: u8) -> Option<(Vec<String>, Option<usize>)> {
    Some(match id {
        40 => (vec![
            t!("Линия", "Line", tw: "線條").into(),
            t!("Точки", "Dots", tw: "圓點").into(),
            t!("Зигзаг", "Zigzag", tw: "鋸齒").into(),
        ], Some(read_opt("topbar-seek-style.txt").min(2) as usize)),
        41 => {
            let cur = match read_opt("topbar-icon-hover-size.txt") { 0 => 130, v => v };
            (HOVER_SIZES.iter().map(|v| format!("{v} %")).collect(), HOVER_SIZES.iter().position(|&v| v == cur))
        }
        42 => (vec![
            t!("Динамическая", "Dynamic", tw: "動態").into(),
            t!("Плавная", "Smooth", tw: "平滑").into(),
            t!("Линейная", "Linear", tw: "線性").into(),
            t!("Упругая", "Bouncy", tw: "彈跳").into(),
        ], Some(read_opt("topbar-icon-hover-curve.txt").min(3) as usize)),
        43 => (vec![
            t!("Низкая", "Low", tw: "低").into(),
            t!("Средняя", "Normal", tw: "標準").into(),
            t!("Высокая", "High", tw: "高").into(),
        ], Some(read_opt("topbar-seek-wave-amp.txt").min(2) as usize)),
        44 => (vec![
            t!("Редкая", "Sparse", tw: "稀疏").into(),
            t!("Обычная", "Normal", tw: "普通").into(),
            t!("Частая", "Dense", tw: "密集").into(),
        ], Some(read_opt("topbar-seek-wave-freq.txt").min(2) as usize)),
        _ => return None,
    })
}

pub(super) fn choose(id: u8, i: usize) -> bool {
    match id {
        40 => write_opt("topbar-seek-style.txt", i.min(2) as u32, 0),
        41 => if let Some(&v) = HOVER_SIZES.get(i) { write_opt("topbar-icon-hover-size.txt", if v == 130 { 0 } else { v }, 0); },
        42 => write_opt("topbar-icon-hover-curve.txt", i.min(3) as u32, 0),
        43 => write_opt("topbar-seek-wave-amp.txt", i.min(2) as u32, 0),
        44 => write_opt("topbar-seek-wave-freq.txt", i.min(2) as u32, 0),
        _ => return false,
    }
    true
}
