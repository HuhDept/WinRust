//! The index as a file, so that a start does not have to scan the drive: the snapshot's bytes, the
//! file each kind lives in (with the pinyin tails, or without), which one may serve a start, and
//! the rebuild that puts the kind that is missing in place while the service runs.
use super::*;
use crate::pinyin;
use std::fs;
use std::path::Path;

pub(super) const MAGIC: &[u8; 8] = b"RSIDX002"; // 002: every name of a file with several
pub(super) const HEADER: usize = 8 + 7 * 8;

impl Index {
    pub(crate) fn snapshot_len(&self) -> usize {
        HEADER + 12 * self.ents.len() + 16 * self.links.len() + 8 * self.doubt.len() + self.arena.len()
    }

    /// Snapshot file: header, then the slots, the further names, the files in doubt, then the name arena. `jid`/`usn` = the
    /// journal position the snapshot is consistent with, so a later run can replay only what changed since.
    pub(crate) fn write_to(&self, w: &mut impl Write, jid: u64, usn: i64) -> io::Result<()> {
        w.write_all(MAGIC)?;
        for v in [jid, usn as u64, self.ents.len() as u64, self.arena.len() as u64, self.live as u64, self.links.len() as u64, self.doubt.len() as u64] {
            w.write_all(&v.to_le_bytes())?;
        }
        fn slot(w: &mut impl Write, e: &Ent) -> io::Result<()> {
            w.write_all(&e.parent.to_le_bytes())?;
            w.write_all(&e.off.to_le_bytes())?;
            w.write_all(&e.len.to_le_bytes())?;
            w.write_all(&[0, 0])
        }
        for e in &self.ents {
            slot(w, e)?;
        }
        for l in &self.links {
            w.write_all(&l.rec.to_le_bytes())?;
            slot(w, &{ l.name })?;
        }
        for frn in &self.doubt {
            w.write_all(&frn.to_le_bytes())?;
        }
        w.write_all(&self.arena)
    }

    /// Inverse of write_to. None for anything that is not a fully consistent snapshot: the arena is read
    /// back through `from_utf8_unchecked`, so every live name is re-validated here.
    pub(crate) fn read_from(b: &[u8]) -> Option<(Index, u64, i64)> {
        if b.len() < HEADER || &b[..8] != MAGIC {
            return None;
        }
        let num = |i: usize| u64::from_le_bytes(b[8 + i * 8..16 + i * 8].try_into().unwrap());
        let (jid, usn) = (num(0), num(1) as i64);
        let n_ents = usize::try_from(num(2)).ok()?;
        let arena_len = usize::try_from(num(3)).ok()?;
        let live = usize::try_from(num(4)).ok()?;
        let n_links = usize::try_from(num(5)).ok()?;
        let n_doubt = usize::try_from(num(6)).ok()?;
        if n_ents > MAX_REC || arena_len > MAX_ARENA || n_links > (u32::MAX - LINKS) as usize {
            return None;
        }
        let ents_end = HEADER.checked_add(n_ents.checked_mul(12)?)?;
        let links_end = ents_end.checked_add(n_links.checked_mul(16)?)?;
        let table_end = links_end.checked_add(n_doubt.checked_mul(8)?)?;
        if table_end.checked_add(arena_len) != Some(b.len()) {
            return None;
        }
        let arena = b[table_end..].to_vec();
        let (mut ents, mut links, mut used) = (Vec::with_capacity(n_ents), Vec::with_capacity(n_links), 0usize);
        let int = |c: &[u8]| u32::from_le_bytes(c.try_into().unwrap());
        let mut slot = |c: &[u8]| {
            let e = Ent { parent: int(&c[0..4]), off: int(&c[4..8]), len: u16::from_le_bytes([c[8], c[9]]) };
            let n = (e.len & !pinyin::PY_BIT) as usize;
            let name = arena.get(e.off as usize..(e.off as usize).checked_add(n)?);
            if e.len > 0 { std::str::from_utf8(name?).ok()?; }
            let mut bytes = n;
            if e.len & pinyin::PY_BIT != 0 {
                // the tail's length and bytes must be there too, and be valid UTF-8. An index built
                // without the pinyin option never sets the bit: an old build reads a too-long name
                // here, rejects the whole file and rebuilds.
                let b = arena.get(e.off as usize + n..e.off as usize + n + 2)?;
                let tl = u16::from_le_bytes([b[0], b[1]]) as usize;
                std::str::from_utf8(arena.get(e.off as usize + n + 2..e.off as usize + n + 2 + tl)?).ok()?;
                bytes += 2 + tl;
            }
            used = used.checked_add(bytes)?;
            Some(e)
        };
        for c in b[HEADER..ents_end].as_chunks::<12>().0 {
            ents.push(slot(c)?);
        }
        for c in b[ents_end..links_end].as_chunks::<16>().0 {
            links.push(Link { rec: int(&c[0..4]), name: slot(&c[4..])? });
        }
        let doubt = b[links_end..table_end].as_chunks::<8>().0.iter().map(|&c| u64::from_le_bytes(c)).collect();
        let garbage = arena_len.checked_sub(used)?;
        let fits = ents.iter().filter(|e| e.len > 0).count() == live && links.is_sorted_by_key(|l| l.rec) && links.iter().all(|l| l.name.len > 0);
        fits.then_some((Index { ents, arena, live, garbage, settled: true, links, doubt, ..Self::default() }, jid, usn))
    }
}

