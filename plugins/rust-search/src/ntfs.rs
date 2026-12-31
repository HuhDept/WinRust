use crate::*;
use std::{panic::{AssertUnwindSafe, catch_unwind}, sync::MutexGuard};

pub(crate) fn open_volume(drive: char) -> Result<HANDLE, String> {
    let path: Vec<u16> = format!("\\\\.\\{drive}:").encode_utf16().chain([0]).collect();
    let h = unsafe {
        CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut())
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(winrust_common::trf!("rust_search.cannot_open_error_run_from", unsafe { GetLastError() }, drive = drive));
    }
    Ok(h)
}

/// Opens a volume handle for background indexing/tailing with best-effort `IoPriorityHintVeryLow`.
pub(crate) fn open_volume_bg(drive: char) -> Result<HANDLE, String> {
    let h = open_volume(drive)?;
    let _ = io_prio::set_very_low_io_priority(h);
    Ok(h)
}

/// Calls f(frn, parent frn, reason, name) for each USN_RECORD_V2 in an ioctl reply (first 8 bytes = next cursor).
pub(crate) fn records(b: &[u8], mut f: impl FnMut(u64, u64, u32, String)) {
    let mut off = 8;
    while off + 60 <= b.len() {
        let r = &b[off..];
        let len = u32::from_le_bytes(r[0..4].try_into().unwrap()) as usize;
        if len < 60 || len > r.len() || u16::from_le_bytes(r[4..6].try_into().unwrap()) != 2 {
            break; // only valid V2 (NTFS) records within buffer bounds
        }
        let frn = u64::from_le_bytes(r[8..16].try_into().unwrap());
        let parent = u64::from_le_bytes(r[16..24].try_into().unwrap());
        let reason = u32::from_le_bytes(r[40..44].try_into().unwrap());
        let nlen = u16::from_le_bytes(r[56..58].try_into().unwrap()) as usize;
        let noff = u16::from_le_bytes(r[58..60].try_into().unwrap()) as usize;
        if noff.saturating_add(nlen) > len {
            off += len;
            continue;
        }
        let name: Vec<u16> = r[noff..noff + nlen].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        f(frn, parent, reason, String::from_utf16_lossy(&name));
        off += len;
    }
}

/// All names on the drive.
pub(crate) fn scan(drive: char, h: HANDLE) -> Result<Index, String> {
    let mut idx = enumerate(h)?;
    battery::wait();
    learn_links(drive, h, &mut idx);
    Ok(idx)
}

/// One name of every file.
pub(crate) fn enumerate(h: HANDLE) -> Result<Index, String> {
    let mut idx = Index::new();
    let mut med = MFT_ENUM_DATA_V0 { StartFileReferenceNumber: 0, LowUsn: 0, HighUsn: i64::MAX };
    let mut buf = vec![0u8; 1 << 20];
    loop {
        battery::wait();
        let mut n = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                h,
                FSCTL_ENUM_USN_DATA,
                &med as *const _ as _,
                size_of::<MFT_ENUM_DATA_V0>() as u32,
                buf.as_mut_ptr() as _,
                buf.len() as u32,
                &mut n,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let e = unsafe { GetLastError() };
            return if e == ERROR_HANDLE_EOF {
                idx.shrink();
                Ok(idx)
            } else { Err(winrust_common::trf!("rust_search.fsctl_enum_usn_data_failed", e = e)) };
        }
        let b = &buf[..n as usize];
        med.StartFileReferenceNumber = u64::from_le_bytes(b[..8].try_into().unwrap());
        records(b, |frn, parent, _, name| {
            idx.insert(frn, parent, &name);
        });
    }
}

pub(crate) fn journal(h: HANDLE) -> Result<USN_JOURNAL_DATA_V0, String> {
    let mut j: USN_JOURNAL_DATA_V0 = unsafe { std::mem::zeroed() };
    let mut n = 0u32;
    let query = |j: &mut USN_JOURNAL_DATA_V0, n: &mut u32| unsafe {
        DeviceIoControl(h, FSCTL_QUERY_USN_JOURNAL, ptr::null(), 0, j as *mut _ as _, size_of::<USN_JOURNAL_DATA_V0>() as u32, n, ptr::null_mut()) != 0
    };
    if query(&mut j, &mut n) {
        return Ok(j);
    }
    let err = unsafe { GetLastError() };
    if err != ERROR_JOURNAL_NOT_ACTIVE {
        return Err(winrust_common::trf!("rust_search.usn_journal_not_available_error", err = err));
    }
    // A drive nobody asked for one yet (a games or data disk) has none and the search used to give up on it. Made with
    // Windows' own default size (32 MB, grown 8 MB at a time), as its indexer would; nothing else on the drive changes.
    let create = CREATE_USN_JOURNAL_DATA { MaximumSize: 32 << 20, AllocationDelta: 8 << 20 };
    let made = unsafe { DeviceIoControl(h, FSCTL_CREATE_USN_JOURNAL, &create as *const _ as _, size_of::<CREATE_USN_JOURNAL_DATA>() as u32, ptr::null_mut(), 0, &mut n, ptr::null_mut()) != 0 };
    if !made || !query(&mut j, &mut n) {
        return Err(winrust_common::trf!("rust_search.usn_journal_not_available_and", unsafe { GetLastError() }));
    }
    Ok(j)
}

