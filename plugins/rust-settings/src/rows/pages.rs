//! Hardware/storage About rows and static page definitions.

use super::*;

/// The processor model from the registry ("" when Windows does not say).
pub(crate) fn cpu_name() -> String {
    sys::string(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").map(|s| s.trim().to_string()).unwrap_or_default()
}

/// RelationProcessorCore records among the relationships of a GetLogicalProcessorInformationEx buffer.
pub(crate) fn core_records(rels: &[i32]) -> u32 {
    rels.iter().filter(|&&r| r == RelationProcessorCore).count() as u32
}

/// Physical cores, counted from the RelationProcessorCore records (0 when the call fails).
pub(crate) fn cpu_cores() -> u32 {
    let mut len = 0u32;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len) };
    if len == 0 {
        return 0;
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr().cast(), &mut len) } == 0 {
        return 0;
    }
    // records are as long as their Size says, shorter than the struct (a core's is 48 bytes, the struct 80): read only the
    // Relationship and Size at the head of each, or the last core is lost
    let (mut rels, mut off) = (vec![], 0usize);
    let field = |o: usize| u32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
    while off + 8 <= len as usize {
        let size = field(off + 4) as usize;
        if size < 8 || off + size > len as usize {
            break;
        }
        rels.push(field(off) as i32);
        off += size;
    }
    core_records(&rels)
}

/// Logical processors on the machine, across all processor groups (0 when the call fails).
pub(crate) fn logical_processors() -> u32 {
    use windows_sys::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount};
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }
}

/// "Intel Core i7 (ядер: 8, логических процессоров: 16)"; a count the system did not give is left out.
pub(crate) fn cpu_text(name: &str, cores: u32, logical: u32) -> String {
    let name = if name.trim().is_empty() { "?" } else { name };
    match (cores, logical) {
        (0, 0) => name.to_string(),
        (c, 0) => trf!("rust_settings.cores", name, c),
        (0, l) => trf!("rust_settings.logical_processors", name, l),
        (c, l) => trf!("rust_settings.cores_logical_processors", name, c, l),
    }
}

/// "Диск C:", the name of a drive's row (System and About).
pub(super) fn drive_name(l: char) -> String {
    trf!("rust_settings.drive", l)
}

/// "300.0 GB из 500.0 GB занято" for one fixed drive.
pub(crate) fn drive_used(free: u64, total: u64) -> String {
    drive_used_text(&power::size(total.saturating_sub(free)), &power::size(total))
}

pub(crate) fn drive_used_text(used: &str, total: &str) -> String {
    trf!("rust_settings.of_used", used, total)
}

/// The Storage section of About: one row per fixed drive with how much of it is used.
pub(crate) fn about_storage_rows() -> Vec<Row> {
    let drives = power::drives();
    if drives.is_empty() {
        return vec![];
    }
    let mut rows = vec![Row::Header(tr!("rust_settings.storage").into())];
    rows.extend(drives.into_iter().map(|(l, free, total)| Row::Info(drive_name(l), drive_used(free, total))));
    rows
}

/// Copy the displayed processor and memory, intentionally excluding the computer name.
fn device_rows(computer_name: String, cpu: String, ram: String) -> Vec<Row> {
    let mut rows = vec![
        Row::Header(tr!("rust_settings.device").into()),
        Row::Info(tr!("rust_settings.computer_name").into(), computer_name),
        Row::Info(tr!("rust_settings.processor").into(), cpu),
        Row::Info(tr!("rust_settings.memory").into(), ram),
    ];
    let text = rows[2..].iter().filter_map(|r| match r {
        Row::Info(label, value) => Some(format!("{label}: {value}")),
        _ => None,
    }).collect::<Vec<_>>().join("\r\n");
    rows.push(Row::Item(tr!("rust_settings.copy_processor_and_memory").into(), String::new(), Cmd::CopyHardwareInfo(text)));
    rows
}

#[cfg(test)]
mod device_rows_tests {
    use super::*;

    #[test]
    fn copy_contains_exactly_processor_and_memory_without_device_name() {
        let rows = device_rows("PRIVATE-HOST".into(), "Example CPU".into(), "16 GB".into());
        let [Row::Header(_), Row::Info(_, name), Row::Info(cpu_label, cpu), Row::Info(ram_label, ram), Row::Item(_, _, Cmd::CopyHardwareInfo(text))] = rows.as_slice() else {
            panic!("expected device rows and one hardware copy action");
        };
        assert_eq!(name, "PRIVATE-HOST");
        assert_eq!(text, &format!("{cpu_label}: {cpu}\r\n{ram_label}: {ram}"));
        assert_eq!(text.lines().count(), 2);
        assert!(!text.contains(name));
    }
}

