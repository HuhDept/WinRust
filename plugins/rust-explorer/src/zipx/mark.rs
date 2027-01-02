//! The mark Windows gives a downloaded file (its `Zone.Identifier` stream): SmartScreen, Office and the "Open file" warning go by
//! it. What comes out of a downloaded archive gets it too, with the archive as its origin, as in Explorer.
use std::{ffi::OsString, fs, io::Read, path::Path};

fn stream(file: &Path) -> OsString {
    let mut s = file.as_os_str().to_owned();
    s.push(":Zone.Identifier");
    s
}

/// What the files from `archive` get; None: it is from this PC, the local network or a trusted site. Its own mark can hold the
/// whole link it was downloaded from: like Explorer, pass on the zone only.
pub(crate) fn of(archive: &Path) -> Option<String> {
    let mut text = Vec::new();
    fs::File::open(stream(archive)).ok()?.take(1 << 16).read_to_end(&mut text).ok()?;
    let zone = String::from_utf8_lossy(&text).lines().find_map(|l| {
        let (key, value) = l.split_once('=')?;
        key.trim().eq_ignore_ascii_case("ZoneId").then(|| value.trim().parse::<u32>().ok())?
    })?;
    matches!(zone, 3 | 4).then(|| format!("[ZoneTransfer]\r\nZoneId={zone}\r\nReferrerUrl={}\r\n", archive.display()))
}

/// Not every disk can hold a mark (FAT, some network drives): the file is there without it then.
pub(crate) fn put(file: &Path, mark: &str) { let _ = fs::write(stream(file), mark); }

/// True when the file carries the Mark of the Web (`Zone.Identifier`).
pub(crate) fn marked(file: &Path) -> bool { fs::metadata(stream(file)).is_ok() }

/// Why an explicit Unblock did not remove the mark.
#[derive(Debug)]
pub(crate) enum UnblockError {
    /// The file itself is gone.
    Missing,
    /// Not a file (a folder or another kind of entry).
    NotAFile,
    /// The file is there but has no `Zone.Identifier` stream.
    NoMark,
    /// The stream exists, but the file system refused to remove it.
    Io(std::io::Error),
}

/// Checks that `file` is a real file, not a folder, a link or an entry that is gone or unreadable.
fn require_file(file: &Path) -> Result<(), UnblockError> {
    match fs::symlink_metadata(file) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(UnblockError::NotAFile),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(UnblockError::Missing),
        Err(e) => Err(UnblockError::Io(e)),
    }
}

