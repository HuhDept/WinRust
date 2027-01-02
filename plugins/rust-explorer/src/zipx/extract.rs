use super::*;
use super::inflate::Inflater;
use super::pick::chosen;
use super::read::{Entry, read_at, safe_path, u16_at, u32_at};
use super::write::{from_dos, set_mtime};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, atomic::{AtomicBool, Ordering::Relaxed}, mpsc},
    time::SystemTime,
};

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
    let mut inflater = Inflater::new();
    let planned = std::thread::scope(|s| {
        for _ in 1..threads.min(entries.len()) {
            let Ok(mut f) = fs::File::open(archive) else { break }; // each its own: the place to read from belongs to the handle
            let work = &work;
            s.spawn(move || {
                crate::jobs::behind_the_window();
                let mut inflater = Inflater::new();
                work.run(&mut f, &mut inflater);
            });
        }
        // This thread makes the folders while the others unpack already, then it helps them. What stands before a bad entry
        // is still unpacked.
        let planned = work.plan(out, entries, queue, &mut again, &mut dirs);
        work.run(&mut f, &mut inflater);
        planned
    });
    if !work.cancelled.load(Relaxed) {
        let fail_at = lock(&work.failed).as_ref().map(|(i, _)| *i);
        for (i, file) in &again {
            if fail_at.is_some_and(|at| *i >= at) || work.cancelled.load(Relaxed) { break; }
            if let Err(e) = work.unpack_file(&mut f, file, &mut inflater) {
                work.fail(*i, e);
                break;
            }
        }
    }
    work.result()?;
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

    fn fail(&self, i: usize, e: String) {
        let mut failed = lock(&self.failed);
        if failed.as_ref().is_none_or(|(first, _)| i < *first) { *failed = Some((i, e)); }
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
    fn plan(&self, out: &Path, entries: Vec<(String, Entry)>, queue: mpsc::Sender<(usize, Packed)>, again: &mut Vec<(usize, Packed)>, dirs: &mut Vec<(PathBuf, Option<SystemTime>)>) -> Result<(), String> {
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
            if first { let _ = queue.send((i, file)); } else { again.push((i, file)); }
        }
        Ok(())
    }

    /// Unpacks queued files until no more come.
    fn run(&self, f: &mut fs::File, inflater: &mut Inflater) {
        loop {
            let next = lock(&self.files).recv(); // not in the loop's head: the lock would last as long as its body
            let Ok((i, file)) = next else { return };
            if self.stopped() { return; }
            if let Err(e) = self.unpack_file(f, &file, inflater) {
                self.fail(i, e);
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
