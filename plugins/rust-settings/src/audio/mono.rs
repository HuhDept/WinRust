//! Per-user Windows mono audio toggle (`HKCU\Software\Microsoft\Multimedia\Audio\AccessibilityMonoMixState`).
//! Writing this DWORD does not restart `audiosrv`; Windows may apply it on sign-out, audio service restart,
//! or immediately when changed through `ms-settings:easeofaccess-audio`.

use crate::{Cmd, Op, Row, sys};
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

pub const REG_KEY: &str = r"Software\Microsoft\Multimedia\Audio";
pub const REG_VALUE: &str = "AccessibilityMonoMixState";
pub const NATIVE_URI: &str = "ms-settings:easeofaccess-audio";

/// Interprets `AccessibilityMonoMixState` (missing or `0` = off, non-zero = on).
pub fn decode_state(raw: Option<u32>) -> bool {
    raw.is_some_and(|v| v != 0)
}

/// Encodes mono audio state as the `REG_DWORD` value Windows stores (`0` = off, `1` = on).
pub fn encode_state(on: bool) -> u32 {
    u32::from(on)
}

/// Flips the state decoded from `raw` and returns `(next_bool, next_dword)`.
pub fn toggled_value(raw: Option<u32>) -> (bool, u32) {
    let next = !decode_state(raw);
    (next, encode_state(next))
}

/// Pure toggle helper for unit tests: reads the current value, flips it, and writes the encoded DWORD.
pub fn apply_toggle_with(
    read: impl FnOnce() -> Option<u32>,
    write: impl FnOnce(u32) -> bool,
) -> Result<bool, ()> {
    let (next, dword) = toggled_value(read());
    if write(dword) { Ok(next) } else { Err(()) }
}

/// Reads the saved mono audio state from HKCU (missing or non-DWORD values default to off).
pub fn is_on() -> Option<bool> {
    Some(decode_state(sys::dword(HKEY_CURRENT_USER, REG_KEY, REG_VALUE)))
}

/// Pure toggle-and-message helper for unit tests so write failures cannot report success.
pub fn toggle_with(
    read: impl FnOnce() -> Option<u32>,
    write: impl FnOnce(u32) -> bool,
) -> &'static str {
    match apply_toggle_with(read, write) {
        Ok(_) => tr!("rust_settings.mono_audio_saved"),
        Err(()) => tr!("rust_settings.could_not_change_mono_audio"),
    }
}

/// Toggles the saved HKCU value and returns an honest bottom-bar status message.
/// `RegSetKeyValueW` creates missing subkeys and overwrites non-DWORD values with `REG_DWORD`.
/// Never restarts or stops `audiosrv`.
pub fn toggle() -> &'static str {
    toggle_with(
        || sys::dword(HKEY_CURRENT_USER, REG_KEY, REG_VALUE),
        |v| sys::set_hkcu_dword(REG_KEY, REG_VALUE, v),
    )
}

