//! Compile-time locale catalogs generated from `locales/*.toml` (see ADR-0002).

include!(concat!(env!("OUT_DIR"), "/locales_gen.rs"));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lang;

    #[test]
    fn all_keys_have_non_empty_english_text() {
        assert!(!Key::ALL.is_empty());
        for &key in Key::ALL {
            assert!(!key.id().is_empty());
            assert!(!lookup(Lang::En, key).is_empty(), "empty English text for {}", key.id());
        }
    }

    #[test]
    fn lookup_returns_translations_per_language() {
        assert_eq!(lookup(Lang::En, Key::CommonCancel), "Cancel");
        assert_eq!(lookup(Lang::Ru, Key::CommonCancel), "Отмена");
        assert_eq!(lookup(Lang::Ja, Key::CommonCancel), "キャンセル");
        assert_eq!(lookup(Lang::De, Key::CommonCancel), "Abbrechen");
        assert_eq!(lookup(Lang::Ar, Key::CommonCancel), "إلغاء");
        assert_eq!(lookup(Lang::Pl, Key::CommonCancel), "Anuluj");
        assert_eq!(lookup(Lang::Id, Key::CommonCancel), "Batal");
        assert_eq!(lookup(Lang::Nl, Key::CommonCancel), "Annuleren");
        assert_eq!(lookup(Lang::It, Key::CommonCancel), "Annulla");
        assert_eq!(lookup(Lang::Ca, Key::CommonCancel), "Cancel·la");
    }

    #[test]
    fn tr_and_trf_run_in_russian_under_tests() {
        assert_eq!(crate::tr!("common.ok"), "ОК");
        assert_eq!(crate::tr!("common.settings"), "Параметры");
        assert_eq!(trf!("common.input_language", "EN"), "Язык ввода: EN");
    }
}
