//! OCR of the selected region in the Win+Shift+S overlay: Windows' own engine (`Windows.Media.Ocr`, the one Snipping
//! Tool uses). Runs on its own thread: the engine call waits, and the overlay stays responsive or closes at once.
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

/// Posted to the overlay window when `start_overlay` finishes; `wParam` is the generation token.
pub(crate) const OCR_READY: u32 = WM_APP + 33;

/// Selection-local bounding box for a recognized OCR word (pixels of the cropped bitmap).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OcrRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

/// One recognized word with its bounding rectangle.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OcrWord {
    pub(crate) text: String,
    pub(crate) rect: OcrRect,
}

/// One recognized line with its full text and per-word bounding boxes.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OcrLine {
    pub(crate) text: String,
    pub(crate) words: Vec<OcrWord>,
}

/// Result of an overlay OCR run, held until the overlay consumes or discards it.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum OcrOutcome {
    Lines(Vec<OcrLine>),
    Empty,
    Unavailable,
    Failed(String),
}

struct Pending {
    token: u64,
    outcome: OcrOutcome,
}

/// How the last OCR went; `notice` says it above the taskbar.
enum Done {
    Copied,
    Empty,
    Unavailable,
    Failed(String),
}

static DONE: Mutex<Option<Done>> = Mutex::new(None);
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static GEN: AtomicU64 = AtomicU64::new(0);

/// The engine's lines as one block of text, trailing blanks trimmed; None when there is nothing to paste.
pub(crate) fn joined(lines: &[String]) -> Option<String> {
    let kept: Vec<&str> = lines.iter().map(|l| l.trim_end()).filter(|l| !l.trim().is_empty()).collect();
    (!kept.is_empty()).then(|| kept.join("\r\n"))
}

fn lines_text(lines: &[OcrLine]) -> Option<String> {
    let texts: Vec<String> = lines.iter().map(|l| l.text.clone()).collect();
    joined(&texts)
}

fn store_pending(token: u64, outcome: OcrOutcome) -> bool {
    let Ok(mut slot) = PENDING.lock() else { return false };
    if GEN.load(Ordering::Relaxed) != token {
        return false;
    }
    *slot = Some(Pending { token, outcome });
    true
}

fn clear_pending(token: u64) {
    if let Ok(mut slot) = PENDING.lock()
        && slot.as_ref().is_some_and(|p| p.token == token)
    {
        *slot = None;
    }
}

/// Cancels any in-flight overlay OCR run and drops a buffered result so closing the overlay discards stale output.
pub(crate) fn cancel_overlay() {
    GEN.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut slot) = PENDING.lock() {
        *slot = None;
    }
}

/// Takes the buffered overlay OCR result if it matches `token` and has not been superseded.
pub(crate) fn take_overlay(token: u64) -> Option<OcrOutcome> {
    let mut slot = PENDING.lock().ok()?;
    if GEN.load(Ordering::Relaxed) != token {
        return None;
    }
    let pending = slot.take()?;
    (pending.token == token).then_some(pending.outcome)
}

/// Starts OCR on `bgra` (top-down rows of `w × h` 32-bit pixels from `GetDIBits`) for the live overlay.
/// Returns a generation token posted back in `OCR_READY`'s `wParam`; call `cancel_overlay()` when closing.
pub(crate) fn start_overlay(overlay: HWND, w: i32, h: i32, bgra: Vec<u8>) -> u64 {
    let token = GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let overlay_raw = overlay as isize;
    crate::shared::spawn(move || {
        let outcome = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            recognize(w, h, &bgra)
        };
        if !store_pending(token, outcome) {
            return;
        }
        let posted = unsafe { PostMessageW(overlay_raw as HWND, OCR_READY, token as usize, 0) };
        if posted == 0 {
            clear_pending(token);
        }
    });
    token
}

/// Starts OCR on `bgra` (top-down rows of `w × h` 32-bit pixels from `GetDIBits`). On its own thread: the text goes to
/// the clipboard and `bar` is told (`SNIP` 5) how it went.
#[allow(dead_code)] // kept until OCR action bar copy replaces direct copy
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

fn post_done(bar: HWND, done: Done) {
    if let Ok(mut d) = DONE.lock() {
        *d = Some(done);
    }
    let _ = unsafe { PostMessageW(bar, crate::SNIP, 5, 0) };
}

