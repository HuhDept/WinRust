//! Double-buffered OVERLAPPED + FILE_FLAG_NO_BUFFERING reader for NTFS $MFT plans on seek-penalty volumes.
use crate::{mft::Volume, mft_plan::{ALIGN, ReadPlan}};
use std::{alloc::{Layout, alloc_zeroed, dealloc}, mem::size_of, ptr};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::{IO::{CancelIo, CancelIoEx, GetOverlappedResult, OVERLAPPED}, Threading::{CreateEventW, ResetEvent}}};

/// 4096-byte aligned buffer required by `FILE_FLAG_NO_BUFFERING`.
pub(crate) struct AlignedBuf {
    ptr: *mut u8,
    layout: Layout,
}

impl AlignedBuf {
    pub(crate) fn new(len: usize) -> Option<Self> {
        if len == 0 || !len.is_multiple_of(ALIGN) { return None; }
        let layout = Layout::from_size_align(len, ALIGN).ok()?;
        let ptr = unsafe { alloc_zeroed(layout) };
        if ptr.is_null() { return None; }
        Some(Self { ptr, layout })
    }

    pub(crate) fn len(&self) -> usize { self.layout.size() }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut u8 { self.ptr }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.layout.size()) }
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        unsafe { dealloc(self.ptr, self.layout) };
    }
}

/// Win32 requires `FILE_IO_PRIORITY_HINT_INFO` to be 8-byte aligned even though its size is 4 bytes.
#[repr(C, align(8))]
struct AlignedIoPriorityHint(FILE_IO_PRIORITY_HINT_INFO);

/// Best-effort hint lowering disk I/O priority to `IoPriorityHintVeryLow` on background handles.
pub(crate) fn set_very_low_io_priority(h: HANDLE) -> bool {
    if h.is_null() || h == INVALID_HANDLE_VALUE { return false; }
    let hint = AlignedIoPriorityHint(FILE_IO_PRIORITY_HINT_INFO { PriorityHint: IoPriorityHintVeryLow });
    let ok = unsafe {
        SetFileInformationByHandle(
            h,
            FileIoPriorityHintInfo,
            (&hint.0 as *const FILE_IO_PRIORITY_HINT_INFO).cast(),
            size_of::<FILE_IO_PRIORITY_HINT_INFO>() as u32,
        )
    };
    ok != 0
}

/// Opens a dedicated volume handle for unbuffered asynchronous reads (QD=2).
/// When `low_io_priority` is true, applies best-effort `IoPriorityHintVeryLow` to match the caller's background handle.
pub(crate) fn open_overlapped_no_buffering(drive: char, low_io_priority: bool) -> Option<Volume> {
    let path: Vec<u16> = format!("\\\\.\\{drive}:").encode_utf16().chain([0]).collect();
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED | FILE_FLAG_NO_BUFFERING,
            ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE { return None; }
    if low_io_priority {
        let _ = set_very_low_io_priority(h);
    }
    Some(Volume(h))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadIoError {
    pub(crate) pos: u64,
    pub(crate) code: u32,
    pub(crate) emitted: bool,
}

/// Pinned heap OVERLAPPED + manual-reset event + aligned buffer. Never moved while I/O is in flight.
struct Slot {
    ov: Box<OVERLAPPED>,
    event: HANDLE,
    buf: AlignedBuf,
    in_flight: bool,
    sync_got: Option<u32>,
    chunk_idx: usize,
}

impl Slot {
    fn new(buf_cap: usize) -> Result<Self, ReadIoError> {
        let buf = AlignedBuf::new(buf_cap).ok_or(ReadIoError { pos: 0, code: ERROR_NOT_ENOUGH_MEMORY, emitted: false })?;
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            return Err(ReadIoError { pos: 0, code: unsafe { GetLastError() }, emitted: false });
        }
        Ok(Self { ov: Box::new(unsafe { std::mem::zeroed() }), event, buf, in_flight: false, sync_got: None, chunk_idx: 0 })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if !self.event.is_null() {
            unsafe { CloseHandle(self.event) };
        }
    }
}

/// Guarantees all in-flight kernel DMA is cancelled and awaited before freeing any buffer or closing the handle.
struct IoPipeline {
    h: Volume,
    slots: [Option<Slot>; 2],
}

