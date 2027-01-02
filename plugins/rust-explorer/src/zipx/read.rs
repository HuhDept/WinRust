use super::*;
use super::inflate::bad;
use super::names::decode_name;
use super::write::{U32_MAX, from_dos};
use std::{
    borrow::Cow,
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};
// ---------- ZIP container: reading ----------

pub(super) struct Entry {
    pub(super) time: (u16, u16),
    pub(super) method: u16,
    pub(super) flags: u16,
    pub(super) crc: u32,
    pub(super) csize: u64,
    pub(super) usize: u64,
    pub(super) offset: u64,
}

pub(super) fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
pub(super) fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

pub(super) fn read_at<F: Read + Seek>(f: &mut F, pos: u64, n: usize) -> io::Result<Vec<u8>> {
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