/// The live index plus the journal position it is consistent with. Index and position change together
/// under one lock, so a snapshot taken under that lock can always be resumed from `usn`.
pub(crate) struct Shared {
    pub(crate) idx: Index,
    pub(crate) jid: u64,
    pub(crate) usn: i64,
    pub(crate) saved: Option<i64>, // the journal position of the last snapshot; None: none that fits, write one
}

/// The index, also after a thread panicked while it held it: one bad query or record must not end the search for good
/// (`maintain` builds the index anew when it was the writer that failed).
pub(crate) fn lock(sh: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    sh.lock().unwrap_or_else(|e| e.into_inner())
}

/// Applies journal changes to the shared index. Returns only when the journal can no longer be followed.
pub(crate) fn tail(drive: char, sh: &Mutex<Shared>) {
    battery::hold(sh);
    let h = match open_volume_bg(drive) {
        Ok(h) => h,
        Err(e) => return eprintln!("{e}"),
    };
    let mask = USN_REASON_HARD_LINK_CHANGE | USN_REASON_FILE_CREATE | USN_REASON_FILE_DELETE | USN_REASON_RENAME_NEW_NAME;
    let at_end = |usn| journal(h).is_ok_and(|j| usn >= j.NextUsn);
    let mut buf = vec![0u8; 1 << 16];
    let next_usn = journal(h).ok().map(|j| j.NextUsn); // query outside Shared lock to avoid priority inversion
    let (jid, mut usn) = {
        let mut g = lock(sh);
        g.idx.current = next_usn.is_some_and(|n| g.usn >= n); // on a quiet drive the first read below waits for the next change
        (g.jid, g.usn)
    };
    resolve(h, sh);
    loop {
        let rd = READ_USN_JOURNAL_DATA_V0 { StartUsn: usn, ReasonMask: mask, ReturnOnlyOnClose: 0, Timeout: 1, BytesToWaitFor: 1, UsnJournalID: jid };
        let mut n = 0u32;
        let ok = unsafe {
            DeviceIoControl(h, FSCTL_READ_USN_JOURNAL, &rd as *const _ as _, size_of::<READ_USN_JOURNAL_DATA_V0>() as u32, buf.as_mut_ptr() as _, buf.len() as u32, &mut n, ptr::null_mut())
        };
        if ok == 0 {
            eprintln!("{}", winrust_common::trf!("rust_search.journal_read_failed_error_rebuilding", unsafe { GetLastError() }));
            unsafe { CloseHandle(h) };
            return;
        }
        battery::hold(sh); // unplugged while the read waited: these changes are applied once plugged in
        let (b, from) = (&buf[..n as usize], usn);
        usn = i64::from_le_bytes(b[..8].try_into().unwrap());
        let wait = caught_up(from, usn, buf.len());
        let current = wait || at_end(usn); // query journal outside Shared lock
        let mut g = lock(sh);
        if b.len() > 8 {
            records(b, |frn, parent, reason, name| apply(&mut g.idx, frn, parent, reason, &name));
        }
        g.usn = usn;
        g.idx.current = current;
        drop(g);
        resolve(h, sh);
        if wait {
            thread::sleep(GATHER);
        }
    }
}

/// A busy disk writes its journal all the time and each record would wake this thread: what comes in this long is read at
/// once. A new file is found that much later.
const GATHER: Duration = Duration::from_millis(200);

/// Less than a buffer of the journal (its positions are bytes) was read: its end is reached, there is time to wait. Not
/// while the changes since the last start are replayed.
pub(crate) fn caught_up(from: i64, to: i64, buf: usize) -> bool {
    to - from < buf as i64
}

pub(crate) fn next_backoff(cur_secs: u64, ran: Duration) -> u64 {
    if ran >= Duration::from_secs(60) { 15 } else { (cur_secs * 2).min(120) }
}

/// Keeps the index current for as long as the process lives: follow the journal, and when that is no
/// longer possible (journal wrapped past us, recreated, volume remounted) index from scratch and go on.
pub(crate) fn maintain(drive: char, sh: Arc<Mutex<Shared>>) {
    keep(drive, sh, false);
}

/// [`maintain`] of a drive whose first scan was put off on battery: `sh` holds an empty index until that scan.
pub(crate) fn maintain_later(drive: char, sh: Arc<Mutex<Shared>>) {
    keep(drive, sh, true);
}