impl IoPipeline {
    fn new(h: Volume, buf_cap: usize) -> Result<Self, ReadIoError> {
        let s0 = Slot::new(buf_cap)?;
        let s1 = Slot::new(buf_cap)?;
        Ok(Self { h, slots: [Some(s0), Some(s1)] })
    }

    fn issue(&mut self, slot_idx: usize, chunk_idx: usize, offset: u64, len: usize) -> Result<(), ReadIoError> {
        let slot = self.slots[slot_idx].as_mut().ok_or(ReadIoError { pos: offset, code: ERROR_INVALID_HANDLE, emitted: false })?;
        if len > slot.buf.len() || !offset.is_multiple_of(ALIGN as u64) || !len.is_multiple_of(ALIGN) {
            return Err(ReadIoError { pos: offset, code: ERROR_INVALID_PARAMETER, emitted: false });
        }
        let len_u32 = u32::try_from(len).map_err(|_| ReadIoError { pos: offset, code: ERROR_INVALID_PARAMETER, emitted: false })?;

        *slot.ov = unsafe { std::mem::zeroed() };
        slot.ov.Anonymous.Anonymous.Offset = offset as u32;
        slot.ov.Anonymous.Anonymous.OffsetHigh = (offset >> 32) as u32;
        slot.ov.hEvent = slot.event;
        slot.chunk_idx = chunk_idx;
        slot.sync_got = None;
        slot.in_flight = false;

        if unsafe { ResetEvent(slot.event) } == 0 {
            return Err(ReadIoError { pos: offset, code: unsafe { GetLastError() }, emitted: false });
        }

        let mut got = 0u32;
        let ok = unsafe { ReadFile(self.h.0, slot.buf.as_mut_ptr() as _, len_u32, &mut got, slot.ov.as_mut()) };
        if ok != 0 {
            slot.sync_got = Some(got);
            Ok(())
        } else {
            let err = unsafe { GetLastError() };
            if err == ERROR_IO_PENDING {
                slot.in_flight = true;
                Ok(())
            } else {
                Err(ReadIoError { pos: offset, code: err, emitted: false })
            }
        }
    }

    fn complete(&mut self, slot_idx: usize, offset: u64) -> Result<usize, ReadIoError> {
        let slot = self.slots[slot_idx].as_mut().ok_or(ReadIoError { pos: offset, code: ERROR_INVALID_HANDLE, emitted: false })?;
        if let Some(got) = slot.sync_got.take() {
            return Ok(got as usize);
        }
        let mut got = 0u32;
        let ok = unsafe { GetOverlappedResult(self.h.0, slot.ov.as_mut(), &mut got, 1) };
        slot.in_flight = false;
        if ok == 0 {
            return Err(ReadIoError { pos: offset, code: unsafe { GetLastError() }, emitted: false });
        }
        Ok(got as usize)
    }
}

impl Drop for IoPipeline {
    fn drop(&mut self) {
        // Cancel and await every in-flight slot BEFORE any Slot (AlignedBuf / Box<OVERLAPPED> / event) or Volume handle drops.
        for opt in &mut self.slots {
            let need_leak = if let Some(slot) = opt.as_mut() && slot.in_flight {
                let cancelled = unsafe { CancelIoEx(self.h.0, slot.ov.as_mut()) };
                if cancelled == 0 && unsafe { GetLastError() } != ERROR_NOT_FOUND {
                    unsafe { CancelIo(self.h.0) };
                }
                let mut got = 0u32;
                let ok = unsafe { GetOverlappedResult(self.h.0, slot.ov.as_mut(), &mut got, 1) };
                slot.in_flight = false;
                if ok == 0 {
                    let err = unsafe { GetLastError() };
                    err != ERROR_OPERATION_ABORTED && err != ERROR_HANDLE_EOF
                } else {
                    false
                }
            } else {
                false
            };
            if need_leak && let Some(mut slot) = opt.take() {
                if !slot.event.is_null() {
                    unsafe { CloseHandle(slot.event) };
                    slot.event = ptr::null_mut();
                }
                // Kernel I/O status is uncertain: leak buffer + OVERLAPPED rather than risking DMA into freed memory.
                std::mem::forget(slot);
            } else {
                drop(opt.take());
            }
        }
    }
}

