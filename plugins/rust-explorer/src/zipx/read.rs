use super::*; use super::pick::chosen; use super::inflate::{bad, Inflater}; use super::names::decode_name; use super::write::{U32_MAX, from_dos, set_mtime}; use std::{collections::HashSet, fs, io::{self, Read, Seek, SeekFrom}, path::{Component, Path, PathBuf}, sync::{Mutex, MutexGuard, atomic::{AtomicBool, Ordering::Relaxed}, mpsc}, time::{SystemTime, UNIX_EPOCH}};
// ---------- ZIP container: reading ----------

use std::borrow::Cow;

pub(super) struct Entry {
    time: (u16, u16),
    method: u16,
    flags: u16,
    crc: u32,
    csize: u64,
    pub(super) usize: u64,
    offset: u64,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn read_at<F: Read + Seek>(f: &mut F, pos: u64, n: usize) -> io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(pos))?;
    let mut v = vec![0; n];
    f.read_exact(&mut v)?;
    Ok(v)
}

// Browsing can borrow UTF-8 names directly from the directory buffer. Only extraction
// needs to keep every entry after the directory has been validated.
pub(super) fn central_directory<F: Read + Seek>(f: &mut F, mut visit: impl FnMut(Cow<'_, str>, Entry)) -> io::Result<()> {
    #[cfg(windows)]
    let code_page = unsafe { windows_sys::Win32::Globalization::GetOEMCP() };
    #[cfg(not(windows))]
    let code_page = 0;
    let end = f.seek(SeekFrom::End(0))?;
    let tail_len = end.min(22 + 65535);
    let tail = read_at(f, end - tail_len, tail_len as usize)?;
    let at = (0..tail.len().saturating_sub(21)).rev().find(|&i| u32_at(&tail, i) == 0x0605_4b50).ok_or_else(|| bad(winrust_common::tr!("rust_explorer.not_a_zip_archive")))?;
    let eocd = end - tail_len + at as u64;
    let (mut count, mut size, mut start) = (u16_at(&tail, at + 10) as u64, u32_at(&tail, at + 12) as u64, u32_at(&tail, at + 16) as u64);
    let mut dir_end = eocd; // what stands right after the directory
    if (count == 0xFFFF || size == U32_MAX || start == U32_MAX) && eocd >= 20 {
        let loc = read_at(f, eocd - 20, 20)?;
        if u32_at(&loc, 0) == 0x0706_4b50 {
            dir_end = u64_at(&loc, 8);
            let mut z = read_at(f, dir_end, 56)?;
            if u32_at(&z, 0) != 0x0606_4b50 && eocd >= 76 { // moved by data before the archive: it stands right before its locator
                dir_end = eocd - 76;
                z = read_at(f, dir_end, 56)?;
            }
            if u32_at(&z, 0) != 0x0606_4b50 {
                return Err(bad(winrust_common::tr!("rust_explorer.broken_zip64_directory")));
            }
            (count, size, start) = (u64_at(&z, 32), u64_at(&z, 40), u64_at(&z, 48));
        }
    }
    if size > 1 << 30 {
        return Err(bad(winrust_common::tr!("rust_explorer.central_directory_is_too_big")));
    }
    // A self-extracting archive has a program before it, and its offsets may not count that: then the directory is not at `start`.
    let in_place = count == 0 || read_at(f, start, 4).is_ok_and(|b| u32_at(&b, 0) == 0x0201_4b50);
    let before = if in_place { 0 } else { dir_end.saturating_sub(start.saturating_add(size)) };
    // The directory is inside the archive: a size past its end is a lie, and reserving it would let a tiny file ask for 1 GB.
    if size > end.saturating_sub(start.saturating_add(before)) {
        return Err(bad(winrust_common::tr!("rust_explorer.central_directory_is_too_big")));
    }
    let cd = read_at(f, start + before, size as usize)?;
    let mut i = 0usize;
    for _ in 0..count {
        if i + 46 > cd.len() || u32_at(&cd, i) != 0x0201_4b50 {
            return Err(bad(winrust_common::tr!("rust_explorer.broken_central_directory")));
        }
        let (flags, method) = (u16_at(&cd, i + 8), u16_at(&cd, i + 10));
        let (nl, el, cl) = (u16_at(&cd, i + 28) as usize, u16_at(&cd, i + 30) as usize, u16_at(&cd, i + 32) as usize);
        if i + 46 + nl + el + cl > cd.len() {
            return Err(bad(winrust_common::tr!("rust_explorer.broken_central_directory")));
        }
        let mut e = Entry {
            time: (u16_at(&cd, i + 12), u16_at(&cd, i + 14)),
            method,
            flags,
            crc: u32_at(&cd, i + 16),
            csize: u32_at(&cd, i + 20) as u64,
            usize: u32_at(&cd, i + 24) as u64,
            offset: u32_at(&cd, i + 42) as u64,
        };
        let mut x = &cd[i + 46 + nl..i + 46 + nl + el];
        while x.len() >= 4 {
            let (id, sz) = (u16_at(x, 0), u16_at(x, 2) as usize);
            if x.len() < 4 + sz {
                break;
            }
            if id == 1 {
                let mut f = &x[4..4 + sz];
                for field in [&mut e.usize, &mut e.csize, &mut e.offset] {
                    if *field == U32_MAX && f.len() >= 8 {
                        *field = u64_at(f, 0);
                        f = &f[8..];
                    }
                }
            }
            x = &x[4 + sz..];
        }
        e.offset = e.offset.saturating_add(before);
        visit(decode_name(&cd[i + 46..i + 46 + nl], flags, code_page), e);
        i += 46 + nl + el + cl;
    }
    Ok(())
}

/// The path of an entry under `out`, or None for one that would land outside it (zip-slip) or has no name.
pub fn safe_path(out: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let mut p = out.to_path_buf();
    let mut any = false;
    for c in name.replace('\\', "/").split('/') {
        match c {
            "" | "." => continue,
            ".." => return Err(format!("{name}: {}", winrust_common::tr!("rust_explorer.the_name_leads_out_of_the_folder"))),
            _ if Path::new(c).components().any(|k| !matches!(k, Component::Normal(_))) || c.contains(':') => return Err(format!("{name}: {}", winrust_common::tr!("rust_explorer.bad_name"))),
            _ => {
                p.push(plain_name(c));
                any = true;
            }
        }
    }
    Ok(any.then_some(p))
}

/// One row of an archive browsed like a folder (`time`: Windows FILETIME ticks, 0 for none).
pub struct Item {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub time: u64,
}

/// What is directly inside the folder `inner` ('/' separated, "" = the top) of the archive. Folders that exist only as a part
/// of a file's path are listed too.
pub fn list_dir(archive: &Path, inner: &str) -> Result<Vec<Item>, String> {
    if !super::browse::is_zip(archive) {
        return if super::browse::is_7z(archive) {
            super::browse::list_7z(archive, inner)
        } else {
            super::browse::list_tar_rar(archive, inner)
        };
    }
    let mut f = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut listing = super::browse::DirListing::new(inner);
    central_directory(&mut f, |name, e| {
        listing.add(name.as_ref(), false, e.usize, dos_to_filetime(e.time));
    }).map_err(|e| e.to_string())?;
    Ok(listing.finish())
}

/// `C:\a\b.zip\x\y` -> (`C:\a\b.zip`, "x/y"): a path that goes into a supported archive FILE (so it is no real folder path).
/// The archive itself gives ("", ...).
pub fn split_zip(p: &Path) -> Option<(PathBuf, String)> {
    let anc: Vec<&Path> = p.ancestors().collect();
    let a = anc.iter().rev().find(|a| crate::jobs::is_archive(a) && a.is_file())?;
    let inner = p.strip_prefix(a).ok()?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
    Some((a.to_path_buf(), inner))
}

/// A DOS time as FILETIME ticks (what the file list sorts and shows); 0 for none.
pub fn dos_to_filetime(t: (u16, u16)) -> u64 {
    from_dos(t).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() * 10_000_000 + 116_444_736_000_000_000)
}