fn keep(drive: char, sh: Arc<Mutex<Shared>>, mut first: bool) {
    let mut backoff = 15u64;
    loop {
        if !std::mem::take(&mut first) {
            let t0 = Instant::now();
            if catch_unwind(AssertUnwindSafe(|| tail(drive, &sh))).is_err() {
                lock(&sh).saved = Some(i64::MAX); // half a change may be in it: not written to disk, scanned again below
            }
            lock(&sh).idx.current = false; // nobody follows the journal until then
            backoff = next_backoff(backoff, t0.elapsed());
            thread::sleep(Duration::from_secs(backoff)); // never spin or hammer a resetting disk
        }
        loop {
            battery::wait();
            match open_volume_bg(drive).and_then(|h| {
                // cursor first, then scan: nothing is missed
                let r = journal(h).and_then(|j| scan(drive, h).map(|idx| (idx, j)));
                unsafe { CloseHandle(h) };
                r
            }) {
                Ok((idx, j)) => {
                    *lock(&sh) = Shared { idx, jid: j.UsnJournalID, usn: j.NextUsn, saved: None };
                    eprintln!("{}", winrust_common::tr!("rust_search.index_rebuilt"));
                    break;
                }
                Err(e) => {
                    backoff = (backoff * 2).min(120);
                    eprintln!("{}", winrust_common::trf!("rust_search.rebuild_failed_retrying_in_s", e = e, backoff = backoff));
                    thread::sleep(Duration::from_secs(backoff));
                }
            }
        }
    }
}

/// Per-drive snapshot path. Under the account's own LOCALAPPDATA: for the SYSTEM service that is its private
/// profile, so other users cannot read a listing of every file name on the disk.
pub(crate) fn index_path(drive: char) -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("rs-search").join(format!("index-{drive}.bin")))
}

/// The saved index and the journal position to resume from.
pub(crate) fn load_saved(drive: char, j: &USN_JOURNAL_DATA_V0) -> Option<(Index, i64)> {
    let (idx, jid, usn) = Index::read_from(&io_prio::read_snapshot(&index_path(drive)?).ok()?)?;
    good_to_start(jid, usn, j).then_some((idx, usn))
}

/// Whether a snapshot is of this volume. Not only if the journal still leads on from it: where it has run past, `tail` returns
/// at once and `maintain` scans the drive, which takes minutes, while the search already answers with the names it had.
/// Position 0 would go unnoticed: Windows reads on from the first record that is left.
fn good_to_start(jid: u64, usn: i64, j: &USN_JOURNAL_DATA_V0) -> bool {
    jid != refs::REFS_JID && jid == j.UsnJournalID && usn <= j.NextUsn && (usn >= j.FirstUsn || usn > 0)
}

/// Only the periodic writer calls this. The position is noted while it and the names are consistent, so journal events
/// that come during the write count towards the next snapshot. A failed write leaves `saved` at None: tried again.
pub(crate) fn save_with_step(sh: &Mutex<Shared>, step: i64, persist: impl FnOnce(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut bytes = Vec::new();
    {
        let mut g = lock(sh);
        if g.idx.lost || g.saved.is_some_and(|at| g.usn - at < step) {
            return Ok(());
        }
        // Reserve exactly one snapshot, transiently. A failed allocation leaves `saved` as it was.
        bytes.try_reserve_exact(g.idx.snapshot_len()).map_err(io::Error::other)?;
        g.idx.write_to(&mut bytes, g.jid, g.usn)?;
        g.saved = Some(g.usn);
    }
    persist(&bytes).inspect_err(|_| lock(sh).saved = None)
}

#[cfg(test)]
pub(crate) fn save_with(sh: &Mutex<Shared>, persist: impl FnOnce(&[u8]) -> io::Result<()>) -> io::Result<()> {
    save_with_step(sh, SAVE_STEP, persist)
}

/// Queries and journal updates can run while the filesystem writes and renames the snapshot.
pub(crate) fn save_drive(drive: char, sh: &Mutex<Shared>, step: i64) {
    let Some(path) = index_path(drive) else { return };
    battery::wait();
    let r = save_with_step(sh, step, |bytes| io_prio::write_snapshot_atomic(&path, bytes));
    if let Err(e) = r {
        eprintln!("{}", winrust_common::trf!("rust_search.cannot_save_index_to", path.display(), e = e));
    }
}

pub(crate) fn save(drive: char, sh: &Mutex<Shared>) {
    save_drive(drive, sh, SAVE_STEP);
}

pub(crate) const SAVE_EVERY: Duration = Duration::from_secs(600); // how often the writer looks whether a snapshot is due
/// How far the journal (its positions are bytes) runs on before the whole index, some 80 MB, is written again: a start
/// replays that much in a moment. Half of Windows' default journal of 32 MB: further back, the snapshot's position could
/// already be overwritten, and the start would have to scan the drive.
pub(crate) const SAVE_STEP: i64 = 16 << 20;

#[cfg(test)]
#[test]
fn a_snapshot_the_journal_has_run_past_answers_until_the_drive_is_scanned() {
    let j = USN_JOURNAL_DATA_V0 { UsnJournalID: 7, FirstUsn: 100, NextUsn: 900, ..unsafe { std::mem::zeroed() } };
    assert!([100, 500, 900].iter().all(|usn| good_to_start(7, *usn, &j)), "the journal leads on from there");
    assert!(good_to_start(7, 99, &j));
    assert!(!good_to_start(7, 0, &j), "the changes that are lost would go unnoticed");
    assert!(!good_to_start(7, 901, &j) && !good_to_start(8, 500, &j), "another journal, maybe another disk");
}
