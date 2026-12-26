//! An animated GIF plays in the preview while the pointer rests on it. The preview's worker makes the frames; between two of them it
//! waits for the next request, so another file is never kept waiting. A frame the window has no time for is left out.
use super::*;
use std::{ffi::c_void, io::Read, sync::atomic::AtomicBool};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use winrust_common::gif::Gif;

const MAX_FILE: u64 = 64 << 20;
const MAX_PIXELS: u64 = 1920 * 1080; // of a frame: a bigger one keeps its still picture, playing it costs too much for a small preview

/// A frame is on its way to the window.
pub(super) static SENT: AtomicBool = AtomicBool::new(false);

/// Plays the GIF `path` over its still picture for request `asked` of the list `to`, until something else is asked for.
pub(super) fn play(asked: usize, to: usize, path: &Path, slot: &Slot) {
    if !is_gif(path) || !winrust_common::motion::enabled() {
        return;
    }
    let Some(file) = read(path, || should_decode(asked, &LATEST)) else { return };
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        if let Some(gif) = Gif::open(file, MAX_PIXELS) {
            frames(gif, asked, to, slot);
        }
        if com { CoUninitialize(); }
    }
}

fn is_gif(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}

/// The whole file, a piece at a time: one on a slow network drive is given up as soon as it is not `wanted` any more.
fn read(path: &Path, wanted: impl Fn() -> bool) -> Option<Vec<u8>> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > MAX_FILE {
        return None;
    }
    let mut all = Vec::with_capacity(len as usize);
    while wanted() {
        if file.by_ref().take(256 << 10).read_to_end(&mut all).ok()? == 0 {
            return Some(all);
        }
        if all.len() as u64 > MAX_FILE {
            break;
        }
    }
    None
}

/// The size of the preview of a picture that is `w` x `h`: never bigger than the picture, like the shell's.
fn fit((w, h): (usize, usize)) -> (i32, i32) {
    let most = w.max(h).max(SIZE as usize);
    ((w * SIZE as usize / most).max(1) as i32, (h * SIZE as usize / most).max(1) as i32)
}

unsafe fn frames(mut gif: Gif, asked: usize, to: usize, slot: &Slot) {
    let (from, size) = ((gif.size.0 as i32, gif.size.1 as i32), fit(gif.size));
    let mut due = Instant::now();
    SENT.store(false, Relaxed);
    while let Ok((px, stay)) = gif.step() {
        if !wait(asked, due, slot) {
            return;
        }
        due = Instant::now() + stay;
        if SENT.load(Relaxed) {
            continue;
        }
        let bmp = scaled(px, from, size);
        if bmp == 0 {
            return;
        }
        SENT.store(true, Relaxed);
        if PostMessageW(to as HWND, WM_IMAGE, asked, bmp) == 0 {
            DeleteObject(bmp as _);
            return; // the window is gone
        }
    }
}

/// Sleeps until `due`; false as soon as there is another request, or when this one is over.
fn wait(asked: usize, due: Instant, (lock, cvar): &Slot) -> bool {
    let Ok(mut slot) = lock.lock() else { return false };
    loop {
        if slot.is_some() || !should_decode(asked, &LATEST) {
            return false;
        }
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        let Ok((again, _)) = cvar.wait_timeout(slot, left) else { return false };
        slot = again;
    }
}

/// `px` (BGRA, from the top) as a bitmap of the size `to`; 0 when there is no memory for one.
unsafe fn scaled(px: &[u8], from: (i32, i32), to: (i32, i32)) -> isize {
    let info = |(w, h): (i32, i32)| {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        bi
    };
    let mut bits: *mut c_void = ptr::null_mut();
    let bmp = CreateDIBSection(ptr::null_mut(), &info(to), DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if bmp.is_null() {
        return 0;
    }
    let dc = CreateCompatibleDC(ptr::null_mut());
    let old = SelectObject(dc, bmp as _);
    SetStretchBltMode(dc, HALFTONE);
    StretchDIBits(dc, 0, 0, to.0, to.1, 0, 0, from.0, from.1, px.as_ptr() as _, &info(from), DIB_RGB_COLORS, SRCCOPY);
    SelectObject(dc, old);
    DeleteDC(dc);
    bmp as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_picture_is_made_smaller_and_a_small_one_stays() {
        assert_eq!(fit((480, 294)), (400, 245));
        assert_eq!(fit((360, 450)), (320, 400));
        assert_eq!(fit((240, 240)), (240, 240));
        assert_eq!(fit((9000, 2)), (400, 1));
    }

    #[test]
    fn a_frame_is_scaled_the_right_way_up() {
        let px = [[1u8, 2, 3, 255].repeat(4), [9u8, 8, 7, 255].repeat(4)].concat(); // 4 x 2, a colour a row
        unsafe {
            let bmp = scaled(&px, (4, 2), (8, 4));
            let mut d: DIBSECTION = std::mem::zeroed();
            GetObjectW(bmp as _, size_of::<DIBSECTION>() as i32, &mut d as *mut _ as _);
            assert_eq!((d.dsBm.bmWidth, d.dsBm.bmHeight), (8, 4));
            let out = std::slice::from_raw_parts(d.dsBm.bmBits as *const u8, 8 * 4 * 4);
            assert_eq!((&out[..3], &out[8 * 3 * 4..8 * 3 * 4 + 3]), (&[1u8, 2, 3][..], &[9u8, 8, 7][..])); // not upside down
            DeleteObject(bmp as _);
        }
    }

    #[test]
    fn another_request_ends_the_wait_at_once() {
        let now = LATEST.load(Relaxed);
        let far = Instant::now() + Duration::from_secs(60);
        assert!(!wait(now, far, &(Mutex::new(Some(PreviewJob { asked: now, list: 0, main: 0, era: 0, path: PathBuf::new() })), Condvar::new())));
        assert!(!wait(now.wrapping_add(1), far, &(Mutex::new(None), Condvar::new())));
        assert!(wait(now, Instant::now(), &(Mutex::new(None), Condvar::new())));
    }
}
