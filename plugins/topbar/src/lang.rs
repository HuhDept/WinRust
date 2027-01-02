//! topbar: lang (split out of main.rs; shares its items through `super::*`).
use super::*;
mod profile;
pub(crate) use profile::{current_name, paint_language};


mod layouts;
mod menu;
mod worker;

pub(crate) use layouts::{layouts, layout_names, CAN_SWITCH, OWN_SWITCH, LANG_TRY, takes_win_space};
#[cfg(test)]
use layouts::{KlidHint, keyboard_tag, klid_hint, layout_short, splits_services};
pub(crate) use menu::{cancel_flyout_chord, flyout_chord_fallback, lang_menu, own_foreground, next_lang, on_flyout_lang_change, preview_picker};
#[cfg(test)]
use menu::{row_to_mark, should_run_flyout_chord_fallback, switch_label};
pub(crate) use worker::{lang_target, LangRetry, lang_retry, set_lang, sync_flyout_open, init, stop, refresh_lang, lang_ready, sync_poll_rate, fast_poll_active, LANG_LABEL, SIG};
#[cfg(test)]
use worker::LANG_FAST_MS;
#[cfg(test)]
use worker::{fast_poll_ime, is_ime_layout, poll_ms};
#[cfg(test)]
use worker::{IMC_GETCONVERSIONMODE, IMC_GETOPENSTATUS, LANG_MISS_LIMIT, LANG_SOURCE, ime_mode_label, update_language_label};

#[cfg(test)]
mod tests {
    use super::{KlidHint, keyboard_tag, klid_hint, layout_short};

    #[test]
    fn ime_layouts_or_a_polled_drag_need_the_fast_tick() {
        let hkl = |id: usize| super::is_ime_layout(id as _);
        assert!(hkl(0x0804_0804) && hkl(0x0404_0404) && hkl(0x0000_0411) && !hkl(0x0409_0409));
        assert_eq!(super::poll_ms(true, false), Some(super::LANG_FAST_MS));
        assert_eq!(super::poll_ms(false, true), Some(super::LANG_FAST_MS));
        assert_eq!(super::poll_ms(false, false), None);
    }

    #[test]
    fn a_hidden_language_label_does_not_speed_up_the_ime_tick() {
        let jp = 0x0000_0411 as _;
        assert!(super::fast_poll_ime(jp, true));
        assert!(!super::fast_poll_ime(jp, false));
        assert!(!super::fast_poll_ime(0x0409_0409 as _, true));
        assert_eq!(super::poll_ms(super::fast_poll_ime(jp, true), false), Some(super::LANG_FAST_MS));
        assert_eq!(super::poll_ms(super::fast_poll_ime(jp, false), false), None);
    }

    #[test]
    fn the_hidden_bars_notice_names_the_keyboard_only_when_the_language_has_several() {
        let label = |several, method: &str| super::switch_label(several, "English".into(), || method.into());
        assert_eq!(label(false, "US"), "English");
        assert_eq!(label(true, "United Kingdom"), "United Kingdom");
        assert_eq!(label(true, ""), "English"); // a method without a name
    }

    #[test]
    fn klid_hint_uses_layout_half_not_only_language() {
        assert_eq!(klid_hint(0x0409_0409), KlidHint::Direct(0x0409));
        assert_eq!(klid_hint(0x0000_0410), KlidHint::Direct(0x0410));
        // US-International style: device id in the high word carries a Layout Id
        assert_eq!(klid_hint(0xf001_0409), KlidHint::LayoutId(0x0001));
        assert_eq!(klid_hint(0xf00a_0410), KlidHint::LayoutId(0x000a));
        // substituted layout id in HIWORD (e.g. another keyboard under Italian)
        assert_eq!(klid_hint(0x0418_0410), KlidHint::Direct(0x0418));
    }

    #[test]
    fn layout_short_uses_rop_for_romanian_programmers() {
        // primary layout keeps the language tag; variant layouts use the KBD* DLL stem (KBDROPR → ROP)
        assert_eq!(layout_short("00000418", "ROM"), "ROM");
        assert_eq!(layout_short("00020418", "ROM"), "ROP");
        assert_eq!(layout_short("00010418", "ROM"), "ROS");
        assert_eq!(layout_short("00000410", "ITA"), "ITA");
        // Ukrainian (Enhanced) ships KBDUR1.DLL: the digit is a variant number, keep the language tag
        assert_eq!(layout_short("00020422", "UKR"), "UKR");
    }

