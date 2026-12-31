//! OCR of the selected region in the Win+Shift+S overlay: Windows' own engine (`Windows.Media.Ocr`, the one Snipping
//! Tool uses). Runs on its own thread: the engine call waits, and the overlay closes at once.
use std::sync::Mutex;
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

/// How the last OCR went; `notice` says it above the taskbar.
enum Done {
    Copied,
    Empty,
    Unavailable,
    Failed(String),
}

static DONE: Mutex<Option<Done>> = Mutex::new(None);

/// The engine's lines as one block of text, trailing blanks trimmed; None when there is nothing to paste.
pub(crate) fn joined(lines: &[String]) -> Option<String> {
    let kept: Vec<&str> = lines.iter().map(|l| l.trim_end()).filter(|l| !l.trim().is_empty()).collect();
    (!kept.is_empty()).then(|| kept.join("\r\n"))
}

/// Starts OCR on `bgra` (top-down rows of `w × h` 32-bit pixels from `GetDIBits`). On its own thread: the text goes to
/// the clipboard and `bar` is told (`SNIP` 5) how it went.
pub(crate) fn start(bar: HWND, w: i32, h: i32, bgra: Vec<u8>) {
    let bar_raw = bar as isize; // an HWND is a raw pointer: it crosses the thread as a number
    crate::shared::spawn(move || {
        let bar = bar_raw as HWND;
        let done = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            run(bar, w, h, &bgra)
        };
        if let Ok(mut d) = DONE.lock() {
            *d = Some(done);
        }
        let _ = unsafe { PostMessageW(bar, crate::SNIP, 5, 0) };
    });
}

/// The OCR thread is done: the bar says above the taskbar how it went (the text is already on the clipboard).
pub(crate) unsafe fn notice(bar: HWND) {
    let Some(done) = DONE.lock().ok().and_then(|mut d| d.take()) else { return };
    let msg = match done {
        Done::Copied => tr!("topbar.text_copied").to_string(),
        Done::Empty => tr!("topbar.no_text_found").to_string(),
        Done::Unavailable => tr!("topbar.windows_text_recognition_is_not_availabl").to_string(),
        Done::Failed(e) => trf!("topbar.could_not_read_the_text", e = e),
    };
    crate::shot::forget_notice(); // the tip is no picture notice: a click on it opens nothing
    crate::shot::say(bar, msg);
}

unsafe fn run(bar: HWND, w: i32, h: i32, bgra: &[u8]) -> Done {
    let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() else {
        return Done::Unavailable; // no OCR language pack for any of the user's languages
    };
    match read(&engine, w, h, bgra) {
        Ok(Some(text)) => {
            if crate::hist::set_text(bar, &text) {
                Done::Copied
            } else {
                Done::Failed(tr!("topbar.could_not_copy_the_text").to_string())
            }
        }
        Ok(None) => Done::Empty,
        Err(e) => Done::Failed(e.to_string()),
    }
}

unsafe fn read(engine: &OcrEngine, w: i32, h: i32, bgra: &[u8]) -> windows::core::Result<Option<String>> {
    // Ignore: the alpha byte from GetDIBits is 0, and a premultiplied bitmap would read as black
    let bitmap = SoftwareBitmap::CreateWithAlpha(BitmapPixelFormat::Bgra8, w, h, BitmapAlphaMode::Ignore)?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(bgra)?;
    bitmap.CopyFromBuffer(&writer.DetachBuffer()?)?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let lines: Vec<String> = result.Lines()?.into_iter().filter_map(|l| l.Text().ok().map(|t| t.to_string())).collect();
    Ok(joined(&lines))
}

#[cfg(test)]
mod tests {
    #[test]
    fn joined_lines_trim_trailing_blanks_and_drop_empty_ones() {
        let lines = vec!["Hello  ".to_string(), "  ".to_string(), "world".to_string()];
        assert_eq!(super::joined(&lines).as_deref(), Some("Hello\r\nworld"));
        assert!(super::joined(&["   ".to_string()]).is_none());
        assert!(super::joined(&[]).is_none());
    }
}