/// Executes `plan` with QD=2 overlapped unbuffered reads and feeds every raw record `(record_id, slice)` to `f`.
pub(crate) fn read_plan_overlapped(
    vol: Volume,
    plan: &ReadPlan,
    record: usize,
    buf_cap: usize,
    f: &mut impl FnMut(u32, &mut [u8]),
) -> Result<(), ReadIoError> {
    if plan.chunks.is_empty() { return Ok(()); }
    let mut pipe = IoPipeline::new(vol, buf_cap)?;
    let total = plan.chunks.len();
    let initial = total.min(2);
    for i in 0..initial {
        let c = &plan.chunks[i];
        pipe.issue(i, i, c.aligned_offset, c.aligned_len)?;
    }

    let mut next_issue = initial;
    let mut completed = 0usize;
    let mut cur_slot = 0usize;
    let mut emitted = false;
    while completed < total {
        let chunk_idx = pipe.slots[cur_slot].as_ref().map_or(0, |s| s.chunk_idx);
        let chunk = &plan.chunks[chunk_idx];
        let got = pipe.complete(cur_slot, chunk.aligned_offset).map_err(|mut e| { e.emitted = emitted; e })?;

        // Validate every slice falls within the bytes actually transferred before touching the buffer.
        for s in &chunk.slices {
            let end = s.buf_offset.checked_add(s.len).ok_or(ReadIoError { pos: chunk.aligned_offset, code: ERROR_HANDLE_EOF, emitted })?;
            let buf_len = pipe.slots[cur_slot].as_ref().map_or(0, |slot| slot.buf.len());
            if end > got || end > buf_len {
                return Err(ReadIoError { pos: chunk.aligned_offset, code: ERROR_HANDLE_EOF, emitted });
            }
        }

        if let Some(slot) = pipe.slots[cur_slot].as_mut() {
            let buf = slot.buf.as_mut_slice();
            for s in &chunk.slices {
                for (idx, rec) in (s.first_record..).zip(buf[s.buf_offset..s.buf_offset + s.len].chunks_exact_mut(record)) {
                    f(idx, rec);
                    emitted = true;
                }
            }
        }

        completed += 1;
        if next_issue < total {
            let c = &plan.chunks[next_issue];
            pipe.issue(cur_slot, next_issue, c.aligned_offset, c.aligned_len).map_err(|mut e| { e.emitted = emitted; e })?;
            next_issue += 1;
        }
        cur_slot ^= 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mft_plan::{MAX_COALESCE_GAP, build_plan};
    use std::collections::BTreeMap;
    use std::os::windows::ffi::OsStrExt;

    #[test]
    fn aligned_buf_is_4096_aligned_and_rejects_bad_sizes() {
        assert!(AlignedBuf::new(0).is_none());
        assert!(AlignedBuf::new(1024).is_none());
        assert!(AlignedBuf::new(4097).is_none());
        let mut b = AlignedBuf::new(8192).expect("8 KiB aligned buffer");
        assert_eq!(b.len(), 8192);
        assert_eq!(b.as_mut_ptr() as usize % ALIGN, 0);
        assert!(b.as_mut_slice().iter().all(|&x| x == 0));
    }

    #[test]
    fn read_plan_overlapped_reads_temp_file_with_qd2_and_no_buffering() {
        let cluster = 4096u64;
        let record = 1024usize;
        let path = std::env::temp_dir().join(format!("winrust-mft-io-qd2-{}.bin", std::process::id()));
        // 120 clusters (480 KiB), multiple runs out of order with both coalesced and split gaps
        let mut disk = vec![0xA5u8; 120 * cluster as usize];
        let runs = [(90, 2), (0, 1), (10, 2), (14, 1), (60, 2)];
        // Write unique record markers at each physical cluster
        for &(lcn, cnt) in &runs {
            if lcn == 0 { continue; }
            for c in 0..cnt {
                for r in 0..4u64 {
                    let off = ((lcn + c) * cluster + r * record as u64) as usize;
                    disk[off..off + 4].copy_from_slice(b"FILE");
                    disk[off + 8..off + 16].copy_from_slice(&lcn.to_le_bytes());
                    disk[off + 16..off + 24].copy_from_slice(&(c * 4 + r).to_le_bytes());
                }
            }
        }
        std::fs::write(&path, &disk).unwrap();

        let wpath: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let h = unsafe {
            CreateFileW(wpath.as_ptr(), GENERIC_READ, FILE_SHARE_READ, ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED | FILE_FLAG_NO_BUFFERING, ptr::null_mut())
        };
        assert_ne!(h, INVALID_HANDLE_VALUE);

        let plan = build_plan(&runs, cluster, record, 8 * cluster, true, 16384, MAX_COALESCE_GAP, ALIGN).unwrap();
        assert!(plan.chunks.len() >= 3, "need >=3 chunks to exercise QD=2 pipeline, got {}", plan.chunks.len());

        let mut got = BTreeMap::new();
        read_plan_overlapped(Volume(h), &plan, record, 16384, &mut |idx, rec| {
            assert_eq!(&rec[..4], b"FILE", "gap sentinel bytes must never reach callback");
            let lcn = u64::from_le_bytes(rec[8..16].try_into().unwrap());
            let sub = u64::from_le_bytes(rec[16..24].try_into().unwrap());
            got.insert(idx, (lcn, sub));
        }).unwrap();

        let _ = std::fs::remove_file(&path);

        // Verify exact record_id -> (lcn, sub) parity with VCN order:
        // VCN 0..2 -> LCN 90 (ids 0..8)
        // VCN 2..3 -> sparse (ids 8..12 skipped)
        // VCN 3..5 -> LCN 10 (ids 12..20)
        // VCN 5..6 -> LCN 14 (ids 20..24)
        // VCN 6..8 -> LCN 60 (ids 24..32)
        assert_eq!(got.len(), 28);
        for i in 0..8u32 { assert_eq!(got[&i], (90, i as u64)); }
        for i in 8..12u32 { assert!(!got.contains_key(&i)); }
        for i in 0..8u32 { assert_eq!(got[&(12 + i)], (10, i as u64)); }
        for i in 0..4u32 { assert_eq!(got[&(20 + i)], (14, i as u64)); }
        for i in 0..8u32 { assert_eq!(got[&(24 + i)], (60, i as u64)); }
    }

    #[test]
    fn read_plan_overlapped_reports_eof_before_emit_for_fallback() {
        let cluster = 4096u64;
        let record = 1024usize;
        let path = std::env::temp_dir().join(format!("winrust-mft-io-eof-{}.bin", std::process::id()));
        std::fs::write(&path, vec![0u8; 4 * cluster as usize]).unwrap();

        let wpath: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let h = unsafe {
            CreateFileW(wpath.as_ptr(), GENERIC_READ, FILE_SHARE_READ, ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED | FILE_FLAG_NO_BUFFERING, ptr::null_mut())
        };
        assert_ne!(h, INVALID_HANDLE_VALUE);

        // Plan points past EOF (LCN 20 on a 4-cluster file): must fail with emitted=false so Table::each falls back cleanly.
        let plan = build_plan(&[(20, 2)], cluster, record, 2 * cluster, true, 16384, MAX_COALESCE_GAP, ALIGN).unwrap();
        let mut called = 0usize;
        let err = read_plan_overlapped(Volume(h), &plan, record, 16384, &mut |_, _| called += 1).unwrap_err();
        let _ = std::fs::remove_file(&path);

        assert_eq!(called, 0);
        assert!(!err.emitted);
        assert!(crate::mft_plan::sector_compatible(512));
        assert!(crate::mft_plan::sector_compatible(4096));
        assert!(!crate::mft_plan::sector_compatible(0));
        assert!(!crate::mft_plan::sector_compatible(3000));
    }

    #[test]
    fn set_very_low_io_priority_succeeds_on_file_handle_and_rejects_invalid() {
        assert!(!set_very_low_io_priority(ptr::null_mut()));
        assert!(!set_very_low_io_priority(INVALID_HANDLE_VALUE));
        assert!(std::mem::align_of::<AlignedIoPriorityHint>() >= 8);
        assert_eq!(size_of::<FILE_IO_PRIORITY_HINT_INFO>(), 4);
        let path = std::env::temp_dir().join(format!("winrust-mft-io-prio-{}.bin", std::process::id()));
        std::fs::write(&path, b"x").unwrap();
        let wpath: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let h = unsafe {
            CreateFileW(wpath.as_ptr(), GENERIC_READ, FILE_SHARE_READ, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut())
        };
        assert_ne!(h, INVALID_HANDLE_VALUE);
        let vol = Volume(h);
        assert!(set_very_low_io_priority(vol.0));
        drop(vol);
        let _ = std::fs::remove_file(&path);
    }
}
