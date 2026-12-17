//! NTFS file-record queries use the filesystem cache. Opening a raw volume for
//! read access can force a system-wide wait for dirty data on that volume.
//! Each reader has its own synchronous handle and at most two batches in flight.
use super::Tree;
use std::{
    os::windows::io::{AsRawHandle, OwnedHandle},
    sync::{atomic::{AtomicUsize, Ordering}, mpsc},
    thread,
};
use windows_sys::Win32::{Foundation::GetLastError, Storage::FileSystem::FILE_READ_EA, System::{IO::DeviceIoControl, Ioctl::*}};
use winrust_common::{t, tf};
use winrust_common::mft::{MASK, open_volume, parse_fixed, rd};

const HEADER: usize = 12; // NTFS_FILE_RECORD_OUTPUT_BUFFER.FileRecordBuffer

fn invalid() -> String {
    t!("Некорректная запись или параметры тома NTFS", "Invalid NTFS record or volume geometry").to_string()
}

fn interrupted() -> String {
    t!("Сканирование отменено", "Scan cancelled").to_string()
}

fn geometry(rs: usize, cluster: u64, bytes: i64) -> Option<usize> {
    if !rs.is_power_of_two() || !(512..=65536).contains(&rs) || !cluster.is_power_of_two() || bytes <= 0 {
        return None;
    }
    let bytes = usize::try_from(bytes).ok()?;
    let slots = bytes / rs;
    (bytes.is_multiple_of(rs) && slots > super::ROOT as usize && slots < u32::MAX as usize).then_some(slots)
}