/// Windows details are safe to share on their own; leave device name and hardware outside the copy.
fn windows_rows(edition: String, version: String, build: String) -> Vec<Row> {
    let mut rows = vec![
        Row::Info(tr!("rust_settings.edition").into(), edition),
        Row::Info(tr!("rust_settings.version_2").into(), version),
        Row::Info(tr!("rust_settings.build").into(), build),
    ];
    let text = rows.iter().filter_map(|r| match r {
        Row::Info(label, value) => Some(format!("{label}: {value}")),
        _ => None,
    }).collect::<Vec<_>>().join("\r\n");
    rows.push(Row::Item(tr!("rust_settings.copy_windows_details").into(), String::new(), Cmd::CopyWindowsInfo(text)));
    rows
}

#[cfg(test)]
mod windows_rows_tests {
    use super::*;

    #[test]
    fn copy_contains_exactly_the_three_displayed_windows_fields() {
        let rows = windows_rows("Windows 11 Pro".into(), "24H2".into(), "26100".into());
        let [Row::Info(edition_label, edition), Row::Info(version_label, version), Row::Info(build_label, build), Row::Item(_, _, Cmd::CopyWindowsInfo(text))] = rows.as_slice() else {
            panic!("expected three details and one copy action");
        };
        assert_eq!((edition.as_str(), version.as_str(), build.as_str()), ("Windows 11 Pro", "24H2", "26100"));
        assert_eq!(text, &format!("{edition_label}: {edition}\r\n{version_label}: {version}\r\n{build_label}: {build}"));
        assert_eq!(text.lines().count(), 3);
    }
}

pub(crate) fn pages() -> Vec<Page> {
    pages_for(|_| true)
}

/// Every page with its title; the rows only of those `build` asks for: reading all of them was a third of the start.
pub(crate) fn pages_for(build: impl Fn(usize) -> bool) -> Vec<Page> {
    let rows = |i: usize, read: &dyn Fn() -> Vec<Row>| if build(i) { read() } else { vec![] };
    let reg = |n| sys::string(HKEY_LOCAL_MACHINE, NT, n).unwrap_or_default();
    let build: u32 = reg("CurrentBuild").parse().unwrap_or(0);
    let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    let ram = if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 { gb(mem.ullTotalPhys) } else { "?".into() };
    let cpu = cpu_text(&cpu_name(), cpu_cores(), logical_processors());
    let head = |s: &str| Row::Header(s.into());
    vec![
        Page { title: tr!("rust_settings.display_3").into(), rows: rows(0, &display_rows) },
        Page { title: tr!("rust_settings.sound").into(), rows: rows(1, &sound_rows) },
        Page { title: tr!("rust_settings.power_storage").into(), rows: rows(2, &power_rows) },
        Page { title: tr!("rust_settings.network_2").into(), rows: rows(NET_PAGE, &network_rows) },
        Page { title: "Bluetooth".into(), rows: rows(BT_PAGE, &bt_rows) },
        Page { title: tr!("rust_settings.apps").into(), rows: vec![] }, // read when the page opens
        Page { title: tr!("rust_settings.default_apps").into(), rows: vec![] }, // read live
        Page { title: tr!("rust_settings.windows_update").into(), rows: rows(WU_PAGE, &wu_rows) },
        Page {
            title: tr!("rust_settings.personalization").into(),
            rows: rows(PERSONAL_PAGE, &personalization_rows),
        },
        Page {
            title: tr!("rust_settings.wallpapers").into(),
            rows: rows(WALL_PAGE, &|| {
                let mut rows = vec![head(tr!("rust_settings.desktop_background"))];
            rows.extend((0..4).map(Row::Preview));
            rows.extend(backdrop::row());
            rows.extend([
                Row::Item(tr!("rust_settings.choose_a_picture").into(), String::new(), Cmd::Wallpaper),
                backdrop::fit_row(),
                Row::Cycle(tr!("rust_settings.solid_color").into(), wall::color_text, Op::DeskColor),
            ]);
            rows.extend(wall::link::rows());
            rows.extend(wall::lock::rows());
                rows.extend(live::rows());
                rows
            }),
        },
        Page { title: tr!("rust_settings.taskbar").into(), rows: rows(TOPBAR_PAGE, &topbar_opts::rows) },
        Page { title: tr!("rust_settings.explorer_context_menu").into(), rows: rows(MENU_PAGE, &menu_rows) },
        Page { title: tr!("rust_settings.security").into(), rows: rows(SECURITY_PAGE, &security::rows) },
        Page { title: tr!("rust_settings.shortcuts").into(), rows: rows(SHORTCUTS_PAGE, &shortcuts_rows) },
        Page { title: tr!("rust_settings.winrust_updates").into(), rows: rows(WINRUST_UPDATE_PAGE, &winrust_update_rows) },
        Page {
            title: tr!("rust_settings.about").into(),
            rows: rows(ABOUT_PAGE, &|| {
                let mut rows = device_rows(std::env::var("COMPUTERNAME").unwrap_or_default(), cpu.clone(), ram.clone());
                rows.extend(about_storage_rows());
                rows.extend([
                    head("Windows"),
                ]);
                rows.extend(windows_rows(os_name(&reg("ProductName"), build), reg("DisplayVersion"), reg("CurrentBuild")));
                rows.extend([
                    head("WinRust"),
                    Row::Info(tr!("rust_settings.version_2").into(), winrust_version()),
                    // About keeps installed version visible; update controls live on the WinRust Updates page.
                ]);
                rows
            }),
        },
    ]
}

