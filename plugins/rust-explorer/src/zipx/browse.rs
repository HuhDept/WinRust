//! Shared directory listing, selection matching, and 7z / TAR / RAR browsing helpers for `zipx`.
use super::{Made, entry_path, mark, read::Item, safe_path, set_mtime, unused};
use crate::exact as fs;
use std::{collections::{BTreeMap, HashSet}, io::{self, Read}, path::Path};

/// Collects direct children of `inner` ('/' separated, "" = root) across any archive format.
pub(super) struct DirListing {
    prefix: String,
    rows: BTreeMap<String, (bool, u64, u64, bool)>,
}

impl DirListing {
    pub(super) fn new(inner: &str) -> Self {
        let prefix = if inner.is_empty() { String::new() } else { format!("{}/", inner.trim_matches('/')) };
        Self { prefix, rows: BTreeMap::new() }
    }

    pub(super) fn add(&mut self, raw_name: &str, is_dir: bool, size: u64, time: u64) {
        let normalized;
        let name = if raw_name.contains('\\') {
            normalized = raw_name.replace('\\', "/");
            normalized.as_str()
        } else { raw_name };
        let (path, direct) = entry_path(name);
        let Some(rest) = path.strip_prefix(&self.prefix) else { return };
        let mut parts = rest.splitn(2, '/');
        let Some(first) = parts.next().filter(|n| !n.is_empty()) else { return };
        let (dir, sz, tm, exact) = match self.rows.get_mut(first) {
            Some(row) => row,
            None => self.rows.entry(first.to_owned()).or_insert((false, 0, 0, false)),
        };
        if let Some(s) = parts.next() {
            *dir = true;
            if s.trim_end_matches('/').is_empty() { *tm = time; }
        } else if is_dir {
            *dir = true;
            if time != 0 { *tm = time; }
        } else if direct || !*exact {
            *exact = direct;
            *sz = size;
            *tm = time;
        }
    }

    pub(super) fn finish(self) -> Vec<Item> {
        self.rows.into_iter().map(|(name, (dir, size, time, _))| Item { name, dir, size, time }).collect()
    }
}

/// Relative output path for `entry_name` when it (or a parent folder) is in `chosen`.
pub(crate) fn pick_rel(entry_name: &str, chosen: &HashSet<&str>) -> Option<String> {
    let normalized = entry_name.replace('\\', "/");
    let (n, _) = entry_path(&normalized);
    let entry = n.trim_end_matches('/');
    let &key = entry.match_indices('/').map(|(i, _)| i).chain([entry.len()]).find_map(|end| chosen.get(&entry[..end]))?;
    Some(n[key.rfind('/').map_or(0, |i| i + 1)..].to_string())
}

pub(super) fn is_zip(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

pub(super) fn is_7z(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("7z"))
}

fn entry_filetime_7z(entry: &sevenz_rust2::ArchiveEntry) -> u64 {
    if entry.has_last_modified_date { u64::from(entry.last_modified_date) } else { 0 }
}

pub(super) fn list_7z(archive: &Path, inner: &str) -> Result<Vec<Item>, String> {
    let reader = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()).map_err(|e| e.to_string())?;
    let mut listing = DirListing::new(inner);
    for entry in &reader.archive().files {
        listing.add(entry.name(), entry.is_directory(), entry.size(), entry_filetime_7z(entry));
    }
    Ok(listing.finish())
}

pub(super) fn size_7z(archive: &Path, names: &[String]) -> u64 {
    let Ok(reader) = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()) else { return 0 };
    let chosen: HashSet<&str> = names.iter().map(|s| s.trim_matches('/')).collect();
    reader.archive().files.iter()
        .filter(|e| !e.is_directory() && pick_rel(e.name(), &chosen).is_some())
        .map(|e| e.size())
        .sum()
}

struct StepRead<'a, F: FnMut(u64) -> bool> {
    inner: &'a mut dyn Read,
    step: &'a mut F,
    cancelled: &'a mut bool,
}

impl<F: FnMut(u64) -> bool> Read for StepRead<'_, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 && !(self.step)(n as u64) {
            *self.cancelled = true;
            return Err(io::Error::other("cancelled"));
        }
        Ok(n)
    }
}

pub(super) fn extract_some_7z(
    archive: &Path,
    names: &[String],
    out: &Path,
    total: impl FnOnce(u64),
    mut step: impl FnMut(u64) -> bool,
) -> Result<(), String> {
    total(size_7z(archive, names));
    let chosen: HashSet<&str> = names.iter().map(|s| s.trim_matches('/')).collect();
    let mut made = Made::default();
    made.add(out);
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let zone = mark::of(archive);
    let mut cancelled = false;
    let r = sevenz_rust2::decompress_file_with_extract_fn(archive, out, |entry, data, _| {
        if cancelled { return Ok(false); }
        let Some(rel) = pick_rel(entry.name(), &chosen) else { return Ok(true) };
        let Some(path) = safe_path(out, &rel).map_err(|e| sevenz_rust2::Error::Other(e.into()))? else { return Ok(true) };
        let path = if entry.is_directory() { path } else { unused(path) };
        made.add(&path);
        let mut reader = StepRead { inner: data, step: &mut step, cancelled: &mut cancelled };
        let res = sevenz_rust2::default_entry_extract_fn(entry, &mut reader, &path);
        if let (Some(m), false) = (&zone, entry.is_directory())
            && let Ok(time) = fs::metadata(&path).and_then(|f| f.modified())
        {
            mark::put(&path, m);
            set_mtime(&path, time);
        }
        res
    });
    if cancelled {
        made.remove();
        return Err("cancelled".into());
    }
    r.map_err(|e| e.to_string())
}

pub(super) fn list_tar_rar(archive: &Path, inner: &str) -> Result<Vec<Item>, String> {
    let mut listing = DirListing::new(inner);
    crate::jobs::tar_rar::list_entries(archive, |name, is_dir, size, time| {
        listing.add(name, is_dir, size, time);
    })?;
    Ok(listing.finish())
}

pub(super) fn size_tar_rar(archive: &Path, names: &[String]) -> u64 {
    let chosen: HashSet<&str> = names.iter().map(|s| s.trim_matches('/')).collect();
    let mut total = 0u64;
    let _ = crate::jobs::tar_rar::list_entries(archive, |name, is_dir, size, _| {
        if !is_dir && pick_rel(name, &chosen).is_some() {
            total = total.saturating_add(size);
        }
    });
    total
}

pub(super) fn extract_some_tar_rar(
    archive: &Path,
    names: &[String],
    out: &Path,
    total: impl FnOnce(u64),
    step: impl FnMut(u64) -> bool,
) -> Result<(), String> {
    crate::jobs::tar_rar::extract_some(archive, names, out, total, step)
}

/// Archive extensions that should show the Windows zippered-folder stock icon when the shell has no dedicated icon.
pub fn is_archive_icon_ext(name: &str) -> bool {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let Some(dot) = file.rfind('.') else { return false };
    matches!(
        file[dot + 1..].to_ascii_lowercase().as_str(),
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" | "zst" | "tzst" | "cab"
    )
}

/// Replaces a missing or generic blank document icon with the stock archive icon (`SIID_ZIPFILE`) when available.
pub fn resolve_archive_icon(ok: bool, icon: i32, no_assoc: i32, generic_doc: i32, zip_stock: i32) -> i32 {
    let blank = !ok || icon < 0 || (no_assoc >= 0 && icon == no_assoc) || (generic_doc >= 0 && icon == generic_doc);
    if blank && zip_stock >= 0 { zip_stock } else { icon }
}
