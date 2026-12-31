use super::*;
fn power_off_marker() -> PathBuf {
    appdata_file("topbar-no-power.txt")
}

/// Whether the taskbar power pill includes Hibernate: Windows must support hibernation
/// and `Opt::NoBarHibernate` must be 0 (default = shown).
pub(crate) fn show_pill_hibernate(can_hibernate: bool, hide_opt: u32) -> bool {
    can_hibernate && hide_opt == 0
}

/// The buttons of the pill; none when switched off in the bar's settings (#208), and the pill takes no room then.
/// The Windows 7 style shows only the touch keyboard here: Restart and Shut down live in Start's shut-down button.
pub(crate) fn power_keys() -> Vec<i32> {
    if win7() {
        return if opt(Opt::Keyboard) != 0 { vec![KEYB] } else { Vec::new() };
    }
    static HIB: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let show_hib = show_pill_hibernate(*HIB.get_or_init(winrust_common::power::can_hibernate), opt(Opt::NoBarHibernate));
    let mut keys = pill_keys(opt(Opt::Keyboard) != 0, power_shown(), show_hib, opt(Opt::PowerOrder));
    if winrust_common::style::caelestia() {
        keys.retain(|&k| k == POW_S || k == KEYB); // a side bar offers Shut down only
    }
    keys
}

/// The pill's keys: `keyboard` adds the touch keyboard, `shown` the power buttons, `hibernate` the Hibernate button,
/// `order` the chosen power button order (see `OPTS`: 0 Restart, Hibernate, Shut down; 1 Restart, Shut down,
/// Hibernate; 2 Hibernate, Restart, Shut down; 3 Hibernate, Shut down, Restart; 4 Shut down, Hibernate, Restart;
/// 5 Shut down, Restart, Hibernate; unknown falls back to 0).
pub(super) fn pill_keys(keyboard: bool, shown: bool, hibernate: bool, order: u32) -> Vec<i32> {
    let mut keys = Vec::new();
    if keyboard {
        keys.push(KEYB);
    }
    if shown {
        let preset: [i32; 3] = match order {
            1 => [POW_R, POW_S, POW_H],
            2 => [POW_H, POW_R, POW_S],
            3 => [POW_H, POW_S, POW_R],
            4 => [POW_S, POW_H, POW_R],
            5 => [POW_S, POW_R, POW_H],
            _ => [POW_R, POW_H, POW_S],
        };
        keys.extend(preset.into_iter().filter(|&k| hibernate || k != POW_H));
    }
    keys
}

/// The localized word on a power button, shared by the tooltip and the settings' "Power button order" choice.
pub(crate) fn power_name(key: i32) -> &'static str {
    match key {
        POW_R => tr!("topbar.restart"),
        POW_S => tr!("topbar.shut_down_2"),
        POW_H => tr!("topbar.hibernate_2"),
        _ => "",
    }
}

/// Hibernate's glyph, shared by the pill and Start's power row: the clock (Segoe Fluent's power ring is half drawn).
pub(crate) fn hibernate_glyph() -> &'static str {
    "\u{E823}"
}

pub(crate) fn power_shown() -> bool {
    !power_off_marker().exists()
}

pub(crate) fn set_power_shown(on: bool) {
    let _ = if on { winrust_common::user_fs::remove_file(power_off_marker()) } else { winrust_common::user_fs::write(power_off_marker(), "1") };
}

/// Start's power buttons, left to right: lock, switch user (with other accounts on the PC), sign out, sleep, hibernate (where
/// the PC can), restart, shut down.
pub(crate) fn start_power(hibernate: bool, other_accounts: bool) -> Vec<u8> {
    [0, 6, 5, 1, 4, 2, 3].into_iter().filter(|&p| (p != 4 || hibernate) && (p != 6 || other_accounts)).collect()
}

/// Whether Start power button `id` is visible under `hidden_mask` (bit `1 << id` hides it).
pub(crate) fn start_power_shown(hidden_mask: u32, id: u8) -> bool {
    id >= 32 || (hidden_mask & (1u32 << id)) == 0
}

/// Filters Start's supported power button list by the `Opt::HideStartPower` bitmask (bit `1 << id` = hidden).
pub(crate) fn visible_start_power(base: &[u8], hidden_mask: u32) -> Vec<u8> {
    base.iter().copied().filter(|&id| start_power_shown(hidden_mask, id)).collect()
}