    #[test]
    fn two_keyboards_of_one_language_have_tags_of_their_own() {
        assert_eq!(keyboard_tag("00000409").as_deref(), Some("US"));
        assert_eq!(keyboard_tag("00000809").as_deref(), Some("UK"));
        assert_eq!(keyboard_tag("no such layout"), None);
    }
}

#[test]
fn ime_mode_follows_conversion() {
    use windows_sys::Win32::{System::SystemServices::{LANG_CHINESE, LANG_ENGLISH, LANG_JAPANESE},
        UI::Input::Ime::{IME_CMODE_FULLSHAPE, IME_CMODE_KATAKANA, IME_CMODE_NATIVE, IME_CMODE_ROMAN}};
    let label = |primary, open: Option<usize>, conversion| ime_mode_label(primary, |command| match command {
        IMC_GETOPENSTATUS => open,
        IMC_GETCONVERSIONMODE => conversion,
        _ => unreachable!(),
    });
    // Chinese: 中 for native, 英 for alphanumeric or IME off.
    assert_eq!(label(LANG_CHINESE as u16, Some(1), Some(0x401)), Some("中"));
    assert_eq!(label(LANG_CHINESE as u16, Some(1), Some(0x400)), Some("英"));
    assert_eq!(label(LANG_CHINESE as u16, Some(1), Some(0)), Some("英"));
    assert_eq!(label(LANG_CHINESE as u16, Some(0), None), Some("英"));
    assert_eq!(label(LANG_CHINESE as u16, Some(1), None), None);
    // Japanese: A for alphanumeric (0x00 / 0x08) or off, あ for hiragana (0x09),
    // ｱ for half-width katakana (0x03), ア for full-width katakana (0x0B / 0x1B).
    let jp = |conversion: usize| label(LANG_JAPANESE as u16, Some(1), Some(conversion));
    assert_eq!(jp(0), Some("A"));
    assert_eq!(jp(IME_CMODE_FULLSHAPE as usize), Some("A"));
    assert_eq!(jp((IME_CMODE_NATIVE | IME_CMODE_FULLSHAPE | IME_CMODE_ROMAN) as usize), Some("あ"));
    assert_eq!(jp((IME_CMODE_NATIVE | IME_CMODE_KATAKANA) as usize), Some("ｱ"));
    assert_eq!(jp((IME_CMODE_NATIVE | IME_CMODE_KATAKANA | IME_CMODE_FULLSHAPE) as usize), Some("ア"));
    assert_eq!(jp((IME_CMODE_NATIVE | IME_CMODE_KATAKANA | IME_CMODE_FULLSHAPE | IME_CMODE_ROMAN) as usize), Some("ア"));
    assert_eq!(label(LANG_JAPANESE as u16, Some(0), Some((IME_CMODE_NATIVE | IME_CMODE_FULLSHAPE) as usize)), Some("A"));
    assert_eq!(label(LANG_JAPANESE as u16, Some(1), None), None);
    assert_eq!(label(LANG_ENGLISH as u16, Some(1), Some(IME_CMODE_NATIVE as usize)), None);
}

#[test]
fn a_failed_japanese_ime_query_holds_the_mode_until_it_expires() {
    use windows_sys::Win32::System::SystemServices::LANG_JAPANESE;
    assert_eq!(ime_mode_label(LANG_JAPANESE as u16, |_| None), None, "a timed-out query yields no label");
    let (target, layout) = (7, 0x0000_0411);
    assert!(update_language_label(&(target, layout, Some("あ".into()))));
    for _ in 1..LANG_MISS_LIMIT {
        assert!(!update_language_label(&(target, layout, None)));
        assert_eq!(LANG_LABEL.with_borrow(|s| s.clone()), "あ", "a transient miss keeps the last mode");
    }
    assert!(update_language_label(&(target, layout, None)));
    assert_eq!(LANG_LABEL.with_borrow(|s| s.clone()), "—", "repeated misses expire it instead of showing JPN");
}

#[test]
fn language_label_expires_after_repeated_misses() {
    assert!(update_language_label(&(7, 42, Some("中".into()))));
    for _ in 1..LANG_MISS_LIMIT {
        assert!(!update_language_label(&(7, 42, None)), "a few misses keep the old label");
        assert_eq!(LANG_LABEL.with_borrow(|shown| shown.clone()), "中");
    }
    assert!(update_language_label(&(7, 42, None)), "the last miss expires it");
    assert_eq!(LANG_LABEL.with_borrow(|shown| shown.clone()), "—");
    assert!(update_language_label(&(7, 42, Some("英".into()))), "the next good query restores a label");
    assert_eq!(LANG_LABEL.with_borrow(|shown| shown.clone()), "英");
}

