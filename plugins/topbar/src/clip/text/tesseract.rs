//! Tesseract, when the user has it installed, for the languages Windows' own engine cannot read: it has none for
//! Ukrainian, among others. Its program does the work: the picture goes in and the text comes out through pipes.
use super::{Rect, Word, even};
use std::{io::Write, os::windows::process::CommandExt, path::PathBuf, process::{Command, Stdio}};
use windows::{Globalization::Language, Media::Ocr::OcrEngine, core::HSTRING};

fn folder() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Tesseract-OCR"); // only administrators write there
    dir.join("tesseract.exe").is_file().then_some(dir)
}

/// Tesseract's name for the language of `tag` ("uk" and "uk-UA": "ukr").
fn code(tag: &str) -> Option<String> {
    let mut b = [0u16; 16];
    let n = unsafe { crate::GetLocaleInfoEx(crate::wide(tag).as_ptr(), 0x67, b.as_mut_ptr(), 16) }; // LOCALE_SISO639LANGNAME2
    let code = String::from_utf16_lossy(&b[..n.max(1) as usize - 1]);
    (code.len() == 3).then_some(code)
}

/// The languages to read with, `ukr+eng`: those of the user that Tesseract has, and English. None: Windows reads all of
/// the user's languages itself, or Tesseract has none of the others either.
fn languages(tags: &[String], windows: impl Fn(&str) -> bool, tesseract: impl Fn(&str) -> bool) -> Option<String> {
    let known: Vec<(String, bool)> = tags.iter().filter_map(|t| Some((code(t)?, windows(t)))).filter(|(c, _)| tesseract(c)).collect();
    if known.iter().all(|(_, windows)| *windows) {
        return None;
    }
    let mut list: Vec<String> = Vec::new();
    for c in known.into_iter().map(|(c, _)| c).chain(tesseract("eng").then(|| "eng".to_string())) {
        if !list.contains(&c) { list.push(c); }
    }
    Some(list.join("+"))
}

/// How many times larger the picture is given to it.
fn enlarged(w: usize, h: usize) -> usize {
    match w * h { 0..=1_500_000 => 3, 1_500_001..=4_000_000 => 2, _ => 1 }
}

/// `bgra` as a grey picture (PGM), dark text on light, enlarged: letters on a screen are too small for the engine.
fn picture(w: usize, h: usize, bgra: &[u8]) -> Vec<u8> {
    let mut grey: Vec<u8> = bgra.chunks_exact(4).map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
    if grey.iter().map(|&g| g as u64).sum::<u64>() < 110 * grey.len() as u64 {
        for g in &mut grey { *g = 255 - *g; }
    }
    let by = enlarged(w, h);
    let mut out = format!("P5\n{} {}\n255\n", w * by, h * by).into_bytes();
    out.reserve(w * h * by * by);
    // between the middles of the two nearest pixels, in units of 1 / (2 * by)
    let near = |i: usize, n: usize| {
        let at = (2 * i + 1).saturating_sub(by);
        let a = (at / (2 * by)).min(n - 1);
        (a, (a + 1).min(n - 1), (at % (2 * by)) as u32)
    };
    let full = 2 * by as u32;
    for y in 0..h * by {
        let (y0, y1, fy) = near(y, h);
        for x in 0..w * by {
            let (x0, x1, fx) = near(x, w);
            let row = |y: usize| grey[y * w + x0] as u32 * (full - fx) + grey[y * w + x1] as u32 * fx;
            out.push(((row(y0) * (full - fy) + row(y1) * fy) / (full * full)) as u8);
        }
    }
    out
}

/// The words of its table (TSV), `by` times smaller. A row: level, page, block, paragraph, line, word, left, top, width,
/// height, confidence, text; level 4 begins a line and 5 is a word.
fn words(table: &str, by: i32) -> Vec<Word> {
    let (mut words, mut line) = (Vec::new(), 0);
    for row in table.lines() {
        let f: Vec<&str> = row.split('\t').collect();
        if f[0] == "4" { line += 1; }
        let (Some(text), "5") = (f.get(11).map(|t| t.trim()).filter(|t| !t.is_empty()), f[0]) else { continue };
        let n: Vec<i32> = f[6..10].iter().filter_map(|v| v.parse().ok()).collect();
        let [left, top, w, h] = n[..] else { continue };
        words.push(Word { line, text: text.into(), at: Rect { left: left / by, top: top / by, right: (left + w + by - 1) / by, bottom: (top + h + by - 1) / by } });
    }
    for l in words.chunk_by_mut(|a: &Word, b: &Word| a.line == b.line) { even(l); }
    words
}