/// Flips the visibility bit for Start power button `id` in `hidden_mask`.
pub(crate) fn toggle_power_bit(hidden_mask: u32, id: u8) -> u32 {
    if id < 32 { hidden_mask ^ (1u32 << id) } else { hidden_mask }
}

/// Somebody else has signed in on this PC before, and Windows' policy does not hide switching between accounts.
pub(crate) fn has_other_accounts() -> bool {
    use winrust_common::reg::{get_dword, subkeys};
    people(&subkeys(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList")) > 1
        && get_dword(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "HideFastUserSwitching") != Some(1)
}

/// How many of the profiles belong to people (local, domain or Entra accounts), not to Windows' own services.
fn people(sids: &[String]) -> usize {
    sids.iter().filter(|s| (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-1-")) && !s.ends_with(".bak")).count()
}

/// Shows Windows' sign-in screen and leaves this session running, as Windows' own Switch user does (#2423).
pub(crate) fn switch_user() {
    use windows_sys::Win32::System::{RemoteDesktop::{WTS_CURRENT_SESSION, WTSDisconnectSession}, Shutdown::LockWorkStation};
    unsafe {
        if WTSDisconnectSession(null_mut(), WTS_CURRENT_SESSION, 0) == 0 {
            LockWorkStation(); // refused: the lock screen leads to the other accounts too
        }
    }
}

/// The question that comes before a power action; `p` is the Start flyout's power index: 0 lock, 1 sleep, 2 restart,
/// 3 shut down, 4 hibernate, 5 sign out, 6 switch user.
pub(crate) fn power_question(p: u8) -> &'static str {
    match p {
        0 => tr!("topbar.lock_the_computer"),
        1 => tr!("topbar.put_the_computer_to_sleep"),
        2 => tr!("topbar.restart_the_computer"),
        3 => tr!("topbar.shut_down_the_computer"),
        6 => tr!("topbar.switch_to_another_user"),
        5 => tr!("topbar.sign_out_of_windows"),
        _ => tr!("topbar.hibernate_the_computer"),
    }
}

/// Action labels shared with the Start menu confirmation.
pub(crate) fn power_verb(p: u8) -> &'static str {
    match p {
        0 => tr!("topbar.lock_2"),
        1 => tr!("topbar.sleep_2"),
        2 => tr!("topbar.restart_2"),
        3 => tr!("topbar.shut_down_3"),
        6 => tr!("topbar.switch"),
        5 => tr!("topbar.sign_out_2"),
        _ => tr!("topbar.hibernate_3"),
    }
}

pub(crate) fn power_cancel() -> &'static str {
    tr!("topbar.cancel_2")
}


pub(crate) fn should_ask_power(confirm_on: bool) -> bool {
    confirm_on
}

pub(crate) fn power_confirm() -> bool {
    opt(Opt::NoPowerConfirm) == 0
}

/// Topbar, Win+X and the secondary power menus share the same modal prompt.
pub(crate) unsafe fn ask_power(p: u8) -> bool {
    if !should_ask_power(power_confirm()) {
        return true;
    }
    dialog::confirm(fly::power_face(p).0, power_question(p).to_string(), power_verb(p), matches!(p, 2 | 3))
}

/// Restart, shut down or hibernate only when the selected key is still available.
pub(crate) unsafe fn power_click(key: i32) {
    if !power_keys().contains(&key) {
        return;
    }
    if key == POW_H {
        if winrust_common::power::can_hibernate() && ask_power(4) {
            let _ = winrust_common::power::shutdown_exe(&["/h"]);
        }
        return;
    }
    let (p, action) = match key {
        POW_R => (2, winrust_common::power::Action::Restart),
        POW_S => (3, winrust_common::power::Action::ShutDown),
        _ => return,
    };
    if ask_power(p) {
        let _ = action.run();
    }
}

fn hide_power_label() -> &'static str {
    tr!("topbar.hide_power_buttons")
}

unsafe fn hide_power_buttons() {
    if crate::settings::bar_settings_locked() {
        return;
    }
    set_power_shown(false);
    crate::settings::relook(true);
}