/// The topbar is installed: only it reads the list of displays without a taskbar and exposes its page.
pub(crate) fn topbar_installed() -> bool {
    std::path::PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join(r"topbar\topbar.exe").is_file()
}

pub(crate) fn page_visible_with(page: usize, has_topbar: bool) -> bool {
    page != TOPBAR_PAGE || has_topbar
}

pub(crate) fn page_visible(page: usize) -> bool {
    page_visible_with(page, topbar_installed())
}

fn personalization_rows() -> Vec<Row> {
    let head = |s: &str| Row::Header(s.into());
    let mut rows = look::appearance_rows();
    look::caelestia::sync_rows(&mut rows);
    rows.extend(look::colors::rows());
    rows.push(head(tr!("rust_settings.winrust_bar_desktop")));
    rows.extend(look::personal_rows());
    rows.push(topbar_opts::tiler::row());
    rows.push(hinted(Row::Switch(tr!("rust_settings.show_mini_button_ctrl_m").into(), || Some(crate::mini::button_visible()), Op::MiniButton),
                    tr!("rust_settings.shows_the_compact_mini_window_toggle_in")));
    rows.extend(startmenu_rows::rows());
    crate::deskicon_rows::append(&mut rows); // desktop icons controlled by Windows' desktop icon settings
    rows.extend(crate::explorer_opts::rows()); // file extensions and deletion behaviour shared with rust-explorer
    rows.extend([
        head(tr!("rust_settings.windows_theme")),
        hinted(toggle_row(tr!("rust_settings.dark_theme_for_apps"), PERSONALIZE, "AppsUseLightTheme", 0, 1),
                    tr!("rust_settings.switches_light_or_dark_mode_inside_app_w")),
        hinted(toggle_row(tr!("rust_settings.dark_theme_for_the_system"), PERSONALIZE, "SystemUsesLightTheme", 0, 1),
                    tr!("rust_settings.switches_light_or_dark_mode_for_the_task")),
        hinted(toggle_row(tr!("rust_settings.transparency_effects"), PERSONALIZE, "EnableTransparency", 1, 1),
                    tr!("rust_settings.translucent_blur_mica_and_acrylic_behind")),
        hinted(toggle_row(tr!("rust_settings.accent_color_on_title_bars"), r"Software\Microsoft\Windows\DWM", "ColorPrevalence", 1, 0),
                    tr!("rust_settings.tints_active_window_title_bars_and_borde")),
        head(tr!("rust_settings.interface_font")),
        Row::Item(tr!("rust_settings.ui_font").into(), winrust_common::style::ui_face().to_string(), Cmd::UiFont),
        Row::Item(tr!("rust_settings.reset_ui_font").into(), tr!("rust_settings.default_3").into(), Cmd::ResetUiFont),
        head(tr!("rust_settings.language")),
        Row::Cycle(tr!("rust_settings.interface_language").into(), lang_text, Op::UiLang),
        Row::Cycle(tr!("rust_settings.calendar_mode_label").into(), cal_mode_text, Op::CalMode),
        Row::Cycle(tr!("rust_settings.calendar_digits_label").into(), cal_digits_text, Op::CalDigits),
        Row::Cycle(tr!("rust_settings.calendar_clock_label").into(), cal_clock_text, Op::CalClock),
        Row::Cycle(tr!("rust_settings.calendar_explorer_label").into(), cal_explorer_text, Op::CalExplorer),
    ]);
    rows
}