/// Unpacks the archive into `out` (created) and gives files and folders their stored times. Stops at the first bad entry.
/// `total` is told the unpacked size of everything up front; `step` the bytes written in each step (false = stop, "cancelled").
pub fn extract(archive: &Path, out: &Path, total: impl FnOnce(u64), step: impl Fn(u64) -> bool + Sync) -> Result<(), String> {
    extract_where(archive, out, None, total, step)
}

/// Only the entries under the given archive paths (files or folders, '/' separated): each lands in `out` under its own name,
/// with the path above it cut off. Used to take a few things out of an archive that is browsed like a folder.
pub fn extract_some(archive: &Path, names: &[String], out: &Path) -> Result<(), String> {
    extract_some_with(archive, names, out, |_| {}, |_| true)
}

/// `extract_some` with progress: `total` gets the unpacked size once, `step` every chunk (false cancels).
pub fn extract_some_with(archive: &Path, names: &[String], out: &Path, total: impl FnOnce(u64), step: impl Fn(u64) -> bool + Sync) -> Result<(), String> {
    if !super::browse::is_zip(archive) {
        return if super::browse::is_7z(archive) {
            super::browse::extract_some_7z(archive, names, out, total, step)
        } else {
            super::browse::extract_some_tar_rar(archive, names, out, total, step)
        };
    }
    extract_where(archive, out, Some(names), total, step)
}