fn restart_menu_items(show_hide: bool) -> Vec<fly::MItem> {
    let mut items = vec![
        fly::MItem::new(tr!("topbar.advanced_startup")),
        fly::MItem::new(tr!("topbar.uefi_bios_settings")),
    ];
    if show_hide {
        items.push(fly::MItem::new(hide_power_label()).sep());
    }
    items
}

unsafe fn open_restart_menu(x: i32, on_bar: bool) {
    let show_hide = on_bar && !crate::settings::bar_settings_locked();
    let items = restart_menu_items(show_hide);
    let sub = tr!("topbar.safe_mode_driver_signature_off");
    fly::menu(x, Some((null_mut(), "\u{E777}", tr!("topbar.restart_to").to_string(), sub.to_string())), items, move |i| {
        if show_hide && i == 2 {
            hide_power_buttons();
            return;
        }
        let args: &[&str] = match i {
            0 => &["/r", "/o", "/t", "0"],
            1 => &["/r", "/fw", "/t", "0"],
            _ => return,
        };
        if !ask_power(2) {
            return; // both restart entries restart the PC
        }
        let ok = Command::new("shutdown.exe").args(args).creation_flags(NO_WINDOW).status().is_ok_and(|s| s.success());
        if !ok {
            let t = tr!("topbar.windows_refused_this_restart_it_needs_ue");
            MessageBoxW(BAR.load(Relaxed) as HWND, wide(t).as_ptr(), wide("WinRust").as_ptr(), winrust_common::message_flags() | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND);
        }
    });
}

/// Right click on Start's Restart button (#270): Windows' own startup options hold Safe Mode (three kinds) and
/// "disable driver signature enforcement" for one boot, so nothing in the boot configuration has to be changed and put back.
pub(crate) unsafe fn restart_menu(x: i32) {
    open_restart_menu(x, false);
}

/// Right click on the taskbar's Restart button: startup options plus a direct way to hide the taskbar power buttons.
pub(crate) unsafe fn bar_restart_menu(x: i32) {
    open_restart_menu(x, true);
}

/// Right click on the taskbar's Shut down or Hibernate button: hide the taskbar power buttons.
pub(crate) unsafe fn power_hide_menu(x: i32) {
    if crate::settings::bar_settings_locked() {
        return;
    }
    let items = vec![fly::MItem::new(hide_power_label())];
    fly::menu(x, None, items, |_| hide_power_buttons());
}

