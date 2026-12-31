//! Decide file-name conflicts before submitting the batch. Windows still confirms replacements and late conflicts.
use super::*;

pub(super) fn regular(m: &fs::Metadata) -> bool {
    m.is_file() && m.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT == 0
}

pub(super) fn local(from: &[PathBuf], to: &Path) -> Option<Vec<bool>> {
    let mut seen = std::collections::HashSet::with_capacity(from.len());
    let mut taken = Vec::with_capacity(from.len());
    for p in from {
        let name = p.file_name()?;
        if !seen.insert(name.to_string_lossy().to_lowercase()) { return None; } // intra-batch collision: leave to the Shell
        if !p.is_absolute() || !regular(&fs::symlink_metadata(p).ok()?) { return None; } // e.g. a folder merge is the Shell's decision
        let dst = to.join(name);
        taken.push(match fs::symlink_metadata(&dst) {
            Ok(m) if regular(&m) && !jobs::is_itself(p, &dst) => true,
            Ok(_) => return None,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(_) => return None,
        });
    }
    Some(taken)
}

/// Return the indexes to copy in source order. None aborts the whole batch, not just the current file.
pub(super) fn select(taken: &[bool], mut ask: impl FnMut(usize) -> Result<Option<(bool, bool)>, String>) -> Result<Option<Vec<usize>>, String> {
    let mut all = None;
    let mut keep = Vec::new();
    for (i, &clash) in taken.iter().enumerate() {
        if clash && !match all {
            Some(copy) => copy,
            None => {
                let Some((copy, remaining)) = ask(i)? else { return Ok(None) };
                if remaining { all = Some(copy); }
                copy
            }
        } { continue; }
        keep.push(i);
    }
    Ok(Some(keep))
}

pub(super) fn prompt(h: HWND, paths: &[PathBuf], dir: &Path, taken: &[bool]) -> Result<Option<Vec<usize>>, String> {
    select(taken, |i| {
        let p = &paths[i];
        ask(h, p, &dir.join(p.file_name().expect("preflight requires file names")))
    })
}

fn ask(h: HWND, source: &Path, target: &Path) -> Result<Option<(bool, bool)>, String> {
    let labels = [
        tr!("rust_explorer.skip"),
        tr!("rust_explorer.replace"),
    ];
    let verify = tr!("rust_explorer.apply_to_all_remaining_conflicts");
    let title = tr!("rust_explorer.file_already_exists");
    let info = format!("{}\n→ {}", source.display(), target.display());
    let (id, all) = task_dialog::choose(h, "WinRust Explorer", title, &info, &labels, Some(verify), None)?;
    Ok((id - task_dialog::FIRST_ID).try_into().ok().and_then(|i: usize| [false, true].get(i).copied()).map(|copy| (copy, all)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_every_decision_before_copying_any_file() {
        // The same flat fixture through the filesystem and Shell folder paths. No global clipboard or explorer window.
        let base = env::temp_dir().join(format!("winrust-copy-conflicts-{}", std::process::id()));
        fs::create_dir(&base).unwrap(); // never reuse or clear a directory from a prior run
        let dest = base.join("Destination");
        fs::create_dir(&dest).unwrap();
        let files = [base.join("cover.txt"), base.join("cover.log")];
        for p in &files { fs::write(p, "new").unwrap(); }
        let old = dest.join("cover.log");
        fs::write(&old, "old").unwrap();
        let flags = local(&files, &dest);
        let shell = sh::test_provider_conflicts(&dest, &files);
        let unknown = local(&[files[1].clone(), base.join("missing")], &dest);
        let old_bytes = fs::read(&old).unwrap();
        for p in files.iter().chain([&old]) { fs::remove_file(p).unwrap(); }
        fs::remove_dir(&dest).unwrap();
        fs::remove_dir(&base).unwrap();
        assert_eq!(flags, Some(vec![false, true]));
        assert_eq!(shell, flags);
        assert_eq!(unknown, None); // unavailable source must defer, not prompt about the partial set
        assert_eq!(old_bytes, b"old");
        let taken = [false, true, true, false, true];
        for (choice, expected) in [(false, vec![0, 3]), (true, vec![0, 1, 2, 3, 4])] {
            assert_eq!(select(&taken, |i| { assert_eq!(i, 1); Ok(Some((choice, true))) }).unwrap(), Some(expected));
        }
        assert_eq!(select(&taken, |i| Ok(Some((i == 2, false)))).unwrap(), Some(vec![0, 2, 3]));
        assert_eq!(select(&taken, |i| Ok((i != 4).then_some((true, false)))).unwrap(), None);
    }

    #[test]
    fn intra_batch_duplicate_filenames_defer_to_shell() {
        let base = env::temp_dir().join(format!("winrust-copy-conflicts-dup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (a, b, dest) = (base.join("a"), base.join("b"), base.join("dest"));
        for dir in [&a, &b, &dest] { fs::create_dir_all(dir).unwrap(); }
        let (first, second) = (a.join("notes.txt"), b.join("NOTES.TXT"));
        fs::write(&first, "1").unwrap();
        fs::write(&second, "2").unwrap();
        assert_eq!(local(&[first.clone(), second.clone()], &dest), None);
        fs::write(dest.join("notes.txt"), "old").unwrap();
        assert_eq!(local(&[first, second], &dest), None);
        let _ = fs::remove_dir_all(&base);
    }
}