#[test]
fn language_label_keeps_only_its_source_on_timeout() {
    assert!(update_language_label(&(1, 42, Some("中".into()))));
    assert_eq!(LANG_SOURCE.get(), Some((1, 42)));
    assert!(!update_language_label(&(1, 42, None)));
    assert_eq!(LANG_LABEL.with_borrow(|shown| shown.clone()), "中");
    assert!(update_language_label(&(2, 42, None)));
    assert_eq!(LANG_LABEL.with_borrow(|shown| shown.clone()), "—");
    assert_eq!(LANG_SOURCE.get(), None);
    assert!(!update_language_label(&(2, 42, None)));
    assert!(update_language_label(&(1, 43, Some("英".into()))));
    assert!(update_language_label(&(1, 42, None)));
    assert_eq!(LANG_LABEL.with_borrow(|shown| shown.clone()), "—");
}

#[test]
fn win_space_is_left_to_explorer_for_services_choices_cannot_split() {
    let services = |lang: u16| match lang { 0x411 => 2, 0x804 => 2, _ => 0 };
    assert!(splits_services(&[0x409, 0x411], |lang| if lang == 0x411 { 1 } else { 0 }), "plain keyboards and one Japanese IME");
    assert!(splits_services(&[0x409, 0x804], services), "two Chinese IMEs share a layout: the bar switches them");
    assert!(!splits_services(&[0x409, 0x411], services), "two Japanese IMEs: Explorer's switcher");
    assert!(splits_services(&[], services));
}

#[test]
fn win_space_is_left_to_other_programs_with_one_input_method() {
    for (system, own_front, own_switch) in [(false, false, false), (false, true, true), (true, true, false), (true, false, true)] {
        assert!(!takes_win_space(false, system, own_front, own_switch), "nothing to switch to: PowerToys may use the key");
        assert!(takes_win_space(true, system, own_front, own_switch), "two input methods: the bar switches");
    }
    assert!(!takes_win_space(true, true, false, false), "Explorer's own switcher does it");
}

#[test]
fn a_layout_retry_is_cancelled_when_the_editor_changed() {
    use LangRetry::*;
    assert_eq!(lang_retry(10, 20, 5, 5), Done, "the layout changed: nothing to retry");
    assert_eq!(lang_retry(10, 10, 5, 9), Cancel, "another window is in front: do not retry into it");
    assert_eq!(lang_retry(10, 10, 5, 5), Retry, "same window, same layout: retry");
}

#[test]
fn the_top_window_is_asked_at_once_only_without_a_system_switcher() {
    assert_eq!(worker::top_asked_too(5, 9, false), Some(9));
    assert_eq!(worker::top_asked_too(9, 9, false), None, "it has the focus itself: asked already");
    assert_eq!(worker::top_asked_too(5, 9, true), None);
}

#[test]
fn the_open_picker_marks_the_input_method_switched_to() {
    let rows = ["pinyin", "us"];
    assert_eq!(row_to_mark(&rows, &"pinyin", &"us"), Some(1));
    assert_eq!(row_to_mark(&rows, &"us", &"pinyin"), Some(0));
    assert_eq!(row_to_mark(&rows, &"us", &"us"), None, "nothing was switched: the mark stays");
    assert_eq!(row_to_mark(&rows, &"us", &"french"), None, "added after the menu opened: it has no row");
}

#[test]
fn flyout_chord_fallback_runs_only_when_same_flyout_stays_on_unchanged_layout() {
    assert!(should_run_flyout_chord_fallback(100, 100, 0x0409, 0x0409, true));
    assert!(!should_run_flyout_chord_fallback(100, 100, 0x0409, 0x0419, true), "Windows already switched: avoid double-switch");
    assert!(!should_run_flyout_chord_fallback(100, 0, 0x0409, 0x0409, true), "flyout closed before timer fired");
    assert!(!should_run_flyout_chord_fallback(100, 200, 0x0409, 0x0409, true), "another flyout replaced it");
    assert!(!should_run_flyout_chord_fallback(100, 100, 0, 0, true), "missing baseline HKL");
    assert!(!should_run_flyout_chord_fallback(100, 100, 0x0409, 0x0409, false), "only one input method installed");
}