/// The words in the picture; None when Tesseract is not there, not needed or failed: Windows' engine reads then.
pub(super) fn read(w: i32, h: i32, bgra: &[u8]) -> Option<Vec<Word>> {
    let dir = folder()?;
    let tags = winrust_common::reg::get_multi(r"HKCU\Control Panel\International\User Profile", "Languages");
    let windows = |tag: &str| Language::CreateLanguage(&HSTRING::from(tag)).and_then(|l| OcrEngine::IsLanguageSupported(&l)).unwrap_or(false);
    let list = languages(&tags, windows, |c| dir.join("tessdata").join(format!("{c}.traineddata")).is_file())?;
    // a selection is one block of text; something as large as a window can have columns, so its layout is looked at
    let layout = if w as i64 * h as i64 > 1_500_000 { "3" } else { "6" };
    let mut child = Command::new(dir.join("tesseract.exe"))
        .args(["stdin", "stdout", "-l", &list, "--dpi", "300", "--psm", layout, "-c", "tessedit_create_tsv=1"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn().ok()?;
    let sent = child.stdin.take()?.write_all(&picture(w as usize, h as usize, bgra)); // the end of the pipe: it starts
    let out = child.wait_with_output().ok()?;
    (sent.is_ok() && out.status.success()).then(|| words(&String::from_utf8_lossy(&out.stdout), enlarged(w as usize, h as usize) as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tesseract_reads_only_what_windows_cannot() {
        let tags = ["uk".to_string(), "en-US".to_string()];
        let has = |c: &str| matches!(c, "ukr" | "eng");
        assert_eq!(languages(&tags, |t| t == "en-US", has).as_deref(), Some("ukr+eng"));
        assert_eq!(languages(&tags[..1], |_| false, has).as_deref(), Some("ukr+eng"), "English is on every screen");
        assert_eq!(languages(&tags, |_| true, has), None);
        assert_eq!(languages(&tags, |t| t == "en-US", |c| c == "eng"), None, "it has no Ukrainian either");
        assert_eq!(languages(&[], |_| false, has), None);
    }

    #[test]
    fn its_table_gives_words_in_lines() {
        let t = "level\tpage_num\n4\t1\t1\t1\t1\t0\t30\t30\t300\t33\t-1\t\n5\t1\t1\t1\t1\t1\t30\t33\t61\t30\t96.4\tЧи\n5\t1\t1\t1\t1\t2\t120\t30\t60\t30\t95\tможна\n\
                 5\t1\t1\t1\t1\t3\t190\t30\t6\t30\t95\t \n4\t1\t1\t1\t2\t0\t30\t90\t300\t30\t-1\t\n5\t1\t1\t1\t2\t1\t30\t90\t60\t30\t90\tтак";
        let got: Vec<_> = words(t, 3).into_iter().map(|w| (w.line, w.text, (w.at.left, w.at.top, w.at.right, w.at.bottom))).collect();
        assert_eq!(got, [(1, "Чи".into(), (10, 10, 31, 21)), (1, "можна".into(), (40, 10, 60, 21)), (2, "так".into(), (10, 30, 30, 40))]);
        assert!(words("", 3).is_empty());
    }

    #[test]
    fn the_picture_is_enlarged_with_dark_text_on_light() {
        let px = [[0u8; 4], [0; 4], [0; 4], [255; 4]].concat(); // mostly black: a dark theme
        let p = picture(2, 2, &px);
        assert!(p.starts_with(b"P5\n6 6\n255\n"));
        let body = &p[11..];
        assert_eq!((body.len(), body[0], body[35]), (36, 255, 0));
        assert_eq!(picture(1, 1, &[200; 4])[11..], [200; 9]);
    }
}
