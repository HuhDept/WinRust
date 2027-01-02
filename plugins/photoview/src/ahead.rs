//! The picture that is probably asked for next is decoded while the user looks at this one. Nothing waits for it: another
//! picture is decoded as if this did not exist.
use crate::{APP, decode, prefs, slides};
use std::{
    cell::{Cell, RefCell},
    os::windows::{fs::{MetadataExt, OpenOptionsExt}, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread::{JoinHandle, spawn},
};

/// 256 MB, kept next to the picture on screen: room for the 61 MP of a camera. Larger ones are decoded when they are asked for.
const MOST_PIXELS: u64 = 64_000_000;
/// OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS: only the user's own step may download a picture from the cloud.
const IN_CLOUD: u32 = 0x1000 | 0x40000 | 0x400000;

type Picture = (decode::Img, bool);
/// A replacement can have exactly the same size and write time as the old picture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    volume: u64,
    id: [u8; 16],
    size: u64,
    written: i64,
    changed: i64,
}
pub(crate) type Job = JoinHandle<Option<(Stamp, Picture)>>;
pub(crate) type Loaded = (u32, Option<Stamp>, Result<Picture, String>);

thread_local! {
    static SLOT: RefCell<Option<(PathBuf, [u8; 3], Job)>> = const { RefCell::new(None) }; // BGR: what lies under a transparent one
    static LAST: Cell<usize> = const { Cell::new(0) }; // the picture shown before this one
}
/// One at a time, also after its picture is no longer wanted: jumping around does not pile them up.
static BUSY: AtomicBool = AtomicBool::new(false);

pub(crate) fn stamp(path: &Path) -> Option<Stamp> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_BASIC_INFO, FILE_FLAG_OPEN_NO_RECALL, FILE_ID_INFO, FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx,
    };
    let file = std::fs::File::options().access_mode(0).custom_flags(FILE_FLAG_OPEN_NO_RECALL).open(path).ok()?;
    let m = file.metadata().ok()?;
    if !m.is_file() || m.file_attributes() & IN_CLOUD != 0 { return None; }
    let mut id = FILE_ID_INFO::default();
    let mut basic = FILE_BASIC_INFO::default();
    let h = file.as_raw_handle() as _;
    unsafe {
        if GetFileInformationByHandleEx(h, FileIdInfo, (&raw mut id).cast(), size_of::<FILE_ID_INFO>() as u32) == 0
            || GetFileInformationByHandleEx(h, FileBasicInfo, (&raw mut basic).cast(), size_of::<FILE_BASIC_INFO>() as u32) == 0
            || id.FileId.Identifier == [0; 16] { return None; }
    }
    Some(Stamp { volume: id.VolumeSerialNumber, id: id.FileId.Identifier, size: m.len(),
        written: basic.LastWriteTime, changed: basic.ChangeTime })
}

/// The picture after `idx` in the direction the user came from `last`; the one on the other side at the end of the folder.
fn next(last: usize, idx: usize, count: usize) -> Option<usize> {
    let (back, on) = (idx.checked_sub(1), Some(idx + 1).filter(|&i| i < count));
    if idx < last { back.or(on) } else { on.or(back) }
}

/// The current picture is on screen: its neighbour is next.
pub(crate) fn start() {
    let wanted = APP.with_borrow(|a| {
        let last = LAST.replace(a.idx);
        let i = if slides::on() { Some(slides::after(a.idx, a.files.len())) } else { next(last, a.idx, a.files.len()) };
        Some((a.files.get(i?)?.clone(), prefs::canvas_bgr(&a.prefs)))
    });
    SLOT.set(wanted.filter(|_| !BUSY.swap(true, Relaxed)).map(|(path, bg)| {
        let p = path.clone();
        (path, bg, spawn(move || {
            let done = decoded(&p, bg, MOST_PIXELS);
            BUSY.store(false, Relaxed);
            done
        }))
    }));
}

/// None also for a file that cannot be read: the user's own step tries again and says why.
fn decoded(path: &Path, bg: [u8; 3], most: u64) -> Option<(Stamp, Picture)> {
    let _com = decode::com_guard();
    std::fs::metadata(path).ok().filter(|m| m.file_attributes() & IN_CLOUD == 0)?;
    let seen = stamp(path)?;
    Some((seen, decode::decode_with_alpha(&path.to_string_lossy(), bg, most).ok()?))
}

/// The work done for `path` on the canvas colour `bg`, finished or not. Any other work is forgotten.
pub(crate) fn take(path: &Path, bg: [u8; 3]) -> Option<Job> {
    SLOT.take().filter(|(p, colour, _)| p == path && *colour == bg).map(|(.., job)| job)
}

