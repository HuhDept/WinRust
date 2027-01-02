//! Bar settings: screenshot hotkeys, capture config, and rows.

use super::*;

mod names;
pub(super) use names::save_prefix;

pub(super) fn snip_toggle_label(snip: i18n::shortcuts::Shortcut, shot: i18n::shortcuts::Shortcut) -> String {
    match (snip.is_none(), shot.is_none()) {
        (true, true) => tr!("topbar.intercept_screenshots").into(),
        (true, false) => trf!("topbar.intercept", shot.format()),
        (false, true) => trf!("topbar.intercept", snip.format()),
        (false, false) => trf!("topbar.intercept_2", snip.format(), shot.format()),
    }
}


/// The settings window while it waits for a new screenshot hotkey (0: it does not).
static RECORD_SLOT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static RECORD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

thread_local! {
    /// Conflict message from the last rejected screenshot shortcut recording.
    static SHOT_CONFLICT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Rejects a screenshot shortcut assignment if it collides with another active shortcut.
pub(super) fn check_screenshot_shortcut(action: i18n::shortcuts::Action, s: i18n::shortcuts::Shortcut, table: &i18n::shortcuts::Table, only_installed: bool) -> Result<(), i18n::shortcuts::Action> {
    match i18n::shortcuts::conflict_for(action, s, table, only_installed) {
        Some(other) => Err(other),
        None => Ok(()),
    }
}

/// Formats the localized conflict message shown when a recorded screenshot shortcut is rejected.
pub(super) fn shot_conflict_msg(other: i18n::shortcuts::Action) -> String {
    trf!("topbar.conflict_already_used_by", other.label(), other.tool().name())
}

/// The keyboard hook's key press, while the settings wait for a new hotkey: true = taken. Esc keeps the old one.
pub(crate) unsafe fn record_key(vk: u32) -> bool {
    let h = RECORD.load(Relaxed) as HWND;
    // modifiers come with the key that follows them
    if h.is_null() || matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 | 0xE8) {
        return false;
    }
    if GetForegroundWindow() != h {
        RECORD.store(0, Relaxed); // the window was left or closed: every key is the user's again
        return false;
    }
    let held = |k: u16| GetAsyncKeyState(k as i32) < 0;
    let set = [(VK_CONTROL, shotcfg::CTRL), (VK_SHIFT, shotcfg::SHIFT), (VK_MENU, shotcfg::ALT), (VK_LWIN, shotcfg::WIN), (VK_RWIN, shotcfg::WIN)]
        .into_iter().filter(|&(k, _)| held(k)).fold(vk, |s, (_, bit)| s | bit);
    if !matches!(vk as u16, VK_ESCAPE | VK_BACK | VK_DELETE) && !shotcfg::hotkey_allowed(set) { return true; }
    RECORD.store(0, Relaxed);
    PostMessageW(h, WM_APP + 86, set as usize, 0);
    true
}

const SHOT_KEYS: [i18n::shortcuts::Action; 5] = {
    use i18n::shortcuts::Action::*;
    [BarScreenshot, BarSnip, BarPinClipboard, BarPinsVisible, BarPinsPass]
};

pub(super) unsafe fn commit_key(h: HWND, set: u32) {
    use i18n::shortcuts as sc;
    let action = SHOT_KEYS[RECORD_SLOT.load(Relaxed)];
    let key = match (set & 255) as u16 {
        VK_ESCAPE => { InvalidateRect(h, null(), 0); return; }
        VK_DELETE | VK_BACK => sc::NONE,
        _ => shotcfg::to_shortcut(set),
    };
    let result = check_screenshot_shortcut(action, key, &sc::snapshot(), true)
        .map_err(shot_conflict_msg).and_then(|_| sc::set(action, key));
    if result.is_ok() && action == sc::Action::BarScreenshot { crate::set_opt(Opt::ShotKey, 0); }
    SHOT_CONFLICT.with(|c| *c.borrow_mut() = result.err());
    InvalidateRect(h, null(), 0);
}

fn key_row(index: usize) -> Row {
    let action = SHOT_KEYS[index];
    let key = if RECORD_SLOT.load(Relaxed) == index && RECORD.load(Relaxed) != 0 {
        tr!("topbar.press_the_keys_esc_cancels").to_string()
    } else {
        SHOT_CONFLICT.with_borrow(|m| m.clone()).filter(|_| RECORD_SLOT.load(Relaxed) == index)
            .unwrap_or_else(|| i18n::shortcuts::get(action).display())
    };
    Row::new(action.label(), Kind::Action, move |_| {
        SHOT_CONFLICT.with(|c| *c.borrow_mut() = None);
        RECORD_SLOT.store(index, Relaxed);
        RECORD.store(WIN.get() as usize, Relaxed);
    }).hint(key)
}

const SHOT_TEMPLATE: &str = "\
# WinRust screenshots. Save the file and the next screenshot uses it.
# folder = D:\\Screenshots
# folder: %Y %m %d %H %M %S, %% (e.g. D:\\Screenshots\\%Y-%m for a month subfolder)
# name: %Y %m %d %H %M %S, %window (the program in front), %%
name = Screenshot %Y-%m-%d %H-%M-%S
";