fn extract_where(archive: &Path, out: &Path, names: Option<&[String]>, total: impl FnOnce(u64), step: impl Fn(u64) -> bool + Sync) -> Result<(), String> {
    let mut made = Made::default();
    let threads = match crate::jobs::io_threads(&[archive.to_path_buf()], Some(out)) {
        few @ 1..=2 => few, // a spinning disk, or nobody knows
        _ => std::thread::available_parallelism().map_or(4, |n| n.get()).min(8), // unpacking is work for the processor too
    };
    let r = unpack(archive, out, names, threads, total, step, &mut made);
    if r.as_ref().is_err_and(|e| e == "cancelled") { made.remove(); }
    r
}

pub(super) fn unpack(archive: &Path, out: &Path, names: Option<&[String]>, threads: usize, total: impl FnOnce(u64), step: impl Fn(u64) -> bool + Sync, made: &mut Made) -> Result<(), String> {
    let mut f = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut entries = vec![];
    chosen(&mut f, names, |name, e| entries.push((name, e))).map_err(|e| e.to_string())?;
    made.add(out);
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    total(entries.iter().map(|(_, e)| e.usize).sum());
    let (queue, files) = mpsc::channel();
    let work = Work { mark: super::mark::of(archive), step, made: Mutex::new(made), files: Mutex::new(files), cancelled: false.into(), failed: Mutex::new(None) };
    let mut again = vec![]; // files whose name, case aside, an earlier one has: one after the other, each gets the next number
    let mut dirs = vec![];
    let planned = std::thread::scope(|s| {
        for _ in 1..threads.min(entries.len()) {
            let Ok(f) = fs::File::open(archive) else { break }; // each its own: the place to read from belongs to the handle
            let work = &work;
            s.spawn(move || {
                crate::jobs::behind_the_window();
                work.run(f);
            });
        }
        // This thread makes the folders while the others unpack already, then it helps them. What stands before a bad entry
        // is still unpacked.
        let planned = work.plan(out, entries, queue, &mut again, &mut dirs);
        work.run(f);
        planned
    });
    work.result()?;
    let mut f = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut inflater = Inflater::new();
    for file in &again { work.unpack_file(&mut f, file, &mut inflater)?; }
    planned?;
    for (p, t) in dirs.into_iter().rev().filter_map(|(p, t)| Some((p, t?))) {
        set_mtime(&p, t); // last and deepest first: writing into a folder changes its time
    }
    Ok(())
}

/// An entry that is a file, and where it goes.
struct Packed {
    name: String,
    e: Entry,
    path: PathBuf,
}

