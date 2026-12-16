//! NTFS file-record queries use the filesystem cache. Opening a raw volume for
//! read access can force a system-wide wait for dirty data on that volume.
//! Each reader has its own synchronous handle and at most two batches in flight.
use super::Tree;
use std::{
    io,
    os::windows::io::{AsRawHandle, OwnedHandle},
    sync::mpsc,
    thread,
};
use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::FSCTL_GET_NTFS_FILE_RECORD};
use winrust_common::mft::{MASK, open_records, parse_fixed, rd};

const HEADER: usize = 12; // NTFS_FILE_RECORD_OUTPUT_BUFFER.FileRecordBuffer

fn invalid() -> String {
    io::Error::from(io::ErrorKind::InvalidData).to_string()
}

fn check_header(out: &[u8], returned: usize, requested: usize, rs: usize) -> Result<usize, String> {
    if returned != HEADER + rs || rd(out, 8, 4) != Some(rs as u64) {
        return Err(invalid());
    }
    let id = rd(out, 0, 8).ok_or_else(invalid)? & MASK;
    if id > requested as u64 {
        return Err(invalid());
    }
    Ok(id as usize)
}

// The ioctl rounds down to the closest in-use slot. Pack in descending order
// and stop at the batch boundary, including when the entire range is empty.
fn read(volume: &OwnedHandle, buf: &mut [u8], rs: usize, start: usize, mut end: usize) -> Result<usize, String> {
    let mut used = 0;
    for out in buf.chunks_exact_mut(HEADER + rs) {
        if end == start {
            break;
        }
        let requested = (end - 1) as i64;
        let mut returned = 0;
        // SAFETY: synchronous call with a live handle, one 64-bit file reference
        // and a writable record buffer. All output lengths are validated below.
        if unsafe {
            DeviceIoControl(
                volume.as_raw_handle(),
                FSCTL_GET_NTFS_FILE_RECORD,
                (&requested as *const i64).cast(),
                8,
                out.as_mut_ptr().cast(),
                out.len() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error().to_string());
        }
        let id = check_header(out, returned as usize, end - 1, rs)?;
        if id < start {
            break;
        }
        end = id;
        used += out.len();
    }
    Ok(used)
}

pub fn scan(
    drive: char,
    cancelled: impl Fn() -> bool + Sync,
    progress: impl Fn(u32),
    preview: impl FnMut(Tree),
) -> Result<Tree, String> {
    let mut tree = read_tree(drive, &cancelled, progress, preview)?;
    if cancelled() {
        return Err(io::Error::from(io::ErrorKind::Interrupted).to_string());
    }
    tree.finish()?;
    Ok(tree)
}

pub fn read_tree(
    drive: char,
    cancelled: impl Fn() -> bool + Sync,
    progress: impl Fn(u32),
    mut preview: impl FnMut(Tree),
) -> Result<Tree, String> {
    let (volume, vd, slots) = open_records(drive)?;
    let rs = vd.BytesPerFileRecordSegment as usize;
    let batch = (128 * 1024 / rs).max(1);
    let batches = slots.div_ceil(batch);
    let readers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(12)
        .min(batches);
    let mut volumes = vec![volume];
    for _ in 1..readers {
        let (handle, other, _) = open_records(drive)?;
        if other.VolumeSerialNumber != vd.VolumeSerialNumber
            || other.BytesPerFileRecordSegment != vd.BytesPerFileRecordSegment
        {
            return Err(invalid());
        }
        volumes.push(handle);
    }
    let cancelled = &cancelled;
    if cancelled() {
        return Err(io::Error::from(io::ErrorKind::Interrupted).to_string());
    }
    let mut tree = Tree::new(slots)?;
    thread::scope(|scope| -> Result<(), String> {
        let mut streams = Vec::with_capacity(readers);
        for (i, volume) in volumes.into_iter().enumerate() {
            let (free, buffers) = mpsc::sync_channel(2);
            let (send, ready) = mpsc::sync_channel(2);
            for _ in 0..2 {
                free.send(vec![0; (HEADER + rs) * batch]).unwrap();
            }
            streams.push((free, ready));
            thread::Builder::new()
                .spawn_scoped(scope, move || {
                    for k in (i..batches).step_by(readers) {
                        let Ok(mut buf) = buffers.recv() else { break };
                        if cancelled() {
                            break;
                        }
                        let start = k * batch;
                        let result = read(&volume, &mut buf, rs, start, start.saturating_add(batch).min(slots));
                        let failed = result.is_err();
                        if send.send(result.map(|used| (buf, used))).is_err() || failed {
                            break;
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }

        // Consume in slot order to preserve the original precedence of names
        // when attributes for one file are split across multiple records.
        for k in 0..batches {
            if cancelled() {
                return Err(io::Error::from(io::ErrorKind::Interrupted).to_string());
            }
            let (free, ready) = &streams[k % readers];
            let (buf, used) = ready.recv().map_err(|e| e.to_string())??;
            for out in buf[..used].rchunks_exact(HEADER + rs) {
                if let Some((base, record)) = parse_fixed(&out[HEADER..])
                    && base < slots as u64
                {
                    let id = if base == 0 {
                        rd(out, 0, 4).unwrap() as u32
                    } else {
                        base as u32
                    };
                    tree.insert(id, record)?;
                }
            }
            let _ = free.send(buf);
            let done = (k + 1).saturating_mul(batch).min(slots);
            if done == 32_768 && done < slots {
                preview(tree.prefix(done)?);
            }
            progress((100 * done as u64 / slots as u64) as u32);
        }
        Ok(())
    })?;
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_header_accepts_gaps_and_sequence_bits_but_requires_forward_progress() {
        let mut out = [0u8; HEADER];
        out[..8].copy_from_slice(&((7u64 << 48) | 18).to_le_bytes());
        out[8..].copy_from_slice(&1024u32.to_le_bytes());
        assert_eq!(check_header(&out, 1036, 20, 1024), Ok(18));
        assert!(check_header(&out, 1036, 17, 1024).is_err());
        assert!(check_header(&out, 1035, 20, 1024).is_err());
        assert!(check_header(&out, 524, 20, 512).is_err());
    }
}
