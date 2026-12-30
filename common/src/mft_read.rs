//! Raw reading of a volume's $MFT and of the names in its records.
use crate::{mft::{MASK, data_runs, fixup, rd}, mft_io, mft_plan, storage::{MediaKind, cached_volume_profile}, t, tf};
use std::{mem::size_of, ptr};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::{IO::DeviceIoControl, Ioctl::*}};

/// Where the file table of an open volume lies.
pub struct Table { runs: Vec<(u64, u64)>, cluster: u64, record: usize, bytes: u64, vol_bytes: u64, sector: u32, drive: char, seeks: bool, low_io_priority: bool }

impl Table {
    /// `h`: the volume, opened for reading.
    pub fn open(h: HANDLE, drive: char) -> Result<Self, String> {
        let mut vd: NTFS_VOLUME_DATA_BUFFER = unsafe { std::mem::zeroed() };
        let mut n = 0u32;
        let ok = unsafe { DeviceIoControl(h, FSCTL_GET_NTFS_VOLUME_DATA, ptr::null(), 0, &mut vd as *mut _ as _, size_of::<NTFS_VOLUME_DATA_BUFFER>() as u32, &mut n, ptr::null_mut()) };
        if ok == 0 { return Err(trf!("common_lib.is_not_ntfs_error", drive, unsafe { GetLastError() }, 0 = 0, 1 = 1)); }
        let (rs, cl) = (vd.BytesPerFileRecordSegment as usize, vd.BytesPerCluster as u64);
        if rs == 0 { return Err(tr!("common_lib.the_mft_record_size_is_zero").to_string()); }
        // Record 0 is $MFT itself: its data runs say where the whole table lives, then we read it in big chunks.
        let mut out = vec![0u8; 12 + rs];
        let inp = NTFS_FILE_RECORD_INPUT_BUFFER { FileReferenceNumber: 0 };
        let ok = unsafe { DeviceIoControl(h, FSCTL_GET_NTFS_FILE_RECORD, &inp as *const _ as _, size_of::<NTFS_FILE_RECORD_INPUT_BUFFER>() as u32, out.as_mut_ptr() as _, out.len() as u32, &mut n, ptr::null_mut()) };
        if ok == 0 { return Err(trf!("common_lib.cannot_read_the_mft_record_error", unsafe { GetLastError() }, 0 = 0)); }
        let rec0 = out[12..12 + rs].to_vec();
        // the ioctl already hands back a record with the fixups undone (raw reads below do not)
        let runs = data_runs(&rec0).ok_or_else(|| tr!("common_lib.no_data_runs_in_the_mft_record").to_string())?;
        if vd.MftValidDataLength <= 0 { return Err(tr!("common_lib.the_mft_valid_data_length_is_zero").to_string()); }
        let seeks = cached_volume_profile(drive).media == MediaKind::Hdd;
        let vol_bytes = (vd.NumberSectors.max(0) as u64).saturating_mul(u64::from(vd.BytesPerSector));
        Ok(Self { runs, cluster: cl, record: rs, bytes: vd.MftValidDataLength as u64, vol_bytes, sector: vd.BytesPerSector, drive, seeks, low_io_priority: false })
    }

    /// Preserves `IoPriorityHintVeryLow` on the dedicated HDD overlapped handle opened by [`Self::each`].
    pub fn with_low_io_priority(mut self) -> Self {
        self.low_io_priority = true;
        self
    }

    pub fn records(&self) -> usize { self.bytes as usize / self.record }

    /// `f(record number, raw record)` over the table as it is on the disk, fixups not undone. Returns how many bytes of it were
    /// out of reach: a table in very many pieces keeps the places of some of them outside its first record.
    ///
    /// On seek-penalty volumes, this opens a dedicated `FILE_FLAG_OVERLAPPED | FILE_FLAG_NO_BUFFERING` handle on `self.drive`
    /// (bypassing `h` and the Windows file-system cache) and delivers records in ascending LCN order with their original VCN
    /// `record_id`. If planning fails, a chunk would cross the end of the volume, the unbuffered handle cannot be opened, or
    /// the first overlapped read fails before emitting any record, it falls back cleanly to the synchronous VCN reader on `h`.
    /// Mid-stream I/O errors after records have already been delivered to `f` are returned directly.
    pub fn each(&self, h: HANDLE, mut f: impl FnMut(u32, &mut [u8])) -> Result<u64, String> {
        if self.seeks && mft_plan::can_reorder_lcn(self.cluster, self.record) && mft_plan::sector_compatible(self.sector)
            && let Ok(plan) = mft_plan::build_plan(
                &self.runs, self.cluster, self.record, self.bytes, true,
                mft_plan::HDD_CHUNK_BYTES, mft_plan::MAX_COALESCE_GAP, mft_plan::ALIGN,
            )
            && (self.vol_bytes == 0 || plan.chunks.iter().all(|c| c.aligned_offset.saturating_add(c.aligned_len as u64) <= self.vol_bytes))
            && let Some(vol) = mft_io::open_overlapped_no_buffering(self.drive, self.low_io_priority)
        {
            match mft_io::read_plan_overlapped(vol, &plan, self.record, mft_plan::HDD_CHUNK_BYTES, &mut f) {
                Ok(()) => return Ok(plan.left),
                Err(e) if !e.emitted => {} // no record delivered yet: safe to fall back to synchronous VCN reader
                Err(e) => return Err(read_err(e.pos as i64, e.code)),
            }
        }
        self.each_sync_vcn(h, f)
    }