/// The text to change and write back. None when the file exists but cannot be read exactly: writing would lose the user's settings.
fn shot_text() -> Option<String> {
    match std::fs::read(shot::cfg_file()) {
        Ok(b) => shotcfg::exact(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(SHOT_TEMPLATE.replace('\n', "\r\n")),
        Err(_) => None,
    }
}

/// Opens the tray hide list (one exe name or icon GUID per line) in Notepad, writing a template on first use.
pub(super) unsafe fn edit_hide_file() {
    let file = appdata_file("topbar-hide-tray-icons.txt");
    if !file.is_file() {
        let _ = winrust_common::user_fs::write(&file, "# Tray icons to hide, one per line: an exe name (steam.exe) or a GUID as 32 hex digits.\n# Restart the bar to apply.\n");
    }
    let notepad = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\notepad.exe");
    i18n::launch::executable_args(&notepad, &[&file.to_string_lossy()]);
}

/// Opens topbar-shot.txt in Notepad, in the user's own session (the bar runs elevated).
unsafe fn edit_shot_file() {
    let file = shot::cfg_file();
    if !file.is_file()
        && let Some(text) = shot_text() { let _ = winrust_common::user_fs::write(&file, text); }
    let notepad = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\notepad.exe");
    i18n::launch::executable_args(&notepad, &[&file.to_string_lossy()]);
}

pub(super) const SHOT_AUTO_UPLOAD_VALS: [u32; 5] = [0, 1, 2, 3, 4];

pub(super) fn shot_auto_upload_value(v: u32) -> u32 {
    if SHOT_AUTO_UPLOAD_VALS.contains(&v) { v } else { 0 }
}

pub(super) fn apply_shot_auto_copy(auto_copy: bool, auto_upload: u32) -> (bool, u32) {
    let next = !auto_copy;
    (next, if next { 0 } else { shot_auto_upload_value(auto_upload) })
}

pub(super) fn apply_shot_auto_upload(auto_copy: bool, v: u32) -> (bool, u32) {
    let next = shot_auto_upload_value(v);
    (if next != 0 { false } else { auto_copy }, next)
}

/// The "Screenshots" section.
pub(super) unsafe fn shot_rows() -> Vec<Row> {
    let c = shot::cfg();
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    let now = [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond];
    let on = |o: Opt| crate::opt(o) == 0;
    let mut v = vec![
        head(tr!("topbar.hotkey")),
        toggle(snip_toggle_label(i18n::shortcuts::get(i18n::shortcuts::Action::BarSnip), i18n::shortcuts::get(i18n::shortcuts::Action::BarScreenshot)), on(Opt::NoSnip), || flip(Opt::NoSnip)),
        key_row(0), key_row(1), key_row(2), key_row(3), key_row(4),
        Row::new(tr!("topbar.backspace_clears_esc_cancels_alt_prtsc_c"), Kind::Note, |_| {}),
        Row::new(tr!("topbar.pin_clipboard_now"), Kind::Action, |_| clip::pin::global(6)),
        Row::new(tr!("topbar.show_or_hide_pins"), Kind::Action, |_| clip::pin::global(7)),
        Row::new(tr!("topbar.restore_mouse_input_on_all_pins"), Kind::Action, |_| clip::pin::global(9)),
        toggle(tr!("topbar.pixel_magnifier"), !on(Opt::ShotLens), || flip(Opt::ShotLens)),
        choice(tr!("topbar.color_copied_by_c"), &[(0, "HEX (#FFFFFF)".into()), (1, "RGB(255, 255, 255)".into())], crate::opt(Opt::ColorRgb), |v| crate::set_opt(Opt::ColorRgb, v)),
        Row::new(tr!("topbar.arrows_move_shift_or_ctrl_adjusts_edges"), Kind::Note, |_| {}),
        choice(tr!("topbar.screenshot_confirmation"), &[(0, tr!("topbar.preview_2").into()), (2, tr!("topbar.brief").into()), (1, tr!("topbar.off_11").into())], crate::opt(Opt::ShotHint), |v| crate::set_opt(Opt::ShotHint, v)),
        toggle(tr!("topbar.automatically_copy_screenshots"), !on(Opt::ShotAutoCopy), || {
            let (copy, upload) = apply_shot_auto_copy(crate::opt(Opt::ShotAutoCopy) != 0, crate::opt(Opt::ShotAutoUpload));
            crate::set_opt(Opt::ShotAutoCopy, copy as u32);
            if copy { crate::set_opt(Opt::ShotAutoUpload, upload); }
        }).hint(tr!("topbar.copy_screenshots_to_the_clipboard_immedi")),
        choice(
            tr!("topbar.automatically_upload_screenshots"),
            &[
                (0, tr!("topbar.off_11").into()),
                (1, tr!("topbar.k_1_hour").into()),
                (2, tr!("topbar.k_12_hours").into()),
                (3, tr!("topbar.k_24_hours").into()),
                (4, tr!("topbar.k_72_hours").into()),
            ],
            shot_auto_upload_value(crate::opt(Opt::ShotAutoUpload)),
            |v| {
                let (copy, upload) = apply_shot_auto_upload(crate::opt(Opt::ShotAutoCopy) != 0, v);
                crate::set_opt(Opt::ShotAutoUpload, upload);
                if upload != 0 { crate::set_opt(Opt::ShotAutoCopy, copy as u32); }
            },
        ).hint(tr!("topbar.automatically_upload_screenshots_hint")),
        toggle(tr!("topbar.prtsc_under_explorer_too"), !on(Opt::ShotAlways), || flip(Opt::ShotAlways)),
        toggle(tr!("topbar.the_key_captures_a_region"), crate::prtsc_region(), || crate::set_opt(Opt::PrtScRegion, if crate::prtsc_region() { 2 } else { 1 })).hint(tr!("topbar.island_button_too")),
        toggle(tr!("topbar.prtsc_captures_the_primary_display_only"), crate::prtsc_primary(), || flip(Opt::PrtScPrimary)).hint(tr!("topbar.windows_primary_display_not_the_monitor")),
        toggle(tr!("topbar.the_key_opens_windows_snipping_tool"), !on(Opt::PrtScWindows), || flip(Opt::PrtScWindows)).hint(tr!("topbar.island_button_too")),
        head(tr!("topbar.where_it_goes")),
        toggle(tr!("topbar.to_the_clipboard"), on(Opt::ShotNoClip), || {
            flip(Opt::ShotNoClip);
            if crate::opt(Opt::ShotNoClip) != 0 {
                crate::set_opt(Opt::ShotNoFile, 0); // a screenshot has to go somewhere
            }
        }),
        toggle(tr!("topbar.to_a_file"), on(Opt::ShotNoFile), || {
            flip(Opt::ShotNoFile);
            if crate::opt(Opt::ShotNoFile) != 0 {
                crate::set_opt(Opt::ShotNoClip, 0);
            }
        }),
        Row::new(tr!("topbar.folder"), Kind::Action, |_| {
            if let Some(path) = winrust_picker::choose_folder(WIN.get(), None, None)
                && let Some(text) = shot_text() { let _ = winrust_common::user_fs::write(shot::cfg_file(), shotcfg::with_line(&text, "folder", &path.to_string_lossy())); }
        }).hint(shot::folder(&c, now).to_string_lossy()),
    ];
    names::rows(&mut v, &c.name);
    v.extend([
        Row::new(tr!("topbar.name_template_text_file"), Kind::Action, |_| edit_shot_file()).hint(if c.name.is_empty() { shotcfg::DEFAULT_NAME.to_string() } else { c.name.clone() }),
        head(tr!("topbar.format")),
        choice(tr!("topbar.file_format"), &[(0, "PNG".to_string()), (1, "JPG".to_string()), (2, "WEBP".to_string())], crate::opt(Opt::ShotFormat), |f| crate::set_opt(Opt::ShotFormat, f)),
    ]);
    if crate::opt(Opt::ShotFormat) == 1 {
        let q: Vec<_> = [60u32, 75, 85, 90, 95, 100].into_iter().map(|q| (q, q.to_string())).collect();
        v.push(choice(tr!("topbar.jpg_quality"), &q, match crate::opt(Opt::ShotQuality) { 0 => 90, q => q }, |q| crate::set_opt(Opt::ShotQuality, q)));
    }
    v.push(head(tr!("topbar.screen_recording")));
    v.push(toggle(tr!("topbar.record_the_computer_s_sound"), on(Opt::RecNoSound), || flip(Opt::RecNoSound)).hint(i18n::shortcuts::get(i18n::shortcuts::Action::BarRecord).display()));
    v.push(toggle(tr!("topbar.record_the_microphone"), !on(Opt::RecMic), || flip(Opt::RecMic)));
    v.push(toggle(tr!("topbar.automatically_copy_recordings"), !on(Opt::RecAutoCopy), || flip(Opt::RecAutoCopy)).hint(tr!("topbar.puts_the_finished_recording_s_file_on_th")));
    use crate::clip::toolbar;
    let mut prev = None;
    for (index, (label, tool, visible)) in toolbar::buttons().into_iter().enumerate() {
        if prev != Some(tool) {
            v.push(head(if tool { tr!("topbar.screenshot_toolbar_annotation_tools") } else { tr!("topbar.screenshot_toolbar_actions") }));
            prev = Some(tool);
        }
        let toggle = if visible { tr!("topbar.hide") } else { tr!("topbar.show") };
        let chips = vec!["←".into(), "→".into(), toggle.into()];
        v.push(Row::new(label, Kind::Choice(chips, None), move |op| toolbar::change(index, op)));
    }
    v.push(Row::new(tr!("topbar.reset_screenshot_toolbar"), Kind::Action, |_| toolbar::reset()));
    v
}