/// Its picture, as soon as it is there, unless the file has changed since. Not for the window's thread: it waits.
pub(crate) fn picture(job: Option<Job>, path: &Path) -> (Option<Stamp>, Option<Picture>) {
    let cached = job.and_then(|j| j.join().ok().flatten());
    let current = stamp(path);
    (current, cached.filter(|(seen, _)| Some(*seen) == current).map(|(_, picture)| picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neighbour_in_the_direction_of_travel_is_next() {
        for (last, idx, want) in [(0, 0, Some(1)), (0, 1, Some(2)), (2, 1, Some(0)), (1, 1, Some(2)), (2, 3, Some(2)), (3, 0, Some(1))] {
            assert_eq!(next(last, idx, 4), want, "{last} -> {idx}");
        }
        assert_eq!((next(0, 0, 1), next(0, 0, 0)), (None, None));
    }

    #[test]
    fn the_next_picture_is_there_until_its_file_changes() {
        let dir = std::env::temp_dir().join(format!("photoview-ahead-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        // 24-bit BMP, one pixel wide: a row takes four bytes
        let bmp = |name: &str, colours: &[[u8; 3]]| {
            let (path, len) = (dir.join(name), colours.len() as u32);
            let mut b = b"BM".to_vec();
            [54 + len * 4, 0, 54, 40, 1, len, 1 | 24 << 16, 0, len * 4, 0, 0, 0, 0].iter().for_each(|v| b.extend(v.to_le_bytes()));
            colours.iter().rev().for_each(|c| b.extend([c[0], c[1], c[2], 0]));
            std::fs::write(&path, b).unwrap();
            path
        };
        let take = |path: &Path| take(path, APP.with_borrow(|a| prefs::canvas_bgr(&a.prefs)));
        let files = [bmp("1.bmp", &[[1, 2, 3]]), bmp("2.bmp", &[[4, 5, 6], [7, 8, 9]])];
        APP.with_borrow_mut(|a| a.files = files.to_vec());
        let ready = |path: &Path| {
            start();
            picture(take(path), path).1.map(|(i, alpha)| (i.w, i.h, i.bgra, alpha))
        };
        let second = Some((1, 2, vec![4, 5, 6, 255, 7, 8, 9, 255], false));
        assert_eq!(ready(&files[1]), second);
        assert!(take(&files[1]).is_none(), "handed out once");
        assert_eq!(ready(&files[0]), None, "another picture than the one that was expected");
        while BUSY.load(Relaxed) { std::thread::yield_now(); } // that one is still being decoded

        start();
        while BUSY.load(Relaxed) { std::thread::yield_now(); }
        let time = std::fs::metadata(&files[1]).unwrap().modified().unwrap();
        let replacement = bmp("replacement.bmp", &[[9, 8, 7], [6, 5, 4]]);
        std::fs::File::options().write(true).open(&replacement).unwrap().set_modified(time).unwrap();
        std::fs::rename(replacement, &files[1]).unwrap();
        assert!(picture(take(&files[1]), &files[1]).1.is_none(), "same size and write time, different picture");

        start();
        while BUSY.load(Relaxed) { std::thread::yield_now(); }
        bmp("2.bmp", &[[9, 9, 9]]);
        assert_eq!(picture(take(&files[1]), &files[1]).1.map(|p| p.0.bgra), None, "the file was replaced");
        start();
        while BUSY.load(Relaxed) { std::thread::yield_now(); }
        std::fs::remove_file(&files[1]).unwrap();
        assert!(picture(take(&files[1]), &files[1]).1.is_none(), "the file was deleted");
        assert!(decoded(&files[0], [0; 3], 0).is_none(), "too large to be kept");

        // a picture that is see-through lies on the canvas the user chose, not on the dark one
        let clear = dir.join("3.png");
        std::fs::write(&clear, CLEAR_PNG).unwrap();
        APP.with_borrow_mut(|a| (a.files, a.prefs.canvas) = (vec![files[0].clone(), clear.clone()], prefs::CanvasBg::Black));
        start();
        let canvas = APP.with_borrow(|a| prefs::canvas_bgr(&a.prefs));
        let shown = picture(super::take(&clear, canvas), &clear).1.unwrap();
        assert_eq!((shown.0.bgra, shown.1), (vec![canvas[0], canvas[1], canvas[2], 255], true));
        start();
        assert!(super::take(&clear, [200, 210, 220]).is_none(), "the canvas changed after it was decoded");
        while BUSY.load(Relaxed) { std::thread::yield_now(); }
        APP.with_borrow_mut(|a| *a = crate::App::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// One pixel, fully transparent.
    const CLEAR_PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F,
        0x15, 0xC4, 0x89,
        0x00, 0x00, 0x00, 0x0B, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x00, 0x02, 0x00, 0x00, 0x05, 0x00, 0x01, 0x7A,
        0x5E, 0xAB, 0x3F, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
}