/// Right-click on Start's Sleep button: Hibernate, when Windows has it switched on (#509; also in Win+X).
pub(crate) unsafe fn sleep_menu(x: i32) {
    if !winrust_common::power::can_hibernate() {
        return;
    }
    let items = vec![fly::MItem::new(tr!("topbar.hibernate"))];
    fly::menu(x, None, items, |_| {
        if ask_power(4) {
            let _ = winrust_common::power::shutdown_exe(&["/h"]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accounts_of_people_count_as_other_users() {
        let sids = ["S-1-5-18", "S-1-5-19", "S-1-5-20", "S-1-5-21-1-2-3-1001", "S-1-5-21-1-2-3-1001.bak", "S-1-5-80-7"].map(String::from);
        assert_eq!(super::people(&sids), 1);
        let shared = ["S-1-5-21-1-2-3-1001", "S-1-5-21-1-2-3-1002", "S-1-12-1-4-5-6-7"].map(String::from);
        assert_eq!(super::people(&shared), 3);
    }

    #[test]
    fn visible_start_power_filters_by_bitmask() {
        let full = start_power(true, true);
        assert_eq!(full, [0, 6, 5, 1, 4, 2, 3]);
        assert_eq!(visible_start_power(&full, 0), full);
        // Hide each individual power/session button and verify only that one disappears.
        for &id in &full {
            let masked = visible_start_power(&full, 1u32 << id);
            assert!(!masked.contains(&id), "id {id} should be hidden");
            assert_eq!(masked.len(), full.len() - 1);
        }
        // Hide Lock (0), Sign out (5), and Sleep (1) on a standard machine (no hibernate/other accounts).
        let core = start_power(false, false);
        assert_eq!(core, [0, 5, 1, 2, 3]);
        let mask = (1u32 << 0) | (1u32 << 5) | (1u32 << 1);
        assert_eq!(visible_start_power(&core, mask), [2, 3]);
        // Hide every button cleanly -> empty vec.
        let all_hidden = full.iter().fold(0u32, |m, &id| m | (1u32 << id));
        assert!(visible_start_power(&full, all_hidden).is_empty());
        assert!(visible_start_power(&core, u32::MAX).is_empty());
    }

    #[test]
    fn toggle_power_bit_round_trips_independently() {
        let mut mask = 0u32;
        for id in [0u8, 1, 2, 3, 4, 5, 6] {
            assert!(start_power_shown(mask, id));
            mask = toggle_power_bit(mask, id);
            assert!(!start_power_shown(mask, id));
        }
        // Flipping Sleep (1) back on leaves all other bits hidden.
        mask = toggle_power_bit(mask, 1);
        assert!(start_power_shown(mask, 1));
        for id in [0u8, 2, 3, 4, 5, 6] {
            assert!(!start_power_shown(mask, id));
        }
        // Flipping every remaining hidden bit returns mask to 0.
        for id in [0u8, 2, 3, 4, 5, 6] {
            mask = toggle_power_bit(mask, id);
        }
        assert_eq!(mask, 0);
        // Out-of-range id is a safe no-op.
        assert_eq!(toggle_power_bit(0b101, 32), 0b101);
        assert!(start_power_shown(u32::MAX, 32));
    }

    #[test]
    fn should_ask_power_follows_confirmation_setting() {
        assert!(super::should_ask_power(true));
        assert!(!super::should_ask_power(false));
    }

    #[test]
    fn hide_bar_hibernate_omits_only_hibernate_across_all_power_orders() {
        assert!(show_pill_hibernate(true, 0));
        assert!(!show_pill_hibernate(true, 1));
        assert!(!show_pill_hibernate(true, 42));
        assert!(!show_pill_hibernate(false, 0));
        assert!(!show_pill_hibernate(false, 1));

        let with_hib = [
            [POW_R, POW_H, POW_S],
            [POW_R, POW_S, POW_H],
            [POW_H, POW_R, POW_S],
            [POW_H, POW_S, POW_R],
            [POW_S, POW_H, POW_R],
            [POW_S, POW_R, POW_H],
        ];
        for (i, want) in with_hib.iter().enumerate() {
            let order = i as u32;
            assert_eq!(pill_keys(false, true, show_pill_hibernate(true, 0), order), *want);
            let expected_no_hib = if i < 3 { [POW_R, POW_S] } else { [POW_S, POW_R] };
            assert_eq!(pill_keys(false, true, show_pill_hibernate(true, 1), order), expected_no_hib);
            assert_eq!(pill_keys(true, true, show_pill_hibernate(true, 1), order), [KEYB, expected_no_hib[0], expected_no_hib[1]]);
            assert_eq!(pill_keys(false, true, show_pill_hibernate(false, 0), order), expected_no_hib);
            assert_eq!(pill_keys(false, true, show_pill_hibernate(false, 1), order), expected_no_hib);
            // Independent of hiding the entire power pill.
            assert!(pill_keys(false, false, show_pill_hibernate(true, 1), order).is_empty());
            assert_eq!(pill_keys(true, false, show_pill_hibernate(true, 1), order), [KEYB]);
        }
        // Completely independent of Start menu's HideStartPower bitmask (bit 4 = Hibernate).
        let start_full = start_power(true, true);
        assert!(visible_start_power(&start_full, 0).contains(&4));
        assert!(!visible_start_power(&start_full, 1u32 << 4).contains(&4));
        assert!(pill_keys(false, true, show_pill_hibernate(true, 0), 0).contains(&POW_H));
    }

    #[test]
    fn bar_restart_menu_includes_hide_power_only_on_taskbar() {
        let start_items = restart_menu_items(false);
        assert_eq!(start_items.len(), 2);
        assert!(start_items.iter().all(|it| !it.sep));

        let bar_items = restart_menu_items(true);
        assert_eq!(bar_items.len(), 3);
        assert!(!bar_items[0].sep && !bar_items[1].sep && bar_items[2].sep);
        assert_eq!(bar_items[2].label, hide_power_label());
    }
}