/// What the threads that unpack one archive share.
struct Work<'a, S> {
    mark: Option<String>,
    step: S,
    made: Mutex<&'a mut Made>,
    files: Mutex<mpsc::Receiver<(usize, Packed)>>, // in the archive's order, numbered
    cancelled: AtomicBool,
    failed: Mutex<Option<(usize, String)>>, // the first bad file in the archive's order; no new one is begun then
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl<S: Fn(u64) -> bool + Sync> Work<'_, S> {
    fn stopped(&self) -> bool {
        self.cancelled.load(Relaxed) || lock(&self.failed).is_some()
    }

    fn result(&self) -> Result<(), String> {
        if self.cancelled.load(Relaxed) { return Err("cancelled".into()); }
        lock(&self.failed).take().map_or(Ok(()), |(_, e)| Err(e))
    }

    fn step(&self, n: u64) -> bool {
        let go_on = !self.cancelled.load(Relaxed) && (self.step)(n);
        if !go_on { self.cancelled.store(true, Relaxed); }
        go_on
    }

    /// Makes the folders and queues the files.
    fn plan(&self, out: &Path, entries: Vec<(String, Entry)>, queue: mpsc::Sender<(usize, Packed)>, again: &mut Vec<Packed>, dirs: &mut Vec<(PathBuf, Option<SystemTime>)>) -> Result<(), String> {
        let mut there = HashSet::from([out.to_path_buf()]);
        let mut taken = HashSet::new();
        for (i, (name, e)) in entries.into_iter().enumerate() {
            if self.stopped() { break; }
            let Some(path) = safe_path(out, &name)? else { continue };
            let is_dir = name.ends_with('/') || name.ends_with('\\');
            let dir = if is_dir { &path } else { path.parent().unwrap_or(out) };
            let missing: Vec<_> = dir.ancestors().take_while(|d| !there.contains(*d)).map(Path::to_path_buf).collect();
            for d in missing.into_iter().rev() {
                match fs::create_dir(&d) {
                    Ok(()) => lock(&self.made).note(d.clone()),
                    Err(_) if d.is_dir() => {} // not ours
                    Err(x) => return Err(format!("{name}: {x}")),
                }
                there.insert(d);
            }
            if is_dir {
                dirs.push((path, from_dos(e.time)));
                continue;
            }
            if e.flags & 1 != 0 {
                return Err(format!("{name}: {}", winrust_common::tr!("rust_explorer.encrypted_entries_are_not_supported")));
            }
            let first = taken.insert(path.to_string_lossy().to_lowercase());
            let file = Packed { name, e, path };
            if first { let _ = queue.send((i, file)); } else { again.push(file); }
        }
        Ok(())
    }

    /// Unpacks queued files until no more come.
    fn run(&self, mut f: fs::File) {
        let mut inflater = Inflater::new();
        loop {
            let next = lock(&self.files).recv(); // not in the loop's head: the lock would last as long as its body
            let Ok((i, file)) = next else { return };
            if self.stopped() { return; }
            if let Err(e) = self.unpack_file(&mut f, &file, &mut inflater) {
                let mut failed = lock(&self.failed);
                if failed.as_ref().is_none_or(|(first, _)| i < *first) { *failed = Some((i, e)); }
                return;
            }
        }
    }

    fn unpack_file(&self, f: &mut fs::File, file: &Packed, inflater: &mut Inflater) -> Result<(), String> {
        let Packed { name, e, path } = file;
        let ctx = |x: io::Error| if x.kind() == io::ErrorKind::Interrupted { "cancelled".to_string() } else { format!("{name}: {x}") };
        let lh = read_at(f, e.offset, 30).map_err(ctx)?;
        if u32_at(&lh, 0) != 0x0403_4b50 {
            return Err(format!("{name}: {}", winrust_common::tr!("rust_explorer.broken_local_header")));
        }
        let data = e.offset + 30 + u16_at(&lh, 26) as u64 + u16_at(&lh, 28) as u64;
        f.seek(SeekFrom::Start(data)).map_err(ctx)?;
        let (mut w, path) = create(path).map_err(ctx)?;
        if let Some(m) = &self.mark { super::mark::put(&path, m); } // before set_modified: it changes the time
        lock(&self.made).note(path);
        let src = f.take(e.csize);
        let mut step = |n| self.step(n);
        let (crc, size) = match e.method {
            0 => inflater.copy(src, &mut w, &mut step).map_err(ctx)?,
            8 => inflater.run(src, &mut w, &mut step).map_err(ctx)?,
            m => return Err(format!("{name}: {}", winrust_common::trf!("rust_explorer.compression_method_is_not_supported", m = m))),
        };
        if let Some(t) = from_dos(e.time) {
            let _ = w.set_modified(t);
        }
        drop(w);
        if crc != e.crc || size != e.usize {
            return Err(format!("{name}: {}", winrust_common::tr!("rust_explorer.the_data_is_damaged_checksum_or_size_dif")));
        }
        Ok(())
    }
}

/// A new file: under another name when this one is taken, by an entry Windows takes for the same or by another program.
fn create(path: &Path) -> io::Result<(fs::File, PathBuf)> {
    let mut at = path.to_path_buf();
    loop {
        match fs::File::create_new(&at) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && at.is_file() => at = unused(path.to_path_buf()),
            r => return r.map(|f| (f, at)),
        }
    }
}