/// Removes the Mark of the Web of one file: `Zone.Identifier` only, never another stream and never the file's
/// contents. Only the explicit "Unblock" action calls this; opening, previewing and every other automatic path leave
/// the mark to Windows.
pub(crate) fn unblock(file: &Path) -> Result<(), UnblockError> {
    require_file(file)?;
    match fs::remove_file(stream(file)) {
        Ok(()) => Ok(()),
        // The stream may vanish or the file be replaced between the check and the removal: classify the state again
        // instead of trusting the earlier metadata.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match require_file(file) {
            Ok(()) => Err(UnblockError::NoMark),
            Err(e) => Err(e),
        },
        Err(e) => Err(UnblockError::Io(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zipx::{Writer, extract, extract_some, prepare};
    use std::{path::PathBuf, time::{Duration, SystemTime}};

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn dir(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("rx-mark-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn pack(at: &Path, src: &Path, names: &[&str]) {
        let mut w = Writer::new(fs::File::create(at).unwrap());
        for n in names { w.add_prepared(prepare((*n).into(), src).unwrap()).unwrap(); }
        w.finish().unwrap();
    }
    fn mark(p: &Path) -> Option<String> { fs::read_to_string(stream(p)).ok() }

    /// Alternate Data Streams need NTFS (or another file system that supports them): skip the mark tests on a volume
    /// that cannot hold one instead of reporting a false failure.
    fn has_streams(d: &Dir) -> bool {
        let f = d.0.join("probe.bin");
        if fs::write(&f, b"x").is_err() { return false; }
        put(&f, "[ZoneTransfer]\r\nZoneId=3\r\n");
        let ok = mark(&f).is_some();
        let _ = fs::remove_file(&f);
        ok
    }

    #[test]
    fn unblock_removes_the_mark_and_leaves_the_picture_alone() {
        let d = dir("unblock");
        if !has_streams(&d) { return; }
        let f = d.0.join("photo.jpg");
        fs::write(&f, "data").unwrap();
        assert!(matches!(unblock(&f), Err(UnblockError::NoMark))); // no mark to remove
        put(&f, "[ZoneTransfer]\r\nZoneId=3\r\n");
        assert!(mark(&f).is_some());
        assert!(unblock(&f).is_ok());
        assert_eq!(mark(&f), None);
        assert_eq!(fs::read(&f).unwrap(), b"data");
        assert!(matches!(unblock(&f), Err(UnblockError::NoMark))); // already clean
    }

    #[test]
    fn unblock_removes_only_zone_identifier_and_keeps_other_streams() {
        let d = dir("streams");
        if !has_streams(&d) { return; }
        let f = d.0.join("photo.png");
        fs::write(&f, b"pixels").unwrap();
        put(&f, "[ZoneTransfer]\r\nZoneId=3\r\n");
        let mut other = f.as_os_str().to_owned();
        other.push(":Other");
        fs::write(&other, b"keep me").unwrap();
        assert!(unblock(&f).is_ok());
        assert_eq!(mark(&f), None);
        assert_eq!(fs::read(&other).unwrap(), b"keep me");
        assert_eq!(fs::read(&f).unwrap(), b"pixels");
    }

    #[test]
    fn unblock_touches_one_file_only() {
        let d = dir("one");
        if !has_streams(&d) { return; }
        let (a, b) = (d.0.join("a.jpg"), d.0.join("b.jpg"));
        for f in [&a, &b] { fs::write(f, "data").unwrap(); put(f, "[ZoneTransfer]\r\nZoneId=3\r\n"); }
        assert!(unblock(&a).is_ok());
        assert_eq!(mark(&a), None);
        assert!(mark(&b).is_some());
        assert_eq!(fs::read(&b).unwrap(), b"data");
    }

    #[test]
    fn unblock_reports_a_missing_file() {
        let d = dir("missing");
        let gone = d.0.join("gone.jpg");
        assert!(matches!(unblock(&gone), Err(UnblockError::Missing)));
    }

    #[test]
    fn unblock_reports_a_directory_as_not_a_file() {
        let d = dir("directory");
        assert!(matches!(unblock(&d.0), Err(UnblockError::NotAFile)));
    }

    #[test]
    fn unblock_reports_an_unremovable_stream_and_keeps_the_mark() {
        let d = dir("locked");
        if !has_streams(&d) { return; }
        let f = d.0.join("locked.jpg");
        fs::write(&f, "data").unwrap();
        put(&f, "[ZoneTransfer]\r\nZoneId=3\r\n");
        let lock = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::File::options().read(true).share_mode(0).open(stream(&f)).unwrap()
        };
        assert!(matches!(unblock(&f), Err(UnblockError::Io(_))));
        drop(lock);
        assert!(mark(&f).is_some()); // the failed attempt left the mark untouched
        assert!(unblock(&f).is_ok());
        assert_eq!(mark(&f), None);
    }

    #[test]
    fn files_from_a_downloaded_archive_are_marked_too() {
        let d = dir("zip");
        let (src, zip) = (d.0.join("src"), d.0.join("загрузка.zip"));
        fs::write(&src, "data").unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        fs::File::options().write(true).open(&src).unwrap().set_modified(time).unwrap();
        pack(&zip, &src, &["setup.exe", "docs/readme.txt"]);

        extract(&zip, &d.0.join("local"), |_| {}, |_| true).unwrap();
        assert_eq!(mark(&d.0.join("local/setup.exe")), None);

        fs::write(stream(&zip), "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/?key=1\r\n").unwrap();
        let want = format!("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl={}\r\n", zip.display());
        extract(&zip, &d.0.join("all"), |_| {}, |_| true).unwrap();
        for f in ["all/setup.exe", "all/docs/readme.txt"] {
            let f = d.0.join(f);
            assert_eq!(mark(&f).as_deref(), Some(&*want));
            assert_eq!((fs::read(&f).unwrap(), fs::metadata(&f).unwrap().modified().unwrap()), (b"data".to_vec(), time));
        }
        assert_eq!(mark(&d.0.join("all/docs")), None);
        // opened, copied or dragged out of the archive's own view
        extract_some(&zip, &["docs/readme.txt".into()], &d.0.join("one")).unwrap();
        assert_eq!(mark(&d.0.join("one/readme.txt")), Some(want));
    }

    #[test]
    fn only_the_internet_and_blocked_sites_leave_a_mark() {
        let d = dir("zones");
        let zip = d.0.join("a.zip");
        fs::write(&zip, "").unwrap();
        for (text, zone) in [("[ZoneTransfer]\nzoneid = 3", Some('3')), ("[ZoneTransfer]\r\nZoneId=4\r\n", Some('4')), ("[ZoneTransfer]\r\nZoneId=2\r\n", None),
            ("[ZoneTransfer]\r\nZoneId=0\r\n", None), ("[ZoneTransfer]\r\nHostUrl=https://x/?ZoneId=3\r\n", None), ("", None)] {
            fs::write(stream(&zip), text).unwrap();
            assert_eq!(of(&zip).map(|m| m.chars().nth("[ZoneTransfer]\r\nZoneId=".len()).unwrap()), zone, "{text:?}");
        }
    }

    #[test]
    fn an_archive_cannot_bring_a_mark_of_its_own() {
        let d = dir("colon");
        let (src, zip) = (d.0.join("src"), d.0.join("a.zip"));
        fs::write(&src, "[ZoneTransfer]\r\nZoneId=0\r\n").unwrap();
        pack(&zip, &src, &["setup.exe", "setup.exe:Zone.Identifier"]);
        fs::write(stream(&zip), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        assert!(extract(&zip, &d.0.join("out"), |_| {}, |_| true).is_err());
        assert!(mark(&d.0.join("out/setup.exe")).unwrap().contains("ZoneId=3"));
    }
}
