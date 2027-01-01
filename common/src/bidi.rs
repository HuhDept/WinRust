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
        !stem.is_empty() && !stem.ends_with(char::is_whitespace) && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
            && ext.chars().any(|c| c.is_ascii_alphabetic())
    })
}

fn embed(s: &str) -> Cow<'_, str> {
    let arabic = |c| matches!(c, '\u{600}'..='\u{6FF}' | '\u{750}'..='\u{77F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}');
    if !s.chars().any(arabic) || is_file(s) {
        return Cow::Borrowed(s);
    }
    // an embedding ends with its paragraph, so each line has its own
    Cow::Owned(s.split('\n').map(|line| format!("{EMBED_RTL}{}{POP}", keep_drive_colons(line))).collect::<Vec<_>>().join("\n"))
}

/// A drive letter's colon would move to the other side of the letter at the end of a right-to-left run: a left-to-right
/// mark after it holds the two together.
fn keep_drive_colons(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    for (i, &ch) in c.iter().enumerate() {
        out.push(ch);
        let drive = ch == ':' && i > 0 && c[i - 1].is_ascii_alphabetic() && (i < 2 || !c[i - 2].is_alphanumeric());
        // "C: 334 GB" is already in order: the digits keep the colon on the letter's side
        if drive && !c[i + 1..].iter().find(|c| !c.is_whitespace()).is_some_and(char::is_ascii_alphanumeric) {
            out.push('\u{200E}');
        }
    }
    out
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
    fn a_drive_letter_keeps_its_colon() {
        assert_eq!(embed("محرك الأقراص C:"), "\u{202B}محرك الأقراص C:\u{200E}\u{202C}");
        assert_eq!(embed("القرص (D:) ممتلئ"), "\u{202B}القرص (D:\u{200E}) ممتلئ\u{202C}");
        // a colon that ends an Arabic clause or follows a word stays in the sentence
        for s in ["الإصدار:", "عنوان IP:"] {
            assert_eq!(embed(s), format!("\u{202B}{s}\u{202C}"));
        }
    }

    #[test]
    fn a_sentence_that_ends_with_an_extension_is_not_a_file_name() {
        let s = "أدخل امتدادًا صالحًا، على سبيل المثال .md";
        assert_eq!(embed(s), format!("\u{202B}{s}\u{202C}"));
    }

    #[test]
    fn latin_text_paths_and_file_names_stay_as_they_are() {
        for s in ["", "Windows 11", "12:30", r"C:\Users\مجلد", "ملاحظات.txt", "تقرير 2026.docx"] {
            assert!(matches!(embed(s), Cow::Borrowed(b) if b == s), "{s}");
        }
    }
}