    fn each_sync_vcn(&self, h: HANDLE, mut f: impl FnMut(u32, &mut [u8])) -> Result<u64, String> {
        let (rs, mut left) = (self.record, self.bytes);
        let (mut idx, mut buf) = (0u32, vec![0u8; 4 << 20]);
        for &(lcn, clusters) in &self.runs {
            let mut len = clusters.saturating_mul(self.cluster).min(left);
            left -= len;
            if lcn == 0 { idx += (len / rs as u64) as u32; continue; } // sparse hole
            let mut pos = run_byte_offset(lcn, self.cluster, len).ok_or_else(overflow_err)?;
            while len > 0 {
                let want = len.min(buf.len() as u64) as usize;
                let mut got = 0u32;
                let ok = unsafe { SetFilePointerEx(h, pos, ptr::null_mut(), FILE_BEGIN) != 0 && ReadFile(h, buf.as_mut_ptr() as _, want as u32, &mut got, ptr::null_mut()) != 0 };
                if !ok || got as usize != want { return Err(read_err(pos, unsafe { GetLastError() })); }
                for c in buf[..want].chunks_exact_mut(rs) {
                    f(idx, c);
                    idx += 1;
                }
                pos += want as i64;
                len -= want as u64;
            }
        }
        Ok(left)
    }
}

fn overflow_err() -> String {
    tr!("common_lib.mft_data_run_byte_offset_overflow").to_string()
}

fn read_err(pos: i64, code: u32) -> String {
    trf!("common_lib.reading_the_mft_failed_at_byte_error", pos, code, 0 = 0, 1 = 1)
}

fn run_byte_offset(lcn: u64, cl: u64, len: u64) -> Option<i64> {
    let pos = i64::try_from(lcn.checked_mul(cl)?).ok()?;
    pos.checked_add(i64::try_from(len).ok()?)?;
    Some(pos)
}

/// (parent reference, namespace, UTF-16 name) of a whole resident $FILE_NAME attribute; namespace 2 = only the 8.3 name.
pub(crate) fn file_name(attr: &[u8]) -> Option<(u64, u64, &[u8])> {
    if rd(attr, 0, 4)? != 0x30 || rd(attr, 8, 1)? != 0 { return None; }
    let (at, len) = (rd(attr, 0x14, 2)? as usize, rd(attr, 0x10, 4)? as usize);
    let v = attr.get(at..at.checked_add(len)?.min(attr.len()))?;
    Some((rd(v, 0, 8)?, rd(v, 0x41, 1)?, v.get(0x42..0x42 + 2 * rd(v, 0x40, 1)? as usize)?))
}

pub(crate) fn text(utf16: &[u8]) -> String {
    let units: Vec<u16> = utf16.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    String::from_utf16_lossy(&units)
}

