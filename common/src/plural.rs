//! Shared CLDR-aligned plural category selection for all WinRust UI languages (ADR-0002).
use crate::Lang;

/// Plural category selected for a non-negative integer count in a given UI language.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PluralForm {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

/// Text variants for `pick`. Omitted optional forms fall back to `other`.
#[derive(Clone, Copy, Debug)]
pub struct PluralForms<'a> {
    pub zero: Option<&'a str>,
    pub one: Option<&'a str>,
    pub two: Option<&'a str>,
    pub few: Option<&'a str>,
    pub many: Option<&'a str>,
    pub other: &'a str,
}

/// Returns the plural category of `n` in `lang`.
pub const fn category(lang: Lang, n: u64) -> PluralForm {
    match lang {
        Lang::Ja | Lang::Zh | Lang::ZhTw | Lang::Ko | Lang::Tr => PluralForm::Other,
        Lang::Fr => {
            if n <= 1 {
                PluralForm::One
            } else {
                PluralForm::Other
            }
        }
        Lang::En | Lang::De | Lang::Es | Lang::Pt | Lang::It => {
            if n == 1 {
                PluralForm::One
            } else {
                PluralForm::Other
            }
        }
        Lang::Ru | Lang::Uk => {
            let m10 = n % 10;
            let m100 = n % 100;
            if m10 == 1 && m100 != 11 {
                PluralForm::One
            } else if matches!(m10, 2..=4) && !matches!(m100, 12..=14) {
                PluralForm::Few
            } else {
                PluralForm::Many
            }
        }
        Lang::Pl => {
            let m10 = n % 10;
            let m100 = n % 100;
            if n == 1 {
                PluralForm::One
            } else if matches!(m10, 2..=4) && !matches!(m100, 12..=14) {
                PluralForm::Few
            } else {
                PluralForm::Many
            }
        }
        Lang::Cs => match n {
            1 => PluralForm::One,
            2..=4 => PluralForm::Few,
            _ => PluralForm::Many,
        },
        Lang::Ar => match (n, n % 100) {
            (0, _) => PluralForm::Zero,
            (1, _) => PluralForm::One,
            (2, _) => PluralForm::Two,
            (_, 3..=10) => PluralForm::Few,
            (_, 11..=99) => PluralForm::Many,
            _ => PluralForm::Other,
        },
    }
}

/// Picks the best matching text variant from `forms` for `n` in `lang`.
pub const fn pick<'a>(lang: Lang, n: u64, forms: PluralForms<'a>) -> &'a str {
    let picked = match category(lang, n) {
        PluralForm::Zero => forms.zero,
        PluralForm::One => forms.one,
        PluralForm::Two => forms.two,
        PluralForm::Few => forms.few,
        PluralForm::Many => forms.many,
        PluralForm::Other => None,
    };
    match picked {
        Some(text) => text,
        None => forms.other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_french_rules() {
        assert_eq!(category(Lang::En, 0), PluralForm::Other);
        assert_eq!(category(Lang::En, 1), PluralForm::One);
        assert_eq!(category(Lang::En, 2), PluralForm::Other);
        assert_eq!(category(Lang::It, 0), PluralForm::Other);
        assert_eq!(category(Lang::It, 1), PluralForm::One);
        assert_eq!(category(Lang::It, 2), PluralForm::Other);
        assert_eq!(category(Lang::Fr, 0), PluralForm::One);
        assert_eq!(category(Lang::Fr, 1), PluralForm::One);
        assert_eq!(category(Lang::Fr, 2), PluralForm::Other);
    }

    #[test]
    fn east_slavic_polish_and_czech_rules() {
        for lang in [Lang::Ru, Lang::Uk] {
            assert_eq!(category(lang, 1), PluralForm::One);
            assert_eq!(category(lang, 21), PluralForm::One);
            assert_eq!(category(lang, 2), PluralForm::Few);
            assert_eq!(category(lang, 24), PluralForm::Few);
            assert_eq!(category(lang, 11), PluralForm::Many);
            assert_eq!(category(lang, 12), PluralForm::Many);
            assert_eq!(category(lang, 0), PluralForm::Many);
        }
        assert_eq!(category(Lang::Pl, 1), PluralForm::One);
        assert_eq!(category(Lang::Pl, 21), PluralForm::Many);
        assert_eq!(category(Lang::Pl, 22), PluralForm::Few);
        assert_eq!(category(Lang::Cs, 1), PluralForm::One);
        assert_eq!(category(Lang::Cs, 3), PluralForm::Few);
        assert_eq!(category(Lang::Cs, 5), PluralForm::Many);
    }

    #[test]
    fn arabic_and_cjk_rules() {
        assert_eq!(category(Lang::Ar, 0), PluralForm::Zero);
        assert_eq!(category(Lang::Ar, 1), PluralForm::One);
        assert_eq!(category(Lang::Ar, 2), PluralForm::Two);
        assert_eq!(category(Lang::Ar, 5), PluralForm::Few);
        assert_eq!(category(Lang::Ar, 15), PluralForm::Many);
        assert_eq!(category(Lang::Ar, 100), PluralForm::Other);
        for lang in [Lang::Ja, Lang::Zh, Lang::ZhTw, Lang::Ko, Lang::Tr] {
            assert_eq!(category(lang, 0), PluralForm::Other);
            assert_eq!(category(lang, 1), PluralForm::Other);
            assert_eq!(category(lang, 5), PluralForm::Other);
        }
    }

    #[test]
    fn pick_falls_back_to_other() {
        let forms = PluralForms {
            zero: None,
            one: Some("file"),
            two: None,
            few: Some("files-few"),
            many: None,
            other: "files",
        };
        assert_eq!(pick(Lang::En, 1, forms), "file");
        assert_eq!(pick(Lang::En, 3, forms), "files");
        assert_eq!(pick(Lang::Ru, 3, forms), "files-few");
        assert_eq!(pick(Lang::Ru, 5, forms), "files");
    }
}