/// Per-drive snapshot paths, under the account's own LOCALAPPDATA: for the SYSTEM service that is
/// its private profile, so other users cannot read a listing of every file name on the disk. Two
/// snapshots live side by side: one without the pinyin tails and one with them (`-py`). Which one
/// a drive serves depends on the pinyin option, and both are kept, so switching it does not throw
/// away the index that was there (it is the one that answers while the other is built).
pub(crate) fn index_path_for(drive: char, pinyin: bool) -> Option<PathBuf> {
    let name = if pinyin { format!("index-{drive}-py.bin") } else { format!("index-{drive}.bin") };
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("rs-search").join(name))
}

/// The snapshot without pinyin tails: the ReFS walk saves and loads one kind only.
pub(crate) fn index_path(drive: char) -> Option<PathBuf> {
    index_path_for(drive, false)
}

/// How old a snapshot may be and still be served. Past this the journal has usually wrapped, so
/// the snapshot is rebuilt instead of trusted.
const SNAPSHOT_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The age of a snapshot file, or None when it is not there.
fn snapshot_age(path: &Path) -> Option<Duration> {
    fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()
}

/// A snapshot that is young enough to be served, matches the journal, and holds the kind of index
/// it is filed under (a snapshot written before the two kinds were kept apart may sit in the plain
/// file while holding the tails).
pub(crate) fn usable_snapshot(drive: char, j: &USN_JOURNAL_DATA_V0, pinyin: bool) -> Option<(Index, i64)> {
    let path = index_path_for(drive, pinyin)?;
    if !snapshot_age(&path).is_some_and(|age| age <= SNAPSHOT_MAX_AGE) {
        return None;
    }
    let (idx, jid, usn) = Index::read_from(&io_prio::read_snapshot(&path).ok()?)?;
    (jid != refs::REFS_JID && jid == j.UsnJournalID && usn >= j.FirstUsn && usn <= j.NextUsn && idx.has_pinyin() == pinyin)
        .then_some((idx, usn))
}

/// The index a drive starts with: the snapshot of the kind the pinyin option asks for, or the
/// other kind when it is the one that is there (the wanted one is then built behind the running
/// service, so a switch never leaves the search empty for the seconds a scan takes). A saved
/// snapshot is only a head start in any case: the journal replays everything that changed since it
/// was written.
pub(crate) fn start_index(drive: char, j: &USN_JOURNAL_DATA_V0, want_pinyin: bool, scan_now: impl FnOnce() -> Result<(Index, i64), String>) -> Result<(Index, i64, bool), String> {
    if let Some((idx, usn)) = usable_snapshot(drive, j, want_pinyin) {
        return Ok((idx, usn, true));
    }
    if let Some((idx, usn)) = usable_snapshot(drive, j, !want_pinyin) {
        return Ok((idx, usn, true));
    }
    let (idx, usn) = scan_now()?;
    Ok((idx, usn, false))
}

/// Builds an index that matches the pinyin option and swaps it in when it is ready. The running
/// service keeps answering from the old index meanwhile: the swap takes the lock for a moment, and
/// the new index is written to its snapshot before it is put in place (a crash in between leaves
/// the old one, and the next start rebuilds again).
pub(crate) fn rebuild(drive: char, sh: Arc<Mutex<Shared>>, want_pinyin: bool) {
    let t = Instant::now();
    eprintln!("rebuilding the index (pinyin {})", if want_pinyin { "on" } else { "off" });
    // the option is read per name from here on: it changed while the service was running
    pinyin::set(want_pinyin);
    let built = (|| -> Option<(Index, u64, i64)> {
        let h = open_volume(drive).ok()?;
        let j = journal(h).ok()?;
        let idx = scan(drive, h).ok()?;
        unsafe { CloseHandle(h) };
        Some((idx, j.UsnJournalID, j.NextUsn))
    })();
    let Some((idx, jid, usn)) = built else {
        eprintln!("the rebuild failed; the old index keeps answering");
        return;
    };
    // save before the swap: a crash in between leaves the old snapshot and the old index
    if let Some(path) = index_path_for(drive, want_pinyin) {
        let r = (|| -> io::Result<()> {
            let mut bytes = Vec::new();
            idx.write_to(&mut bytes, jid, usn)?;
            io_prio::write_snapshot_atomic(&path, &bytes)
        })();
        if let Err(e) = r {
            eprintln!("the new index could not be saved: {e}");
        }
    }
    {
        let mut g = lock(&sh);
        g.idx = idx;
        // the cursor stays: the journal is followed on from it, and a record the new scan already
        // has is inserted again (the same name, no harm). The snapshot on disk is at this scan's
        // own cursor, which the service has not passed yet: nothing to write until then.
        g.saved = Some(usn);
    }
    eprintln!("the new index is in place ({} entries, {:?})", lock(&sh).idx.len(), t.elapsed());
}