fn cal_mode_text() -> String {
    match winrust_common::jalali::config().mode {
        winrust_common::jalali::CalendarMode::Auto => tr!("rust_settings.calendar_mode_auto"),
        winrust_common::jalali::CalendarMode::BothJalaliFirst => tr!("rust_settings.calendar_mode_both_jalali"),
        winrust_common::jalali::CalendarMode::Jalali => tr!("rust_settings.calendar_mode_jalali"),
        winrust_common::jalali::CalendarMode::BothGregFirst => tr!("rust_settings.calendar_mode_both_greg"),
        winrust_common::jalali::CalendarMode::Gregorian => tr!("rust_settings.calendar_mode_gregorian"),
    }.into()
}

fn cal_digits_text() -> String {
    if winrust_common::jalali::config().persian_digits {
        tr!("rust_settings.calendar_tristate_on")
    } else {
        tr!("rust_settings.calendar_tristate_off")
    }.into()
}

fn cal_clock_text() -> String {
    tristate_text(winrust_common::jalali::config().clock_jalali)
}

fn cal_explorer_text() -> String {
    tristate_text(winrust_common::jalali::config().explorer_jalali)
}

fn tristate_text(s: winrust_common::jalali::TriState) -> String {
    match s {
        winrust_common::jalali::TriState::Auto => tr!("rust_settings.calendar_tristate_auto"),
        winrust_common::jalali::TriState::On => tr!("rust_settings.calendar_tristate_on"),
        winrust_common::jalali::TriState::Off => tr!("rust_settings.calendar_tristate_off"),
    }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personalization_sections_have_headers_in_order_and_keep_every_row() {
        let rows = personalization_rows();
        assert!(matches!(rows.first(), Some(Row::Header(_))));
        let headers: Vec<usize> = rows.iter().enumerate().filter_map(|(i, r)| matches!(r, Row::Header(_)).then_some(i)).collect();
        assert_eq!(headers.len(), 10);
        assert!(headers.windows(2).all(|w| w[1] > w[0] + 1), "every section must have at least one row");
        let pos = |pred: fn(&Row) -> bool| rows.iter().position(pred).expect("missing expected row");
        let order = [
            pos(|r| matches!(r, Row::Cycle(_, _, Op::Gallery))),
            pos(|r| matches!(r, Row::Swatches(0) | Row::Info(..))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::Aurora)))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::Terminal)))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::Look(7))))),
            pos(|r| matches!(r, Row::Cycle(_, _, Op::Look(10)))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::Look(8))))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::Look(9))))),
            pos(|r| matches!(r, Row::Switch(_, _, Op::BarFlag(_)))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::MiniButton)))),
            pos(|r| matches!(r, Row::Switch(_, _, Op::StartList))),
            pos(|r| matches!(r, Row::Switch(_, _, Op::StartGroups))),
            pos(|r| matches!(r, Row::Item(_, _, Cmd::ThemesPage))),
            pos(|r| matches!(r, Row::Cycle(_, _, Op::ExplorerOpt(0)))),
            pos(|r| matches!(r, Row::Switch(_, _, Op::ExplorerFlag(0)))),
            pos(|r| matches!(r, Row::Switch(_, _, Op::ExplorerFlag(1)))),
            pos(|r| matches!(r, Row::Switch(_, _, Op::ExplorerFlag(2)))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Toggle { name: "AppsUseLightTheme", .. }))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Toggle { name: "SystemUsesLightTheme", .. }))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Toggle { name: "EnableTransparency", .. }))),
            pos(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Toggle { name: "ColorPrevalence", .. }))),
            pos(|r| matches!(r, Row::Item(_, _, Cmd::UiFont))),
            pos(|r| matches!(r, Row::Item(_, _, Cmd::ResetUiFont))),
            pos(|r| matches!(r, Row::Cycle(_, _, Op::UiLang))),
        ];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "rows out of expected order: {order:?}");
    }
}