/// Posts a `SNIP` 5 notice after copying text from the interactive OCR overlay.
pub(crate) fn post_copied(bar: HWND, ok: bool) {
    let done = if ok { Done::Copied } else { Done::Failed(tr!("topbar.could_not_copy_the_text").to_string()) };
    post_done(bar, done);
}

/// Reports an overlay OCR status (empty, unavailable, or failed) through the bar's `SNIP` 5 notice.
pub(crate) fn report(bar: HWND, outcome: OcrOutcome) {
    let done = match outcome {
        OcrOutcome::Empty => Done::Empty,
        OcrOutcome::Unavailable => Done::Unavailable,
        OcrOutcome::Failed(e) => Done::Failed(e),
        OcrOutcome::Lines(_) => return,
    };
    post_done(bar, done);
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

#[allow(dead_code)]
unsafe fn run(bar: HWND, w: i32, h: i32, bgra: &[u8]) -> Done {
    match recognize(w, h, bgra) {
        OcrOutcome::Lines(lines) => match lines_text(&lines) {
            Some(text) if crate::hist::set_text(bar, &text) => Done::Copied,
            Some(_) => Done::Failed(tr!("topbar.could_not_copy_the_text").to_string()),
            None => Done::Empty,
        },
        OcrOutcome::Empty => Done::Empty,
        OcrOutcome::Unavailable => Done::Unavailable,
        OcrOutcome::Failed(e) => Done::Failed(e),
    }
}

unsafe fn recognize(w: i32, h: i32, bgra: &[u8]) -> OcrOutcome {
    let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() else {
        return OcrOutcome::Unavailable; // no OCR language pack for any of the user's languages
    };
    match read(&engine, w, h, bgra) {
        Ok(lines) if lines_text(&lines).is_some() => OcrOutcome::Lines(lines),
        Ok(_) => OcrOutcome::Empty,
        Err(e) => OcrOutcome::Failed(e.to_string()),
    }
}

unsafe fn read(engine: &OcrEngine, w: i32, h: i32, bgra: &[u8]) -> windows::core::Result<Vec<OcrLine>> {
    // Ignore: the alpha byte from GetDIBits is 0, and a premultiplied bitmap would read as black
    let bitmap = SoftwareBitmap::CreateWithAlpha(BitmapPixelFormat::Bgra8, w, h, BitmapAlphaMode::Ignore)?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(bgra)?;
    bitmap.CopyFromBuffer(&writer.DetachBuffer()?)?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        let Ok(text) = line.Text() else { continue };
        let text = text.to_string();
        if text.trim().is_empty() {
            continue;
        }
        let words = line
            .Words()
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|w| {
                let text = w.Text().ok()?.to_string();
                let r = w.BoundingRect().ok()?;
                Some(OcrWord {
                    text,
                    rect: OcrRect { x: r.X, y: r.Y, w: r.Width, h: r.Height },
                })
            })
            .collect();
        lines.push(OcrLine { text, words });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joined_lines_trim_trailing_blanks_and_drop_empty_ones() {
        let lines = vec!["Hello  ".to_string(), "  ".to_string(), "world".to_string()];
        assert_eq!(joined(&lines).as_deref(), Some("Hello\r\nworld"));
        assert!(joined(&["   ".to_string()]).is_none());
        assert!(joined(&[]).is_none());
    }

    #[test]
    fn pending_slot_returns_matching_token_and_discards_stale() {
        let sample = OcrOutcome::Lines(vec![OcrLine {
            text: "Hi".to_string(),
            words: vec![OcrWord { text: "Hi".to_string(), rect: OcrRect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 } }],
        }]);
        cancel_overlay();
        let t1 = GEN.fetch_add(1, Ordering::Relaxed) + 1;
        assert!(store_pending(t1, sample.clone()));
        assert_eq!(take_overlay(t1), Some(sample.clone()));
        assert_eq!(take_overlay(t1), None);

        let t2 = GEN.fetch_add(1, Ordering::Relaxed) + 1;
        assert!(!store_pending(t1, sample.clone()));
        assert!(store_pending(t2, OcrOutcome::Empty));
        cancel_overlay();
        assert_eq!(take_overlay(t2), None);
        assert!(!store_pending(t2, sample));
    }
}