fn open_records(drive: char) -> Result<(OwnedHandle, NTFS_VOLUME_DATA_BUFFER, usize), String> {
    let (volume, vd) = open_volume(drive, FILE_READ_EA)?;
    let (rs, cl) = (vd.BytesPerFileRecordSegment as usize, vd.BytesPerCluster as u64);
    let slots = geometry(rs, cl, vd.MftValidDataLength).ok_or_else(invalid)?;
    Ok((volume, vd, slots))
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
fn read(buf: &mut [u8], rs: usize, start: usize, mut end: usize, cancelled: &impl Fn() -> bool,
        mut query: impl FnMut(i64, &mut [u8]) -> Result<usize, String>) -> Result<usize, String> {
    let mut used = 0;
    for out in buf.chunks_exact_mut(HEADER + rs) {
        if end == start {
            break;
        }
        if cancelled() { return Err(interrupted()); }
        let returned = query((end - 1) as i64, out)?;
        let id = check_header(out, returned, end - 1, rs)?;
        if id < start {
            break;
        }
        end = id;
        used += out.len();
    }
    Ok(used)
}

fn query_record(volume: &OwnedHandle, requested: i64, out: &mut [u8]) -> Result<usize, String> {
    let mut returned = 0;
    // SAFETY: synchronous call with a live handle, one 64-bit file reference
    // and a writable record buffer. read() validates every returned header.
    let ok = unsafe {
        DeviceIoControl(volume.as_raw_handle(), FSCTL_GET_NTFS_FILE_RECORD,
            (&requested as *const i64).cast(), 8, out.as_mut_ptr().cast(), out.len() as u32,
            &mut returned, std::ptr::null_mut())
    };
    if ok == 0 {
        let error = unsafe { GetLastError() };
        return Err(tf!("Ошибка чтения записи MFT, код {0}", "Cannot read MFT record, error {0}", error));
    }
    Ok(returned as usize)
}

pub fn scan(
    drive: char,
    cancelled: impl Fn() -> bool + Sync,
    progress: impl Fn(u32),
    preview: Option<impl FnOnce(Tree)>,
) -> Result<Tree, String> {
    let mut tree = read_tree(drive, &cancelled, progress, preview)?;
    if cancelled() {
        return Err(interrupted());
    }
    tree.finish()?;
    Ok(tree)
}

pub fn read_tree(
    drive: char,
    cancelled: impl Fn() -> bool + Sync,
    progress: impl Fn(u32),
    mut preview: Option<impl FnOnce(Tree)>,
) -> Result<Tree, String> {
    if cancelled() { return Err(interrupted()); }
    let (volume, vd, slots) = open_records(drive)?;
    let rs = vd.BytesPerFileRecordSegment as usize;
    let batch = (256 * 1024 / rs).max(1);
    let batches = slots.div_ceil(batch);
    let readers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(12)
        .min(batches);
    let mut volumes = vec![volume];
    for _ in 1..readers {
        if cancelled() { return Err(interrupted()); }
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
        return Err(interrupted());
    }
    let next = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<Tree, String> {
        // A busy reader must not stall every subsequent stripe. Claim a batch
        // only after acquiring a buffer, so the reorder queue stays bounded.
        let next = &next;
        let (send, ready) = mpsc::channel();
        let mut streams = Vec::with_capacity(readers);
        for (i, volume) in volumes.into_iter().enumerate() {
            if cancelled() { return Err(interrupted()); }
            let (free, buffers) = mpsc::sync_channel(2);
            let send = send.clone();
            for _ in 0..2 {
                free.send(vec![0; (HEADER + rs) * batch]).unwrap();
            }
            streams.push(free);
            thread::Builder::new()
                .spawn_scoped(scope, move || {
                    for mut buf in buffers {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= batches { break; }
                        let start = k * batch;
                        let result = read(&mut buf, rs, start, start.saturating_add(batch).min(slots), cancelled,
                            |id, out| query_record(&volume, id, out));
                        let failed = result.is_err();
                        if send.send(result.map(|used| (k, i, buf, used))).is_err() || failed {
                            break;
                        }
                    }
                })
                .map_err(|e| tf!("Не удалось запустить поток чтения MFT: {0}", "Could not start MFT reader: {0}", e))?;
        }

        drop(send);
        let mut waiting = std::collections::BTreeMap::new();
        // Start I/O before touching the pages of the slot table.
        let mut tree = Tree::new(slots)?;
        // Consume in slot order to preserve the original precedence of names
        // when attributes for one file are split across multiple records.
        for k in 0..batches {
            if cancelled() {
                return Err(interrupted());
            }
            let (reader, buf, used) = loop {
                if let Some(result) = waiting.remove(&k) { break result; }
                let (seq, reader, buf, used) = ready.recv().map_err(|_| t!("Поток чтения MFT завершился", "MFT reader stopped").to_string())??;
                if seq == k { break (reader, buf, used); }
                waiting.insert(seq, (reader, buf, used));
            };
            let done = (k + 1).saturating_mul(batch).min(slots);
            tree.ensure_slots(done);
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
            let _ = streams[reader].send(buf);
            if done == super::tree::PREVIEW_SLOTS && done < slots && let Some(send) = preview.take() {
                send(tree.prefix(done)?);
            }
            progress((100 * done as u64 / slots as u64) as u32);
        }
        Ok(tree)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_stops_before_open_and_between_two_queries() {
        let result = read_tree('?', || true, |_| panic!(), None::<fn(Tree)>);
        assert_eq!(result.err(), Some(interrupted()));
        let count = std::cell::Cell::new(0);
        let mut buf = [0u8; (HEADER + 512) * 4];
        let used = read(&mut buf, 512, 0, 4, &|| count.get() == 1, |id, out| {
            count.set(count.get() + 1);
            out[..8].copy_from_slice(&id.to_le_bytes());
            out[8..HEADER].copy_from_slice(&512u32.to_le_bytes());
            Ok(out.len())
        });
        assert_eq!(used, Err(interrupted()));
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn invalid_geometry_is_rejected_before_allocation() {
        assert_eq!(geometry(1024, 4096, 32768), Some(32));
        for args in [(0, 4096, 32768), (1024, 0, 32768), (1024, 4096, -1), (1024, 4096, 32769)] {
            assert!(geometry(args.0, args.1, args.2).is_none());
        }
    }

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