/// Rows added under Sound -> Output: the registry toggle (with live-apply caveat) and a direct link
/// to Windows Accessibility audio settings for immediate application.
pub fn rows() -> Vec<Row> {
    vec![
        Row::Hint(
            Box::new(Row::Switch(tr!("rust_settings.mono_audio").into(), is_on, Op::MonoAudio)),
            tr!("rust_settings.mono_audio_hint").into(),
        ),
        Row::Hint(
            Box::new(Row::Item(tr!("rust_settings.windows_mono_audio_settings").into(), String::new(), Cmd::NativeSettings(NATIVE_URI))),
            tr!("rust_settings.windows_mono_audio_settings_hint").into(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_and_encode_handle_missing_zero_and_nonzero_values() {
        assert!(!decode_state(None));
        assert!(!decode_state(Some(0)));
        assert!(decode_state(Some(1)));
        assert!(decode_state(Some(2)));
        assert!(decode_state(Some(u32::MAX)));
        assert_eq!(encode_state(false), 0);
        assert_eq!(encode_state(true), 1);
    }

    #[test]
    fn toggled_value_flips_cleanly_to_canonical_dwords() {
        assert_eq!(toggled_value(None), (true, 1));
        assert_eq!(toggled_value(Some(0)), (true, 1));
        assert_eq!(toggled_value(Some(1)), (false, 0));
        assert_eq!(toggled_value(Some(7)), (false, 0));
        assert_eq!(toggled_value(Some(u32::MAX)), (false, 0));
    }

    #[test]
    fn apply_toggle_with_reports_next_state_and_write_failures() {
        let mut written = None;
        assert_eq!(apply_toggle_with(|| None, |v| { written = Some(v); true }), Ok(true));
        assert_eq!(written, Some(1));

        written = None;
        assert_eq!(apply_toggle_with(|| Some(1), |v| { written = Some(v); true }), Ok(false));
        assert_eq!(written, Some(0));

        written = None;
        assert_eq!(apply_toggle_with(|| Some(0), |v| { written = Some(v); false }), Err(()));
        assert_eq!(written, Some(1));
    }

    #[test]
    fn toggle_with_returns_accurate_status_toast_on_success_and_failure() {
        assert_eq!(toggle_with(|| None, |_| true), tr!("rust_settings.mono_audio_saved"));
        assert_eq!(toggle_with(|| Some(1), |_| true), tr!("rust_settings.mono_audio_saved"));
        assert_eq!(toggle_with(|| Some(0), |_| false), tr!("rust_settings.could_not_change_mono_audio"));
        assert_ne!(tr!("rust_settings.mono_audio_saved"), tr!("rust_settings.could_not_change_mono_audio"));
    }

    #[test]
    fn mono_rows_are_searchable_and_navigable_in_russian_and_english() {
        use crate::{PAGE_KEYS, Page, find};

        let make_pages = |sound_title: &str, out_header: &str, items: Vec<Row>| -> Vec<Page> {
            let mut pages: Vec<Page> = (0..PAGE_KEYS.len()).map(|i| Page { title: format!("Page{i}"), rows: vec![] }).collect();
            pages[1].title = sound_title.into();
            pages[1].rows.push(Row::Header(out_header.into()));
            pages[1].rows.extend(items);
            pages
        };

        // Real `rows()` (cfg!(test) uses Russian locale).
        let ru_pages = make_pages(tr!("rust_settings.sound"), tr!("rust_settings.output"), rows());
        for q in ["моно", "монозвук", "аудио"] {
            let hits = find::hits_with(&ru_pages, q, |i| i == 1);
            assert!(
                hits.iter().any(|h| h.page == 1 && h.name == tr!("rust_settings.mono_audio")),
                "query {q:?} missed mono audio row: {hits:?}"
            );
            assert_eq!(find::place(&ru_pages[1].rows, tr!("rust_settings.output"), tr!("rust_settings.mono_audio")), Some(1));
        }
        let acc_hits = find::hits_with(&ru_pages, "специальных", |i| i == 1);
        assert!(
            acc_hits.iter().any(|h| h.page == 1 && h.name == tr!("rust_settings.windows_mono_audio_settings")),
            "accessibility query missed native link row: {acc_hits:?}"
        );
        assert_eq!(find::place(&ru_pages[1].rows, tr!("rust_settings.output"), tr!("rust_settings.windows_mono_audio_settings")), Some(2));

        // English fixture verifying the exact en.toml wording is searchable too.
        let en_pages = make_pages("Sound", "Output", vec![
            Row::Hint(
                Box::new(Row::Info("Mono audio".into(), String::new())),
                "Combines left and right channels; may need sign-out or Windows Audio restart".into(),
            ),
            Row::Hint(
                Box::new(Row::Info("Windows mono audio settings…".into(), String::new())),
                "Opens Windows Accessibility audio page to apply mono audio live".into(),
            ),
        ]);
        for (q, want, idx) in [
            ("mono", "Mono audio", 1),
            ("audio", "Mono audio", 1),
            ("accessibility", "Windows mono audio settings…", 2),
        ] {
            let hits = find::hits_with(&en_pages, q, |i| i == 1);
            assert!(hits.iter().any(|h| h.page == 1 && h.name == want), "EN query {q:?} missed {want:?}: {hits:?}");
            assert_eq!(find::place(&en_pages[1].rows, "Output", want), Some(idx));
        }
    }

    #[test]
    fn mono_hint_texts_fit_default_window_at_100_and_150_dpi() {
        use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject};
        // Default window width 1010 logical px (~994 client width -> col 682 -> inner 646; switch lr 588, item lr 618).
        let (sw_logical, it_logical) = (588, 618);
        let texts = [
            (tr!("rust_settings.mono_audio_hint"), sw_logical, "ru mono_audio_hint"),
            (tr!("rust_settings.windows_mono_audio_settings_hint"), it_logical, "ru windows_mono_audio_settings_hint"),
            ("Combines left and right channels; may need sign-out or Windows Audio restart", sw_logical, "en mono_audio_hint"),
            ("Opens Windows Accessibility audio page to apply mono audio live", it_logical, "en windows_mono_audio_settings_hint"),
        ];
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            for dpi in [96, 144] {
                let px = (12.0 * dpi as f32 / 96.0).round() as i32;
                let font = CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, crate::sys::wide("Segoe UI").as_ptr()) as isize;
                for (text, logical_avail, name) in texts {
                    let avail = logical_avail * dpi / 96;
                    let w = crate::draw::text_width(dc, font, text);
                    assert!(w <= avail, "{name} clipped at dpi={dpi}: {w}px > {avail}px ({text:?})");
                }
                DeleteObject(font as _);
            }
            DeleteDC(dc);
        }
    }

    #[test]
    fn rows_include_mono_toggle_caveat_and_native_accessibility_link() {
        let items = rows();
        assert_eq!(items.len(), 2);
        assert!(matches!(
            &items[0],
            Row::Hint(inner, hint)
                if !hint.is_empty()
                    && matches!(inner.as_ref(), Row::Switch(label, _, Op::MonoAudio) if !label.is_empty())
        ));
        assert!(matches!(
            &items[1],
            Row::Hint(inner, hint)
                if !hint.is_empty()
                    && matches!(inner.as_ref(), Row::Item(label, val, Cmd::NativeSettings(NATIVE_URI)) if !label.is_empty() && val.is_empty())
        ));
    }
}
