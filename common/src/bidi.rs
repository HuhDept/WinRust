//! Arabic text in left-to-right layouts.
//!
//! Every program paints a paragraph that runs left to right, which puts the pieces of an Arabic sentence that holds
//! digits or Latin words in the wrong order. [`display`] is for the string handed to a drawing call, never for stored text.
use std::borrow::Cow;

const EMBED_RTL: char = '\u{202B}';
const POP: char = '\u{202C}';

/// `s` as it is to be painted in the current language.
pub fn display(s: &str) -> Cow<'_, str> {
    if crate::i18n::lang() == crate::i18n::Lang::Ar { embed(s) } else { Cow::Borrowed(s) }
}

/// A file name or a path is not a sentence: embedding would move its extension to the other end.
fn is_file(s: &str) -> bool {
    s.contains('\\') || s.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
            && ext.chars().any(|c| c.is_ascii_alphabetic())
    })
}

fn embed(s: &str) -> Cow<'_, str> {
    let arabic = |c| matches!(c, '\u{600}'..='\u{6FF}' | '\u{750}'..='\u{77F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}');
    if !s.chars().any(arabic) || is_file(s) {
        return Cow::Borrowed(s);
    }
    // an embedding ends with its paragraph, so each line has its own
    Cow::Owned(s.split('\n').map(|line| format!("{EMBED_RTL}{line}{POP}")).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_sentences_are_embedded_right_to_left() {
        assert_eq!(embed("إعدادات Windows"), "\u{202B}إعدادات Windows\u{202C}");
        assert_eq!(embed("C: 334 GB من 352 GB"), "\u{202B}C: 334 GB من 352 GB\u{202C}");
        assert_eq!(embed("الإصدار 1.5"), "\u{202B}الإصدار 1.5\u{202C}");
        assert_eq!(embed("سطر أول\nWindows سطر"), "\u{202B}سطر أول\u{202C}\n\u{202B}Windows سطر\u{202C}");
    }

    #[test]
    fn latin_text_paths_and_file_names_stay_as_they_are() {
        for s in ["", "Windows 11", "12:30", r"C:\Users\مجلد", "ملاحظات.txt", "تقرير 2026.docx"] {
            assert!(matches!(embed(s), Cow::Borrowed(b) if b == s), "{s}");
        }
    }
}
