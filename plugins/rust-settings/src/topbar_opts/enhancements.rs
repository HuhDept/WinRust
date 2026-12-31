//! Shared with the built-in bar settings and rust-explorer. Keep the existing DWORDs and defaults.
use super::sections::{ch, ch_h, sw};
use crate::*;
use winrust_common::reg;

const KEY: &str = r"HKCU\Software\WinRust\Enhancements";
const SWITCHES: [(&str, bool); 8] = [
    ("BlockF1", false),
    ("DragPreviews", false),
    ("SkipExtensionWarning", false),
    ("MixedBySize", false),
    ("PasteText", false),
    ("PasteImage", false),
    ("DetectFormat", true),
    ("RenamePasted", true),
];

struct Choice {
    key: &'static str,
    values: &'static [u32],
    default: usize,
}

const CHOICES: [Choice; 5] = [
    Choice { key: "IndexSizes", values: &[0, 1], default: 0 },
    Choice { key: "FolderDateMode", values: &[0, 1, 2], default: 0 },
    Choice { key: "IndexDates", values: &[0, 1], default: 0 },
    Choice { key: "FolderLimit", values: &[25, 50, 100, 200], default: 2 },
    Choice { key: "FolderCooldown", values: &[10, 30, 60, 120], default: 1 },
];

pub(crate) fn title() -> &'static str {
    tr!("rust_settings.enhancements")
}

fn save(key: &str, value: u32) {
    if !reg::set_dword(KEY, key, value) {
        let msg = tr!("rust_settings.could_not_save_setting");
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(msg).as_ptr(), wide(title()).as_ptr(), winrust_common::message_flags() | MB_ICONERROR); }
    }
}

pub(super) fn flag(id: u8) -> Option<bool> {
    let &(key, default) = SWITCHES.get(id.checked_sub(70)? as usize)?;
    Some(reg::get_dword(KEY, key).map_or(default, |v| v != 0))
}

pub(super) fn toggle(id: u8) {
    if let Some(on) = flag(id) { save(SWITCHES[(id - 70) as usize].0, u32::from(!on)); }
}

fn selected(c: &Choice, value: Option<u32>) -> usize {
    c.values.iter().position(|&n| Some(n) == value).unwrap_or(c.default)
}

fn names(id: u8, c: &Choice) -> Vec<String> {
    match id {
        80 | 82 => vec![tr!("rust_settings.without_everything").into(),
                        tr!("rust_settings.with_everything").into()],
        81 => vec![tr!("rust_settings.off_6").into(),
                   tr!("rust_settings.display_only").into(),
                   tr!("rust_settings.write_to_disk").into()],
        _ => c.values.iter().map(u32::to_string).collect(),
    }
}

pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    let c = &CHOICES[(id - 80) as usize];
    (names(id, c), Some(selected(c, reg::get_dword(KEY, c.key))))
}

pub(super) fn choose(id: u8, i: usize) {
    let c = &CHOICES[(id - 80) as usize];
    if let Some(&v) = c.values.get(i) { save(c.key, v); }
}

fn keys() -> impl Iterator<Item = &'static str> {
    SWITCHES.iter().map(|s| s.0).chain(CHOICES.iter().map(|c| c.key))
}

pub(super) fn reset() -> bool {
    let mut ok = true;
    for key in keys() { ok &= reg::delete_value(KEY, key); }
    ok
}

pub(crate) fn rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.keyboard_and_windows").into()),
        sw::<70>(tr!("rust_settings.block_f1_pressed_alone")),
        sw::<71>(tr!("rust_settings.drag_to_reorder_window_previews")),
        Row::Header(tr!("rust_settings.rename").into()),
        sw::<72>(tr!("rust_settings.skip_the_file_extension_warning")),
        Row::Header(tr!("rust_settings.folder_sizes").into()),
        ch_h::<80>(tr!("rust_settings.folder_size_calculation"),
            tr!("rust_settings.falls_back_to_normal_calculation_if_ever")),
        sw::<73>(tr!("rust_settings.sort_files_and_folders_together_by_size")),
        Row::Header(tr!("rust_settings.folder_dates").into()),
        ch_h::<81>(tr!("rust_settings.newest_file_date_in_subtree"),
            tr!("rust_settings.only_write_to_disk_changes_timestamps_tu")),
        ch_h::<82>(tr!("rust_settings.folder_date_source"),
            tr!("rust_settings.with_everything_selected_dates_require_i")),
        ch::<83>(tr!("rust_settings.process_fewer_than_this_many_folders")),
        ch::<84>(tr!("rust_settings.recheck_interval_s")),
        Row::Header(tr!("rust_settings.paste_from_clipboard").into()),
        sw::<74>(tr!("rust_settings.paste_text_as_a_utf_8_file")),
        sw::<75>(tr!("rust_settings.paste_images_as_png")),
        sw::<76>(tr!("rust_settings.detect_pasted_text_format")),
        sw::<77>(tr!("rust_settings.rename_after_pasting")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_round_trip_and_unknown_dates_stay_off() {
        for (i, c) in CHOICES.iter().enumerate() {
            assert_eq!(names(80 + i as u8, c).len(), c.values.len());
            assert_eq!(selected(c, None), c.default);
            assert_eq!(selected(c, Some(u32::MAX)), c.default);
            for (j, &v) in c.values.iter().enumerate() { assert_eq!(selected(c, Some(v)), j); }
        }
        assert_eq!(CHOICES.each_ref().map(|c| c.values[c.default]), [0, 0, 0, 100, 30]);
    }

    #[test]
    fn card_covers_each_setting_once() {
        let mut ids = Vec::new();
        for row in rows() {
            let item = if let Row::Hint(inner, _) = row { *inner } else { row };
            match item {
                Row::Switch(_, _, Op::BarFlag(id)) | Row::Cycle(_, _, Op::BarOpt(id)) => ids.push(id),
                Row::Header(_) => {}
                _ => panic!("unexpected row"),
            }
        }
        ids.sort_unstable();
        assert_eq!(ids, (70..=77).chain(80..=84).collect::<Vec<_>>());
        assert_eq!(keys().collect::<std::collections::HashSet<_>>().len(), ids.len());
    }
}
