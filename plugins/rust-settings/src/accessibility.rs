//! Windows accessibility preferences. Read on demand, never change a preference on page load.
use super::*;
use windows_sys::Win32::UI::Accessibility::{STICKYKEYS, SKF_STICKYKEYSON, FILTERKEYS, TOGGLEKEYS};

pub(crate) fn title() -> &'static str {
    tr!("rust_settings.accessibility")
}

pub(crate) fn rows() -> Vec<Row> {
    let link = |name: &str, uri| Row::Item(name.into(), String::new(), Cmd::NativeSettings(uri));
    vec![
        Row::Header(tr!("rust_settings.vision").into()),
        Row::Switch(tr!("rust_settings.animation_effects_ui").into(), || read(OptionKey::Motion), Op::Access(OptionKey::Motion)),
        link(tr!("rust_settings.text_size"), "ms-settings:easeofaccess-display"),
        link(tr!("rust_settings.contrast_themes"), "ms-settings:easeofaccess-highcontrast"),
        link(tr!("rust_settings.color_filters"), "ms-settings:easeofaccess-colorfilter"),
        link(tr!("rust_settings.magnifier"), "ms-settings:easeofaccess-magnifier"),
        link(tr!("rust_settings.narrator"), "ms-settings:easeofaccess-narrator"),
        link(tr!("rust_settings.mouse_pointer_and_touch"), "ms-settings:easeofaccess-mousepointer"),
        link(tr!("rust_settings.text_cursor"), "ms-settings:easeofaccess-cursor"),
        Row::Header(tr!("rust_settings.hearing").into()),
        link(tr!("rust_settings.mono_audio_and_visual_alerts"), "ms-settings:easeofaccess-audio"),
        link(tr!("rust_settings.captions_ui"), "ms-settings:easeofaccess-closedcaptioning"),
        Row::Header(tr!("rust_settings.keyboard_and_input").into()),
        rows::hinted(Row::Switch(tr!("rust_settings.sticky_keys").into(), || read(OptionKey::Sticky), Op::Access(OptionKey::Sticky)),
            tr!("rust_settings.press_shortcut_keys_one_at_a")),
        rows::hinted(Row::Switch(tr!("rust_settings.filter_keys").into(), || read(OptionKey::Filter), Op::Access(OptionKey::Filter)),
            tr!("rust_settings.ignore_brief_or_repeated_keystrokes")),
        rows::hinted(Row::Switch(tr!("rust_settings.toggle_keys").into(), || read(OptionKey::Tones), Op::Access(OptionKey::Tones)),
            tr!("rust_settings.play_a_sound_for_caps_lock")),
        link(tr!("rust_settings.keyboard_options_and_on_screen_keyboard"), "ms-settings:easeofaccess-keyboard"),
        link(tr!("rust_settings.mouse_keys"), "ms-settings:easeofaccess-mouse"),
        link(tr!("rust_settings.speech_recognition"), "ms-settings:easeofaccess-speechrecognition"),
        link(tr!("rust_settings.eye_control"), "ms-settings:easeofaccess-eyecontrol"),
    ]
}

#[derive(Clone, Copy)]
pub(crate) enum OptionKey { Motion, Sticky, Filter, Tones }

fn read(key: OptionKey) -> Option<bool> { preference(key, false).ok() }

pub(crate) fn toggle(key: OptionKey) {
    if let Err(e) = preference(key, true) { note(e.to_string()); }
    stale();
}

fn preference(key: OptionKey, change: bool) -> std::io::Result<bool> {
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    macro_rules! keys {
        ($ty:ident, $get:ident, $set:ident, $mask:ident) => {{
            let size = size_of::<$ty>() as u32;
            let mut v = $ty { cbSize: size, ..Default::default() };
            if SystemParametersInfoW($get, size, (&raw mut v).cast(), 0) == 0 { return Err(std::io::Error::last_os_error()); }
            if change {
                // Preserve the user's shortcuts, feedback and repeat timings.
                v.dwFlags ^= $mask;
                if SystemParametersInfoW($set, size, (&raw mut v).cast(), flags) == 0 { return Err(std::io::Error::last_os_error()); }
            }
            Ok(v.dwFlags & $mask != 0)
        }};
    }
    unsafe {
        match key {
            OptionKey::Sticky => keys!(STICKYKEYS, SPI_GETSTICKYKEYS, SPI_SETSTICKYKEYS, SKF_STICKYKEYSON),
            OptionKey::Filter => keys!(FILTERKEYS, SPI_GETFILTERKEYS, SPI_SETFILTERKEYS, FKF_FILTERKEYSON),
            OptionKey::Tones => keys!(TOGGLEKEYS, SPI_GETTOGGLEKEYS, SPI_SETTOGGLEKEYS, TKF_TOGGLEKEYSON),
            OptionKey::Motion => {
                let mut on = 0i32;
                if SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) == 0 { return Err(std::io::Error::last_os_error()); }
                if change && SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION, 0, usize::from(on == 0) as _, flags) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok((on != 0) ^ change)
            }
        }
    }
}

pub(crate) use winrust_common::ui::{text_scale, refresh_accessibility as refresh};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accessibility_switch_reads_an_existing_windows_preference() {
        for key in [OptionKey::Motion, OptionKey::Sticky, OptionKey::Filter, OptionKey::Tones] {
            preference(key, false).expect("read Windows accessibility preference");
        }
    }

    #[test]
    fn accessibility_routes_before_display_keyboard_and_color() {
        let mut switches = 0;
        for row in rows() {
            let row = if let Row::Hint(inner, _) = row { *inner } else { row };
            match row {
                Row::Switch(_, _, Op::Access(_)) => switches += 1,
                Row::Item(_, _, Cmd::NativeSettings(uri)) => assert_eq!(page_for_with(uri, false), ACCESS_PAGE),
                Row::Header(_) => {}
                _ => panic!("unexpected accessibility row"),
            }
        }
        assert_eq!(switches, 4);
    }
}
