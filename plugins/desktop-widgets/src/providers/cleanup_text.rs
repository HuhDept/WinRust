//! Localized texts and pure formatting for the PC Boost (Cleanup) card and Smart Boost dialog.

use winrust_common::widgets::Size;
use winrust_common::{tr, trf};
use super::cleanup;
use super::sysinfo::fmt_size;

/// Font size that keeps `text` on one line inside `width` DIP, capped at `max_dip`.
pub fn fit_dip(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.55)).clamp(10.5, max_dip)
}

fn scanning_word() -> &'static str {
    tr!("desktop_widgets.scanning")
}

pub fn boost_title() -> &'static str {
    tr!("desktop_widgets.pc_boost")
}

pub fn boost_word() -> &'static str {
    tr!("desktop_widgets.boost")
}

pub fn set_smart_boost() -> &'static str {
    tr!("desktop_widgets.set_smart_boost")
}

pub fn set_smart_boost_tiny() -> &'static str {
    tr!("desktop_widgets.set")
}

pub fn smart_subtitle() -> &'static str {
    tr!("desktop_widgets.auto_speed_up_your_pc_with_smart_boost")
}

pub fn boost_helper() -> &'static str {
    tr!("desktop_widgets.free_up_resources_to_help_your_pc_run_faster")
}

pub fn memory_word(size: Size) -> &'static str {
    if size == Size::One {
        tr!("desktop_widgets.memory")
    } else {
        tr!("desktop_widgets.memory_usage")
    }
}

pub fn temp_word(size: Size) -> &'static str {
    if size == Size::One {
        tr!("desktop_widgets.temp")
    } else {
        tr!("desktop_widgets.temporary_files")
    }
}

/// Dynamic Smart Boost headline based on live memory use and eligible temp-file size.
pub fn smart_title(mem_pct: f32, temp_bytes: u64, threshold_mb: u32) -> &'static str {
    let limit = threshold_mb as u64 * 1024 * 1024;
    if mem_pct >= 85.0 || temp_bytes >= limit {
        tr!("desktop_widgets.pc_slowing_down_after_long_use")
    } else {
        tr!("desktop_widgets.pc_running_smoothly")
    }
}

/// Shorter 1x1 Smart Boost headline that fits the narrow banner.
pub fn smart_title_short(mem_pct: f32, temp_bytes: u64, threshold_mb: u32) -> &'static str {
    let limit = threshold_mb as u64 * 1024 * 1024;
    if mem_pct >= 85.0 || temp_bytes >= limit {
        tr!("desktop_widgets.pc_slowing_down")
    } else {
        tr!("desktop_widgets.pc_runs_smoothly")
    }
}

/// Compact 1x1 temporary-file subtext; keeps only the comma-grouped count.
pub fn temp_sub_compact(snap: &cleanup::Snap) -> String {
    cleanup::fmt_count(snap.files)
}

/// Eligible-file subtext such as `15,405 files`.
pub fn temp_sub(snap: &cleanup::Snap) -> String {
    let count = cleanup::fmt_count(snap.files);
    trf!("desktop_widgets.k_0_files", count)
}

fn freed_word(bytes: u64) -> String {
    trf!("desktop_widgets.freed_0", cleanup::fmt_bytes(bytes))
}

fn memory_after(before: Option<u32>, after: Option<u32>) -> Option<String> {
    match (before, after) {
        (Some(a), Some(b)) if a != b => Some(trf!("desktop_widgets.memory_0_1", a, b)),
        (_, Some(b)) => Some(trf!("desktop_widgets.memory_0", b)),
        (Some(a), None) => Some(trf!("desktop_widgets.memory_0_2", a)),
        (None, None) => None,
    }
}

/// Status/feedback line: scanning state, post-Boost `Freed … · Memory …`, or empty.
pub fn feedback_line(snap: &cleanup::Snap) -> String {
    if snap.scanning {
        return scanning_word().to_string();
    }
    if let Some(bytes) = snap.freed {
        let freed = freed_word(bytes);
        return match memory_after(snap.mem_before, snap.mem_after) {
            Some(mem) => format!("{freed} · {mem}"),
            None => freed,
        };
    }
    String::new()
}

/// Shorter 1x1 feedback: scanning or the freed size (memory transition stays on larger cards).
pub fn compact_feedback_line(snap: &cleanup::Snap) -> String {
    if snap.scanning {
        return scanning_word().to_string();
    }
    snap.freed.map_or_else(String::new, freed_word)
}

/// Body of the opt-in Smart Boost notification.
pub fn notify_text(bytes: u64, files: u32) -> String {
    trf!("desktop_widgets.k_0_temp_files_1_can_be_cleaned", cleanup::fmt_count(files), cleanup::fmt_bytes(bytes))
}

/// Memory subtext such as `16.4 / 31.9 GB`, or a compact form on the 1x1 card.
pub fn mem_summary_values(used: u64, total: u64, compact: bool) -> String {
    if compact {
        let gb = 1024.0 * 1024.0 * 1024.0;
        let (u, t) = (used as f64 / gb, total as f64 / gb);
        if t >= 1000.0 {
            format!("{:.1}/{:.1}T", u / 1024.0, t / 1024.0)
        } else {
            format!("{u:.0}/{t:.0}G")
        }
    } else {
        let used = fmt_size(used).replace(" GB", "").replace(" TB", "");
        format!("{used} / {}", fmt_size(total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_memory_summary_keeps_units_short() {
        assert_eq!(mem_summary_values(13_314_398_208, 34_255_641_344, true), "12/32G");
        assert_eq!(mem_summary_values(13_314_398_208, 34_255_641_344, false), "12.4 / 31.9 GB");
        assert_eq!(mem_summary_values(1_300_000_000_000, 2_200_000_000_000, true), "1.2/2.0T");
    }

    #[test]
    fn smart_boost_titles_follow_thresholds() {
        assert_eq!(smart_title(40.0, 100 << 20, 512), "ПК работает плавно");
        assert_eq!(smart_title(90.0, 0, 512), "ПК замедляется после долгой работы?");
        assert_eq!(smart_title(40.0, 600 << 20, 512), "ПК замедляется после долгой работы?");
        assert_eq!(temp_sub(&cleanup::Snap { files: 15_405, ..Default::default() }), "15,405 файлов");
    }

    #[test]
    fn feedback_reports_freed_size_and_memory_transition() {
        assert_eq!(feedback_line(&cleanup::Snap { scanning: true, ..Default::default() }), "Сканирование…");
        assert_eq!(feedback_line(&cleanup::Snap { freed: Some(512), ..Default::default() }), "Освобождено 512 B");
        let snap = cleanup::Snap { freed: Some(913 << 20), mem_before: Some(51), mem_after: Some(42), ..Default::default() };
        assert_eq!(feedback_line(&snap), "Освобождено 913 MB · Память 51% → 42%");
        assert_eq!(notify_text(913 << 20, 15_405), "15,405 временных файлов (913 MB) можно очистить.");
    }
}
