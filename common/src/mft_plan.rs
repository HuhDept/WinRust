//! Pure planning for NTFS $MFT reads: VCN-to-LCN sorting on HDDs, small-gap coalescing, and 4 KiB alignment.
//! Kept free of Windows API calls so every invariant can be unit-tested directly.

/// 4 KiB sector alignment required by `FILE_FLAG_NO_BUFFERING` on both 512e and 4Kn drives.
pub(crate) const ALIGN: usize = 4096;
/// Coalesce gaps up to 128 KiB: reading 128 KiB sequentially (~1 ms at ~120 MB/s) is cheaper than an HDD seek (~4-12 ms).
pub(crate) const MAX_COALESCE_GAP: u64 = 128 << 10;
/// 2 MiB per slot * 2 QD slots = 4 MiB total RAM, matching the synchronous reader's 4 MiB buffer while keeping two reads in flight.
pub(crate) const HDD_CHUNK_BYTES: usize = 2 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChunkSlice {
    pub(crate) buf_offset: usize,
    pub(crate) len: usize,
    pub(crate) first_record: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadChunk {
    pub(crate) aligned_offset: u64,
    pub(crate) aligned_len: usize,
    pub(crate) slices: Vec<ChunkSlice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadPlan {
    pub(crate) chunks: Vec<ReadChunk>,
    pub(crate) left: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanError {
    OffsetOverflow,
    UnsupportedGeometry,
}

#[derive(Clone, Copy, Debug)]
struct RunExtent {
    disk_offset: u64,
    len: u64,
    first_record: u32,
}

/// True when `sector` is non-zero and `ALIGN` (4096) is an exact multiple of `sector`, as `FILE_FLAG_NO_BUFFERING` requires.
pub(crate) fn sector_compatible(sector: u32) -> bool {
    sector > 0 && (ALIGN as u32).is_multiple_of(sector)
}

/// LCN reordering is only safe when a single MFT record can never straddle two non-contiguous clusters.
pub(crate) fn can_reorder_lcn(cluster: u64, record: usize) -> bool {
    let rs = record as u64;
    record > 0 && cluster >= rs && cluster.is_multiple_of(rs)
}

fn align_down(v: u64, align: u64) -> u64 {
    v & !(align - 1)
}

fn align_up(v: u64, align: u64) -> Option<u64> {
    let rem = v % align;
    if rem == 0 { Some(v) } else { v.checked_add(align - rem) }
}

/// Builds an aligned read plan from `$MFT` data runs `(lcn, clusters)`.
///
/// Truncates to `valid_bytes` and assigns `first_record` in VCN order *before* optional LCN sorting,
/// so every emitted `record_id` matches sequential VCN reading identically.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_plan(
    runs: &[(u64, u64)],
    cluster: u64,
    record: usize,
    valid_bytes: u64,
    sort_by_lcn: bool,
    max_chunk_bytes: usize,
    max_gap: u64,
    align: usize,
) -> Result<ReadPlan, PlanError> {
    if record == 0 || align == 0 || !align.is_power_of_two() || !max_chunk_bytes.is_multiple_of(align) || max_chunk_bytes < align.saturating_add(record) {
        return Err(PlanError::UnsupportedGeometry);
    }
    if sort_by_lcn && !can_reorder_lcn(cluster, record) {
        return Err(PlanError::UnsupportedGeometry);
    }

    let rs = record as u64;
    let align_u64 = align as u64;
    let max_chunk_u64 = max_chunk_bytes as u64;

    // Step 1: Truncate to MftValidDataLength and assign record_id strictly in VCN order.
    let mut left = valid_bytes;
    let mut idx = 0u32;
    let mut extents = Vec::with_capacity(runs.len());
    for &(lcn, clusters) in runs {
        let len = clusters.saturating_mul(cluster).min(left);
        left -= len;
        if len == 0 { continue; }
        let recs = len / rs;
        if lcn == 0 {
            idx = idx.checked_add(u32::try_from(recs).map_err(|_| PlanError::OffsetOverflow)?).ok_or(PlanError::OffsetOverflow)?;
            continue;
        }
        let usable = recs.checked_mul(rs).ok_or(PlanError::OffsetOverflow)?;
        if usable > 0 {
            let disk_offset = lcn.checked_mul(cluster).ok_or(PlanError::OffsetOverflow)?;
            let raw_end = disk_offset.checked_add(usable).ok_or(PlanError::OffsetOverflow)?;
            let aligned_end = align_up(raw_end, align_u64).ok_or(PlanError::OffsetOverflow)?;
            if i64::try_from(aligned_end).is_err() { return Err(PlanError::OffsetOverflow); }
            extents.push(RunExtent { disk_offset, len: usable, first_record: idx });
        }
        idx = idx.checked_add(u32::try_from(recs).map_err(|_| PlanError::OffsetOverflow)?).ok_or(PlanError::OffsetOverflow)?;
    }

    // Step 2: Optionally sort physical extents by ascending LCN (disk_offset).
    if sort_by_lcn {
        extents.sort_by_key(|e| (e.disk_offset, e.first_record));
    }

    // Step 3: Coalesce small physical gaps (<= max_gap) into aligned chunks bounded by max_chunk_bytes.
    let mut chunks: Vec<ReadChunk> = Vec::new();
    let mut cur_aligned_start = 0u64;
    let mut cur_raw_end = 0u64;
    let mut cur_slices: Vec<ChunkSlice> = Vec::new();

    let flush = |chunks: &mut Vec<ReadChunk>, slices: &mut Vec<ChunkSlice>, aligned_start: u64, raw_end: u64| -> Result<(), PlanError> {
        if slices.is_empty() { return Ok(()); }
        let aligned_end = align_up(raw_end, align_u64).ok_or(PlanError::OffsetOverflow)?;
        if i64::try_from(aligned_end).is_err() { return Err(PlanError::OffsetOverflow); }
        let aligned_len = usize::try_from(aligned_end.checked_sub(aligned_start).ok_or(PlanError::OffsetOverflow)?).map_err(|_| PlanError::OffsetOverflow)?;
        debug_assert!(aligned_len <= max_chunk_bytes);
        chunks.push(ReadChunk { aligned_offset: aligned_start, aligned_len, slices: std::mem::take(slices) });
        Ok(())
    };

    for ext in extents {
        let mut off = ext.disk_offset;
        let mut rem = ext.len;
        let mut rec_id = ext.first_record;

        while rem > 0 {
            let can_coalesce = !cur_slices.is_empty() && off >= cur_raw_end && {
                let gap = off - cur_raw_end;
                let limit_end = cur_aligned_start.saturating_add(max_chunk_u64);
                gap <= max_gap && limit_end.saturating_sub(off) >= rs
            };

            if !can_coalesce {
                flush(&mut chunks, &mut cur_slices, cur_aligned_start, cur_raw_end)?;
                cur_aligned_start = align_down(off, align_u64);
            }

            let limit_end = cur_aligned_start.checked_add(max_chunk_u64).ok_or(PlanError::OffsetOverflow)?;
            let avail = limit_end.saturating_sub(off);
            let take = (avail.min(rem) / rs) * rs;
            if take == 0 {
                return Err(PlanError::UnsupportedGeometry);
            }

            let buf_offset = usize::try_from(off - cur_aligned_start).map_err(|_| PlanError::OffsetOverflow)?;
            let take_usize = usize::try_from(take).map_err(|_| PlanError::OffsetOverflow)?;
            cur_slices.push(ChunkSlice { buf_offset, len: take_usize, first_record: rec_id });

            off = off.checked_add(take).ok_or(PlanError::OffsetOverflow)?;
            cur_raw_end = off;
            rem -= take;
            rec_id = rec_id.checked_add(u32::try_from(take / rs).map_err(|_| PlanError::OffsetOverflow)?).ok_or(PlanError::OffsetOverflow)?;
        }
    }
    flush(&mut chunks, &mut cur_slices, cur_aligned_start, cur_raw_end)?;

    Ok(ReadPlan { chunks, left })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mft::{fixup, parse};
    use std::collections::BTreeMap;

    fn make_fixup_record(name: &str, usa_seq: u16, corrupt_magic: bool, corrupt_fixup: bool) -> Vec<u8> {
        let mut rec = vec![0u8; 1024];
        rec[..4].copy_from_slice(if corrupt_magic { b"BAD!" } else { b"FILE" });
        rec[4..6].copy_from_slice(&0x30u16.to_le_bytes()); // update seq offset
        rec[6..8].copy_from_slice(&3u16.to_le_bytes()); // header + 2 sectors (1024 B)
        rec[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        rec[0x16..0x18].copy_from_slice(&1u16.to_le_bytes()); // in-use

        // $FILE_NAME attribute at 0x38
        let o = 0x38usize;
        let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let val_len = 0x42 + units.len();
        let attr_len = (0x18 + val_len).next_multiple_of(8);
        rec[o..o + 4].copy_from_slice(&0x30u32.to_le_bytes());
        rec[o + 4..o + 8].copy_from_slice(&(attr_len as u32).to_le_bytes());
        rec[o + 0x10..o + 0x14].copy_from_slice(&(val_len as u32).to_le_bytes());
        rec[o + 0x14] = 0x18;
        let v = o + 0x18;
        rec[v..v + 8].copy_from_slice(&5u64.to_le_bytes()); // parent ROOT
        rec[v + 0x40] = (units.len() / 2) as u8;
        rec[v + 0x41] = 1; // Win32
        rec[v + 0x42..v + 0x42 + units.len()].copy_from_slice(&units);
        let end = o + attr_len;
        rec[end..end + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        rec[0x18..0x1C].copy_from_slice(&((end + 8) as u32).to_le_bytes());

        // Apply NTFS USA fixups at sector boundaries 510..512 and 1022..1024
        let uo = 0x30usize;
        rec[uo..uo + 2].copy_from_slice(&usa_seq.to_le_bytes());
        let s1 = [rec[510], rec[511]];
        let s2 = [rec[1022], rec[1023]];
        rec[uo + 2..uo + 4].copy_from_slice(&s1);
        rec[uo + 4..uo + 6].copy_from_slice(&s2);
        rec[510..512].copy_from_slice(&usa_seq.to_le_bytes());
        let last_seq = if corrupt_fixup { usa_seq.wrapping_add(1) } else { usa_seq };
        rec[1022..1024].copy_from_slice(&last_seq.to_le_bytes());
        rec
    }

    fn execute_plan(disk: &[u8], plan: &ReadPlan, record: usize) -> Vec<(u32, Vec<u8>)> {
        let mut out = Vec::new();
        for chunk in &plan.chunks {
            assert_eq!(chunk.aligned_offset % ALIGN as u64, 0);
            assert_eq!(chunk.aligned_len % ALIGN, 0);
            let start = chunk.aligned_offset as usize;
            let raw = &disk[start..start + chunk.aligned_len];
            for slice in &chunk.slices {
                assert!(slice.buf_offset + slice.len <= raw.len());
                for (idx, rec) in (slice.first_record..).zip(raw[slice.buf_offset..slice.buf_offset + slice.len].chunks_exact(record)) {
                    out.push((idx, rec.to_vec()));
                }
            }
        }
        out
    }

    #[test]
    fn vcn_and_lcn_plans_yield_identical_record_ids_and_valid_parsed_records() {
        let cluster = 4096u64;
        let record = 1024usize;
        // Out-of-order LCNs with a sparse run in the middle:
        // VCN 0..2 -> LCN 40 (recs 0..8)
        // VCN 2..3 -> sparse (recs 8..12 skipped)
        // VCN 3..5 -> LCN 10 (recs 12..20)
        // VCN 5..6 -> LCN 14 (gap of 2 clusters = 8 KiB <= 128 KiB from LCN 12 -> coalesced!) (recs 20..24)
        let runs = [(40, 2), (0, 1), (10, 2), (14, 1)];
        let valid_bytes = 6 * cluster;
        let mut disk = vec![0xEEu8; 50 * cluster as usize]; // fill gaps with sentinel garbage

        // Populate records at their physical LCNs
        let mut write_rec = |lcn: u64, slot: usize, data: &[u8]| {
            let off = (lcn * cluster) as usize + slot * record;
            disk[off..off + record].copy_from_slice(data);
        };
        for i in 0..8 {
            write_rec(40, i, &make_fixup_record(&format!("hi_{i}"), (i + 1) as u16, false, false));
        }
        for i in 0..8 {
            // Make slot 3 have bad magic and slot 5 have a torn USA fixup
            let bad_magic = i == 3;
            let bad_fixup = i == 5;
            write_rec(10, i, &make_fixup_record(&format!("lo_{i}"), (i + 20) as u16, bad_magic, bad_fixup));
        }
        for i in 0..4 {
            write_rec(14, i, &make_fixup_record(&format!("mid_{i}"), (i + 40) as u16, false, false));
        }

        let vcn_plan = build_plan(&runs, cluster, record, valid_bytes, false, HDD_CHUNK_BYTES, 0, ALIGN).unwrap();
        let lcn_plan = build_plan(&runs, cluster, record, valid_bytes, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN).unwrap();
        assert_eq!(vcn_plan.left, 0);
        assert_eq!(lcn_plan.left, 0);

        let vcn_raw = execute_plan(&disk, &vcn_plan, record);
        let lcn_raw = execute_plan(&disk, &lcn_plan, record);

        // LCN order must read LCN 10/14 before LCN 40 (record 12 before record 0)
        assert_eq!(lcn_raw[0].0, 12);
        assert_eq!(vcn_raw[0].0, 0);

        // Exact parity of (record_id -> raw bytes) and parsed names + strict FILE/USA validation
        let vcn_map: BTreeMap<u32, Vec<u8>> = vcn_raw.into_iter().collect();
        let lcn_map: BTreeMap<u32, Vec<u8>> = lcn_raw.into_iter().collect();
        assert_eq!(vcn_map, lcn_map);
        assert_eq!(lcn_map.len(), 20);
        for skipped in 8..12 { assert!(!lcn_map.contains_key(&skipped)); }

        // Check strict FILE magic and USA fixup validation on the read records
        for (id, mut buf) in lcn_map {
            if id == 15 || id == 17 {
                assert!(fixup(&mut buf).is_none(), "corrupt record {id} must be rejected");
            } else {
                let (_, parsed) = parse(&mut buf).expect("valid record must parse");
                assert!(!parsed.name.is_empty());
            }
        }
    }

    #[test]
    fn coalesces_gaps_up_to_128kib_and_splits_larger_gaps() {
        let cluster = 4096u64;
        let record = 1024usize;
        // LCN 10 (1 cluster = 4 KiB), ends at LCN 11.
        // Next at LCN 43 -> gap = 32 clusters = 128 KiB (exact threshold -> coalesced).
        // Ends at LCN 44.
        // Next at LCN 77 -> gap = 33 clusters = 132 KiB (> 128 KiB -> split).
        let runs = [(77, 1), (10, 1), (43, 1)];
        let plan = build_plan(&runs, cluster, record, 3 * cluster, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN).unwrap();
        assert_eq!(plan.chunks.len(), 2);
        assert_eq!(plan.chunks[0].aligned_offset, 10 * cluster);
        assert_eq!(plan.chunks[0].aligned_len, (44 - 10) * cluster as usize);
        assert_eq!(plan.chunks[0].slices.len(), 2);
        assert_eq!(plan.chunks[0].slices[0], ChunkSlice { buf_offset: 0, len: 4096, first_record: 4 });
        assert_eq!(plan.chunks[0].slices[1], ChunkSlice { buf_offset: 33 * 4096, len: 4096, first_record: 8 });
        assert_eq!(plan.chunks[1].aligned_offset, 77 * cluster);
        assert_eq!(plan.chunks[1].aligned_len, 4096);
        assert_eq!(plan.chunks[1].slices, vec![ChunkSlice { buf_offset: 0, len: 4096, first_record: 0 }]);
    }

    #[test]
    fn skips_sparse_runs_while_preserving_record_ids_and_left() {
        let cluster = 4096u64;
        let record = 1024usize;
        let runs = [(0, 2), (20, 1), (0, 3), (5, 1)];
        let valid_bytes = 9 * cluster; // 2 clusters beyond what the runs cover
        let plan = build_plan(&runs, cluster, record, valid_bytes, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN).unwrap();
        assert_eq!(plan.left, 2 * cluster);
        assert_eq!(plan.chunks.len(), 1); // LCN 5..6 and LCN 20..21 have 14*4 KiB = 56 KiB gap <= 128 KiB
        assert_eq!(plan.chunks[0].slices[0].first_record, 24); // after 2 + 1 + 3 = 6 clusters = 24 records
        assert_eq!(plan.chunks[0].slices[1].first_record, 8);  // after 2 sparse clusters = 8 records
    }

    #[test]
    fn truncates_to_valid_data_length_in_vcn_order_before_lcn_sort() {
        let cluster = 4096u64;
        let record = 1024usize;
        // Second run has a lower LCN (5) than first run (50), but lies past MftValidDataLength (4096 + 2048).
        let runs = [(50, 2), (5, 2)];
        let valid_bytes = 4096 + 2048; // 6 records total, all in run 0
        let plan = build_plan(&runs, cluster, record, valid_bytes, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN).unwrap();
        assert_eq!(plan.left, 0);
        assert_eq!(plan.chunks.len(), 1);
        assert_eq!(plan.chunks[0].aligned_offset, 50 * cluster);
        assert_eq!(plan.chunks[0].aligned_len, 2 * cluster as usize); // rounded up to 4096 B
        assert_eq!(plan.chunks[0].slices, vec![ChunkSlice { buf_offset: 0, len: 6144, first_record: 0 }]);
    }

    #[test]
    fn rejects_lcn_reorder_when_cluster_splits_mft_records() {
        assert!(!can_reorder_lcn(512, 1024));
        assert!(!can_reorder_lcn(1536, 1024));
        assert!(can_reorder_lcn(1024, 1024));
        assert!(can_reorder_lcn(4096, 1024));
        assert_eq!(build_plan(&[(10, 4)], 512, 1024, 2048, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN), Err(PlanError::UnsupportedGeometry));
    }

    #[test]
    fn alignment_never_exceeds_max_chunk_bytes_and_handles_unaligned_runs() {
        // 1024-byte clusters: LCN 3 starts at offset 3072 (not 4096-aligned).
        // With max_chunk_bytes = 16384 (4 pages), aligned_len must never exceed 16384.
        let cluster = 1024u64;
        let record = 1024usize;
        let max_chunk = 16384usize;
        let runs = [(3, 20), (30, 5)];
        let plan = build_plan(&runs, cluster, record, 25 * cluster, true, max_chunk, MAX_COALESCE_GAP, ALIGN).unwrap();
        let mut total_records = 0usize;
        for chunk in &plan.chunks {
            assert_eq!(chunk.aligned_offset % ALIGN as u64, 0);
            assert_eq!(chunk.aligned_len % ALIGN, 0);
            assert!(chunk.aligned_len <= max_chunk, "aligned_len {} exceeded {}", chunk.aligned_len, max_chunk);
            for s in &chunk.slices {
                assert!(s.buf_offset + s.len <= chunk.aligned_len);
                assert_eq!(s.len % record, 0);
                total_records += s.len / record;
            }
        }
        assert_eq!(total_records, 25);
        assert_eq!(plan.chunks[0].aligned_offset, 0);
        assert_eq!(plan.chunks[0].slices[0].buf_offset, 3072);
    }

    #[test]
    fn overlapping_extents_do_not_underflow_and_stay_separate() {
        let cluster = 4096u64;
        let record = 1024usize;
        // Corrupt runlist pointing two runs at overlapping LCNs
        let runs = [(10, 3), (11, 2)];
        let plan = build_plan(&runs, cluster, record, 5 * cluster, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN).unwrap();
        assert_eq!(plan.chunks.len(), 2);
        assert_eq!(plan.chunks[0].aligned_offset, 10 * cluster);
        assert_eq!(plan.chunks[1].aligned_offset, 11 * cluster);
    }

    #[test]
    fn detects_offset_overflow_in_plan() {
        assert_eq!(build_plan(&[(u64::MAX, 1)], 4096, 1024, 4096, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN), Err(PlanError::OffsetOverflow));
        assert_eq!(build_plan(&[((i64::MAX as u64 / 4096) + 1, 1)], 4096, 1024, 4096, true, HDD_CHUNK_BYTES, MAX_COALESCE_GAP, ALIGN), Err(PlanError::OffsetOverflow));
    }
}
