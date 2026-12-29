//! Folders are read off the dialog's thread, each request on a thread of its own: a share that does not answer holds up nobody else.
use std::{fs, io, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}, mpsc}, time::Duration};
use winrust_common::{THIS_PC, drives::{self, Drive}, user_fs};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

/// What a row's texts are made of when it is drawn.
#[derive(Default)]
pub struct Row {
    pub name: String, // of a drive its root
    pub dir: bool,
    pub size: u64,
    pub time: u64, // FILETIME
    pub attrs: u32,
    pub drive: Option<Box<Drive>>,
}

pub fn filters(input: &str) -> Vec<(&str, &str)> {
    let mut parts = input.split(['|', '\0']);
    let mut out = Vec::new();
    while let (Some(name), Some(spec)) = (parts.next(), parts.next()) {
        if name.is_empty() || spec.is_empty() { break; }
        out.push((name, spec));
    }
    out
}

fn sort_rows(rows: &mut [Row]) {
    rows.sort_by_cached_key(|r| (!r.dir, winrust_common::files::name_key(&r.name)));
}

/// The rows of `path`, folders first and by name, the hidden ones too.
fn scan(path: &Path, stale: impl Fn() -> bool) -> io::Result<Vec<Row>> {
    if path == Path::new(THIS_PC) {
        let own_icons = !winrust_common::launch::elevated();
        return Ok(drives::inventory(own_icons).into_iter().map(|d| Row { name: d.root.clone(), dir: true, size: d.cap.map_or(0, |c| c.1), drive: Some(Box::new(d)), ..Row::default() }).collect());
    }
    let mut rows = Vec::new();
    for entry in fs::read_dir(path)? {
        if stale() { return Err(io::ErrorKind::Interrupted.into()); }
        let Ok(entry) = entry else { continue };
        let Ok(m) = entry.metadata() else { continue };
        let Ok(name) = entry.file_name().into_string() else { continue };
        rows.push(Row { name, dir: m.file_attributes() & 16 != 0, size: m.len(), time: m.last_write_time(), attrs: m.file_attributes(), drive: None });
    }
    sort_rows(&mut rows);
    Ok(rows)
}

/// What is asked of a path.
#[derive(Clone, PartialEq)]
pub enum Want {
    /// Its rows.
    List,
    /// The first folder: its rows, else those of the nearest folder above that can be read, else of the user's.
    Start,
    /// The file (the folder) itself is the answer; a path that is none gives its rows.
    File,
    Folder,
    /// A new folder in it, named like this or, when there is one, `name (2)`.
    New(String),
    /// Its child of the first name gets the second.
    Rename(String, String),
}

pub enum Result {
    /// The folder, its rows, and the name of the one that was made or renamed.
    Folder(PathBuf, Vec<Row>, Option<String>),
    Picked(PathBuf),
    Failed(io::Error),
}

/// A name for one thing in a folder, not a way out of it.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(|c: char| c < ' ' || r#"\/:*?"<>|"#.contains(c))
}