/// (file reference, names with their parents) of a record that can hold a second name of its file (a hard link): one of a file
/// with several, or an extension record. None: any other. No names at all: the record was read while it was being written.
pub fn linked_names(b: &mut [u8], rec: u32) -> Option<(u64, Option<Vec<(u64, String)>>)> {
    if b.get(..4)? != b"FILE" || rd(b, 0x16, 2)? & 1 == 0 { return None; }
    let base = rd(b, 0x20, 8)?;
    if base == 0 && rd(b, 0x12, 2)? < 2 { return None; }
    // the header lies before the first fixup
    let file = if base == 0 { u64::from(rec) | rd(b, 0x10, 2)? << 48 } else { base };
    if fixup(b).is_none() { return Some((file, None)); }
    let used = (rd(b, 0x18, 4)? as usize).min(b.len());
    let (mut o, mut names) = (rd(b, 0x14, 2)? as usize, vec![]);
    while let (Some(ty), Some(len)) = (rd(b, o, 4), rd(b, o + 4, 4)) {
        let end = o + len as usize;
        if ty == 0xFFFF_FFFF || len == 0 || end > used { break; }
        if let Some((parent, ns, name)) = file_name(&b[o..end]) && ns != 2 { names.push((parent & MASK, text(name))); }
        o = end;
    }
    Some((file, Some(names)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 KB record with these names (parent, namespace, name).
    fn record(seq: u16, links: u16, base: u64, names: &[(u64, u8, &str)]) -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        b[..4].copy_from_slice(b"FILE");
        b[4..6].copy_from_slice(&0x30u16.to_le_bytes());
        b[6..8].copy_from_slice(&3u16.to_le_bytes()); // two sectors
        b[0x10..0x12].copy_from_slice(&seq.to_le_bytes());
        b[0x12..0x14].copy_from_slice(&links.to_le_bytes());
        b[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        b[0x16] = 1; // in use
        b[0x20..0x28].copy_from_slice(&base.to_le_bytes());
        let mut o = 0x38;
        for (parent, ns, name) in names {
            let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let len = (0x18 + 0x42 + units.len()).next_multiple_of(8);
            b[o..o + 4].copy_from_slice(&0x30u32.to_le_bytes());
            b[o + 4..o + 8].copy_from_slice(&(len as u32).to_le_bytes());
            b[o + 0x10..o + 0x14].copy_from_slice(&(0x42 + units.len() as u32).to_le_bytes());
            b[o + 0x14] = 0x18;
            let v = o + 0x18;
            b[v..v + 8].copy_from_slice(&parent.to_le_bytes());
            b[v + 0x40] = (units.len() / 2) as u8;
            b[v + 0x41] = *ns;
            b[v + 0x42..v + 0x42 + units.len()].copy_from_slice(&units);
            o += len;
        }
        b[o..o + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        b[0x18..0x1C].copy_from_slice(&(o as u32 + 8).to_le_bytes());
        b
    }

    #[test]
    fn a_record_gives_every_name_but_the_short_ones() {
        let parent = |p: u64| (7 << 48) | p; // with a sequence number up top
        let mut b = record(3, 3, 0, &[(parent(40), 1, "notepad.exe"), (parent(41), 2, "NOTEPA~1.EXE"), (parent(41), 0, "блокнот.exe")]);
        assert_eq!(linked_names(&mut b, 9), Some(((3 << 48) | 9, Some(vec![(40, "notepad.exe".into()), (41, "блокнот.exe".into())]))));
        // an extension record: the names belong to its base record
        let mut b = record(1, 0, (5 << 48) | 77, &[(40, 1, "x")]);
        assert_eq!(linked_names(&mut b, 9), Some(((5 << 48) | 77, Some(vec![(40, "x".into())]))));
    }

    #[test]
    fn single_unused_torn_and_damaged_records() {
        assert_eq!(linked_names(&mut record(3, 1, 0, &[(40, 1, "one")]), 9), None, "one name: the index has it");
        let mut unused = record(3, 2, 0, &[(40, 1, "one")]);
        unused[0x16] = 0;
        assert_eq!(linked_names(&mut unused, 9), None);
        let mut torn = record(3, 2, 0, &[(40, 1, "one")]);
        torn[1022] = 1; // the second sector is of another write
        assert_eq!(linked_names(&mut torn, 9), Some(((3 << 48) | 9, None)));
        let mut long = record(3, 2, 0, &[(40, 1, "one")]);
        long[0x38 + 0x18 + 0x40] = 200; // longer than its attribute
        assert_eq!(linked_names(&mut long, 9), Some(((3 << 48) | 9, Some(vec![]))));
        assert_eq!(linked_names(&mut [0; 1024], 9), None);
        assert_eq!(linked_names(&mut [], 9), None);
    }

    #[test]
    fn run_byte_offset_checks_multiplication_and_i64_bounds() {
        assert_eq!(run_byte_offset(16, 4096, 8192), Some(65536));
        // lcn * cl overflows u64
        assert_eq!(run_byte_offset(u64::MAX, 4096, 4096), None);
        // lcn * cl fits in u64 but exceeds i64::MAX
        assert_eq!(run_byte_offset((i64::MAX as u64 / 4096) + 1, 4096, 0), None);
        // pos fits in i64, but pos + len overflows i64
        assert_eq!(run_byte_offset(i64::MAX as u64, 1, 1), None);
        assert_eq!(run_byte_offset(i64::MAX as u64 - 4096, 1, 4096), Some(i64::MAX - 4096));
    }
}