fn make(dir: &Path, name: &str) -> io::Result<String> {
    for n in 1..1000 {
        let name = if n == 1 { name.to_owned() } else { format!("{name} ({n})") };
        match fs::create_dir(dir.join(&name)) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.map(|()| name),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// `fs::rename` would put the folder in the place of another one of that name.
fn rename(dir: &Path, from: &str, to: &str) -> io::Result<String> {
    let to = to.trim_end_matches(['.', ' ']); // Windows leaves them out, and the row is looked for by this name
    // Windows' own words: "The filename … is incorrect", "Cannot create a file when that file already exists"
    if !plain_name(to) { return Err(io::Error::from_raw_os_error(123)); }
    if from.to_lowercase() != to.to_lowercase() && dir.join(to).symlink_metadata().is_ok() { return Err(io::Error::from_raw_os_error(183)); }
    fs::rename(dir.join(from), dir.join(to))?;
    Ok(to.to_owned())
}

fn answer(path: PathBuf, want: Want, stale: impl Fn() -> bool) -> Result {
    let named = path == Path::new(THIS_PC);
    // ".." or "/" as typed: the caller gets a plain path
    let path = if named { path } else { std::path::absolute(&path).unwrap_or(path) };
    let list = |path: PathBuf, reveal| match scan(&path, &stale) {
        Ok(rows) => Result::Folder(path, rows, reveal),
        Err(e) => Result::Failed(e),
    };
    // topbar runs elevated: what is made and renamed is with the user's rights
    let changed = match want {
        Want::File if path.is_file() => return Result::Picked(path),
        Want::Folder if path.is_dir() => return Result::Picked(path),
        Want::File | Want::Folder | Want::List => return list(path, None),
        Want::Start => {
            for dir in path.ancestors().map(Path::to_path_buf).chain([super::home()]) {
                if stale() { return Result::Failed(io::ErrorKind::Interrupted.into()); }
                if let open @ Result::Folder(..) = list(dir, None) { return open; }
            }
            return list(THIS_PC.into(), None);
        }
        Want::New(name) => user_fs::run(|| make(&path, &name)),
        Want::Rename(from, to) => user_fs::run(|| rename(&path, &from, &to)),
    };
    match changed { Ok(name) => list(path, Some(name)), Err(e) => Result::Failed(e) }
}

/// The answer to the newest request; those to the ones before it are dropped.
pub struct Reader {
    window: isize,
    generation: Arc<AtomicUsize>,
    send: mpsc::Sender<(usize, Result)>,
    receive: mpsc::Receiver<(usize, Result)>,
}

impl Reader {
    pub fn new(window: isize) -> Self {
        let (send, receive) = mpsc::channel();
        Self { window, generation: Arc::default(), send, receive }
    }

    /// READY is posted to the window when the answer is there. False: Windows gives no thread.
    pub fn request(&self, path: PathBuf, want: Want) -> bool {
        let id = self.generation.fetch_add(1, Relaxed)+1;
        let (current, tx, window) = (self.generation.clone(), self.send.clone(), self.window);
        std::thread::Builder::new().spawn(move || {
            let stale = || current.load(Relaxed) != id;
            let result = answer(path, want, stale);
            if !stale() && tx.send((id, result)).is_ok() { unsafe { PostMessageW(window as _, super::READY, 0, 0); } }
        }).is_ok()
    }

    pub fn next(&self) -> Option<Result> {
        self.receive.try_iter().find_map(|a| self.newest(a))
    }

    /// The answer if it comes within `wait`.
    pub fn soon(&self, wait: Duration) -> Option<Result> {
        self.receive.recv_timeout(wait).ok().and_then(|a| self.newest(a))
    }

    fn newest(&self, (id, r): (usize, Result)) -> Option<Result> { (id == self.generation.load(Relaxed)).then_some(r) }
}

impl Drop for Reader {
    fn drop(&mut self) { self.generation.fetch_add(1, Relaxed); }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer to `want`, from a reader without a window.
    fn ask(r: &Reader, path: PathBuf, want: Want) -> Result {
        assert!(r.request(path, want));
        r.soon(Duration::from_secs(5)).expect("an answer")
    }

    #[test]
    fn filter_pairs() {
        assert_eq!(filters("Images|*.jpg;*.png|All|*.*|"), filters("Images\0*.jpg;*.png\0All\0*.*\0\0"));
        assert!(filters("invalid|").is_empty());
    }

    #[test]
    fn only_the_newest_request_is_answered() {
        let r = Reader::new(0);
        for _ in 0..64 { assert!(r.request(std::env::temp_dir(), Want::List)); }
        assert!(r.request(PathBuf::from(r"C:\no such folder"), Want::List));
        let deadline = std::time::Instant::now()+Duration::from_secs(5);
        loop {
            if let Some(item) = r.next() { assert!(matches!(item, Result::Failed(_))); return; }
            assert!(std::time::Instant::now()<deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_folder_is_picked_made_renamed_and_left_through_the_drives() {
        let root = std::env::temp_dir().join(format!("winrust-picker-want-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("file"), "x").unwrap();
        let r = Reader::new(0);
        assert!(matches!(ask(&r, root.join("new"), Want::Folder), Result::Failed(_)), "nothing is made by picking");
        let made = |want, name: &str| assert!(matches!(ask(&r, root.clone(), want), Result::Folder(p, rows, Some(n)) if p == root && n == name && rows.iter().any(|r| r.dir && r.name == name)), "{name}");
        made(Want::New("new".into()), "new");
        made(Want::New("new".into()), "new (2)");
        made(Want::Rename("new (2)".into(), "Shots".into()), "Shots");
        made(Want::Rename("Shots".into(), "shots".into()), "shots");
        made(Want::Rename("shots".into(), "shots. .".into()), "shots");
        for to in ["new", "NEW", "file", "", "..", r"..\out", "a:b", "a?"] {
            assert!(matches!(ask(&r, root.clone(), Want::Rename("shots".into(), to.into())), Result::Failed(_)), "{to}");
        }
        assert!(matches!(ask(&r, root.join("new").join(".."), Want::Folder), Result::Picked(p) if p == root));
        assert!(matches!(ask(&r, root.join("file"), Want::Folder), Result::Failed(_)));
        assert!(matches!(ask(&r, root.join("file"), Want::File), Result::Picked(p) if p == root.join("file")));
        assert!(matches!(ask(&r, THIS_PC.into(), Want::List), Result::Folder(_, rows, None) if rows.iter().any(|d| d.dir && d.drive.is_some() && root.starts_with(&d.name))));
        assert!(matches!(ask(&r, root.join("gone").join("too"), Want::Start), Result::Folder(p, ..) if p == root), "a start folder that is gone opens the one above it");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sort_handles_superscript_digits_deterministically() {
        let row = |name: &str, dir: bool| Row { name: name.to_owned(), dir, ..Row::default() };
        let mut entries: Vec<(String, bool)> = ["11", "²", "9", "1", "2", "10", "20", "a", "B", "³", "¹"]
            .into_iter().flat_map(|n| [(n.to_owned(), false), (format!("dir_{n}"), true)]).collect();
        for i in 0..40 {
            for name in [format!("{i}.txt"), format!("{i} m².txt"), format!("²{i}.txt"), format!("{i}²{}.txt", 40 - i)] {
                entries.push((name, false));
            }
        }
        let n = entries.len();
        let sorted = |step: usize| {
            let mut rows: Vec<Row> = (0..n).map(|i| {
                let (name, dir) = &entries[(i * step + step) % n];
                row(name, *dir)
            }).collect();
            sort_rows(&mut rows);
            rows
        };
        let expected = sorted(1);
        let dir_count = entries.iter().filter(|(_, d)| *d).count();
        assert!(expected[..dir_count].iter().all(|r| r.dir));
        assert!(expected[dir_count..].iter().all(|r| !r.dir));
        fn names(rows: &[Row]) -> Vec<(bool, &str)> {
            rows.iter().map(|r| (r.dir, r.name.as_str())).collect()
        }
        for step in [3, 5, 9, 11, 17, 19, 25, n - 1] {
            assert_eq!(names(&sorted(step)), names(&expected));
        }
        let pos = |dir: bool, name: &str| expected.iter().position(|r| r.dir == dir && r.name == name).unwrap();
        assert!(pos(false, "1") < pos(false, "2"));
        assert!(pos(false, "2") < pos(false, "9"));
        assert!(pos(false, "9") < pos(false, "10"));
        assert!(pos(false, "10") < pos(false, "11"));
        assert!(pos(false, "11") < pos(false, "20"));
        assert!(pos(false, "a") < pos(false, "B"));
    }

    #[test]
    fn sort_preserves_natural_order_and_dirs_first() {
        let row = |name: &str, dir: bool| Row { name: name.to_owned(), dir, ..Row::default() };
        let mut rows = vec![
            row("file10.txt", false),
            row("dir10", true),
            row("file2.txt", false),
            row("Dir2", true),
            row("File1.txt", false),
            row("Beta", true),
            row("b.txt", false),
            row("alpha", true),
            row("A.txt", false),
        ];
        sort_rows(&mut rows);
        let got: Vec<(bool, &str)> = rows.iter().map(|r| (r.dir, r.name.as_str())).collect();
        assert_eq!(got, vec![
            (true, "alpha"),
            (true, "Beta"),
            (true, "Dir2"),
            (true, "dir10"),
            (false, "A.txt"),
            (false, "b.txt"),
            (false, "File1.txt"),
            (false, "file2.txt"),
            (false, "file10.txt"),
        ]);
    }

    #[test]
    fn scan_sorts_folder_with_superscript_names() {
        let dir = std::env::temp_dir().join(format!("winrust-picker-sort-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in ["dir10", "Dir2", "²dir", "11dir", "9dir"] {
            fs::create_dir(dir.join(name)).unwrap();
        }
        for name in ["11", "²", "9", "1", "2", "10", "20", "a", "B", "³", "¹", "file10.txt", "file2.txt", "File1.txt"] {
            fs::write(dir.join(name), b"").unwrap();
        }
        for i in 0..20 {
            fs::write(dir.join(format!("{i}²{}.txt", 20 - i)), b"").unwrap();
        }
        let result = scan(&dir, || false);
        let _ = fs::remove_dir_all(&dir);
        let rows = result.unwrap();
        assert!(rows[..5].iter().all(|r| r.dir));
        assert!(rows[5..].iter().all(|r| !r.dir));
        let pos = |dir: bool, name: &str| rows.iter().position(|r| r.dir == dir && r.name == name).unwrap();
        assert!(pos(true, "Dir2") < pos(true, "dir10"));
        assert!(pos(false, "File1.txt") < pos(false, "file2.txt"));
        assert!(pos(false, "file2.txt") < pos(false, "file10.txt"));
        assert!(pos(false, "9") < pos(false, "11"));
        assert!(pos(false, "a") < pos(false, "B"));
    }
}
