use crate::*;

pub(crate) const SHOW: usize = 100;

pub(crate) fn full_path(idx: &Index, drive: char, mut rec: u32) -> String {
    let mut parts = Vec::new();
    // depth cap guards against cycles in a corrupt index
    while let Some((parent, name)) = idx.get(rec) {
        parts.push(name);
        rec = parent;
        if parts.len() > 256 {
            break;
        }
    }
    parts.reverse();
    format!("{drive}:\\{}", parts.join("\\"))
}

/// Case-insensitive `name.contains(t)` for an already-lowercase `t`. Names are scanned millions of times
/// per query, so the ASCII case (nearly all names) must not allocate.
pub(crate) fn contains_ci(name: &str, t: &str) -> bool {
    if name.is_ascii() {
        // Lowercasing an ASCII name cannot introduce a non-ASCII term.
        if !t.is_ascii() { return false; }
        let (h, n) = (name.as_bytes(), t.as_bytes());
        if n.is_empty() {
            return true;
        }
        if n.len() > h.len() {
            return false;
        }
        // hand-rolled: the first-byte test rejects almost every position without a call
        'at: for i in 0..=h.len() - n.len() {
            if h[i].to_ascii_lowercase() != n[0] {
                continue;
            }
            for j in 1..n.len() {
                if h[i + j].to_ascii_lowercase() != n[j] {
                    continue 'at;
                }
            }
            return true;
        }
        false
    } else {
        name.to_lowercase().contains(t)
    }
}

/// A record the user's exclusions hide: its path's names are compared on the way up to the root, no String is built.
pub(crate) fn excluded(idx: &Index, drive: char, mut rec: u32, rules: &[Exclude]) -> bool {
    let mut names = Vec::with_capacity(16);
    while let Some((parent, name)) = idx.get(rec) {
        names.push(name);
        rec = parent;
        if names.len() > 256 {
            break;
        }
    }
    names.reverse();
    rules.iter().any(|r| r.hides(drive, &names))
}

/// A leading `*` anchors a nonempty suffix to the end of the file name; plain terms match anywhere.
pub(crate) fn term_matches(name: &str, t: &str) -> bool {
    match t.strip_prefix('*').filter(|e| !e.is_empty()) {
        Some(e) if !e.is_ascii() => !name.is_ascii() && name.to_lowercase().ends_with(e),
        Some(e) => name.len() >= e.len() && name.as_bytes()[name.len() - e.len()..].eq_ignore_ascii_case(e.as_bytes()),
        None => contains_ci(name, t),
    }
}

/// `(not launchable, rank, stem length)` of a hit, as the lowercased name gives them. A broad term hits most of the
/// index, so an ASCII name is compared byte by byte instead of being lowercased into a new String.
pub(crate) fn hit_key(name: &str, t: &str) -> (u8, u8, usize) {
    if !name.is_ascii() {
        let n = name.to_lowercase();
        let stem = strip_app_ext(&n);
        let rank = if stem == t || n == t { 0 } else if n.starts_with(t) { 1 } else { 2 };
        return (!is_launchable_ext(&n) as u8, rank, stem.len());
    }
    // ASCII lowercasing keeps every byte in place, and both extension checks ignore ASCII case.
    let lower_eq = |h: &[u8], t: &[u8]| h.len() == t.len() && h.iter().zip(t).all(|(a, b)| a.to_ascii_lowercase() == *b);
    let (n, t) = (name.as_bytes(), t.as_bytes());
    let stem = strip_app_ext(name).len();
    let rank = if lower_eq(&n[..stem], t) || lower_eq(n, t) {
        0
    } else if n.len() >= t.len() && lower_eq(&n[..t.len()], t) {
        1
    } else {
        2
    };
    (!is_launchable_ext(name) as u8, rank, stem)
}

/// Ranked paths (exact name, then name starts with first term, then the rest; shorter names first) and total hit count.
/// Paths under `rules` (the user's search-exclude.txt) are not hits at all, so they cannot fill the 100 rows.
pub(crate) fn query(idx: &Index, drive: char, terms: &[String], rules: &[Exclude]) -> (Vec<String>, usize) {
    query_page(idx, drive, terms, rules, 0)
}

/// The terms that can change the answer: one that repeats or is part of another says nothing new. A request of two
/// thousand times "a" kept every other search waiting for 15 seconds. The first stays, the ranking goes by it.
fn needed(terms: &[String]) -> Vec<String> {
    let implied = |i: usize, t: &String| terms.iter().enumerate().any(|(j, o)| {
        j != i && if o == t { j < i } else { !t.starts_with('*') && o.trim_start_matches('*').contains(t.as_str()) }
    });
    terms.iter().enumerate().filter(|(i, t)| *i == 0 || !implied(*i, t)).map(|(_, t)| t.clone()).collect()
}

/// Rank one fixed-size candidate block at a time. The record number breaks ties, so a stable index
/// gives disjoint pages even when the parallel scan returns the same candidates in a different order.
pub(crate) fn query_page(idx: &Index, drive: char, terms: &[String], rules: &[Exclude], offset: usize) -> (Vec<String>, usize) {
    let terms = &needed(terms)[..];
    // Launchable entries are candidates first so a name-length cut cannot drop them behind data files or folders.
    let mut hits: Vec<(u8, u8, usize, u32)> = idx.par_filter_map(|rec, n| {
        if !terms.iter().all(|t| term_matches(n, t)) || (!rules.is_empty() && excluded(idx, drive, rec, rules)) {
            return None;
        }
        let (launch, rank, stem) = hit_key(n, &terms[0]);
        Some((launch, rank, stem, rec))
    });
    let total = hits.len();
    if offset >= total { return (Vec::new(), total); }
    // Preserve the original first 1,000 candidates and their ordering. Deep pages need only
    // one more partition, never the full paths of all earlier matches.
    const CAND: usize = 10 * SHOW;
    let start = offset / CAND * CAND;
    if start != 0 { hits.select_nth_unstable(start); }
    let block = &mut hits[start..];
    if block.len() > CAND { block.select_nth_unstable(CAND - 1); }
    // Ties: OS component stores (WinSxS, WindowsApps) last, then shorter paths first.
    let mut paths: Vec<(u8, u8, u8, usize, String)> = block.iter().take(CAND).copied()
        .map(|(_, rank, _, f)| {
            let p = full_path(idx, drive, f);
            let l = p.to_lowercase();
            let tier = path_tier(&l);
            let junk = JUNK.iter().any(|j| l.contains(j)) as u8;
            (tier, rank, junk, p.len(), p)
        })
        .collect();
    paths.sort_unstable();
    (paths.into_iter().skip(offset - start).take(SHOW).map(|t| t.4).collect(), total)
}

pub(crate) const JUNK: [&str; 2] = ["\\winsxs\\", "\\windowsapps\\"];

pub(crate) fn render(idx: &Index, drive: char, terms: &[String], rules: &[Exclude]) -> String {
    // A colon cannot occur in a Windows file name. Keep the existing line protocol and exclusions.
    let (offset, terms) = match terms.first().and_then(|t| t.strip_prefix("page:")) {
        Some(n) => {
            let Some(offset) = n.parse::<usize>().ok().and_then(|p| p.checked_sub(1)).and_then(|p| p.checked_mul(SHOW))
                else { return String::new() };
            (offset, &terms[1..])
        }
        None => (0, terms),
    };
    if terms.is_empty() { return String::new(); }
    let (paths, total) = query_page(idx, drive, terms, rules, offset);
    let mut out = paths.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    let remaining = total.saturating_sub(offset + paths.len());
    if remaining > 0 {
        out += &format!("... {remaining} more (page:{})\n", offset / SHOW + 2);
    }
    out
}

/// The reply to a file manager's request `\u{2}folder\u{2}\u{2}text` (common/src/search/folder.rs): everything below the folder with
/// `text`, lowercase, in its name; `NAMED_ALL` says that nothing is missing. Empty when there is too much of it.
pub(crate) fn list_named(idx: &Index, drive: char, folder: &str, text: &str, rules: &[Exclude]) -> String {
    let folder = folder.replace('/', "\\").to_lowercase();
    // without the drive: `C:\Users\Docs` -> ["users", "docs"]
    let within: Vec<&str> = folder.split('\\').skip(1).filter(|c| !c.is_empty()).collect();
    let mut recs = idx.par_filter_map(|rec, n| (contains_ci(n, text) && below(idx, rec, &within) && !excluded(idx, drive, rec, rules)).then_some(rec));
    if recs.len() > NAMED_MAX { return String::new(); }
    recs.sort_unstable();
    let paths: Vec<String> = recs.into_iter().map(|rec| full_path(idx, drive, rec)).collect();
    format!("{}\n{}", if idx.complete() { NAMED_ALL } else { NAMED }, paths.join("\n"))
}

/// Whether record `rec` lies below the folder with these lowercase names; no path is built.
fn below(idx: &Index, rec: u32, folder: &[&str]) -> bool {
    let (mut names, mut at) = (Vec::with_capacity(16), rec);
    while let Some((parent, name)) = idx.get(at) {
        names.push(name);
        at = parent;
        if names.len() > 256 { return false; }
    }
    names.len() > folder.len() && folder.iter().zip(names.iter().rev()).all(|(f, n)| if n.is_ascii() { n.eq_ignore_ascii_case(f) } else { n.to_lowercase() == *f })
}

/// The reply to a content search's request `\u{2}folder\u{2}ext,ext`: every file under the folder with one of those
/// extensions. Names only: the client reads them with its own rights.
pub(crate) fn list_files(idx: &Index, drive: char, request: &str, rules: &[Exclude]) -> String {
    let (folder, exts) = request.split_once(LIST).unwrap_or((request, ""));
    if let Some(text) = exts.strip_prefix(LIST) { return if text.is_empty() { String::new() } else { list_named(idx, drive, folder, text, rules) }; }
    let folder = format!("{}\\", folder.replace('/', "\\").trim_end_matches('\\').to_lowercase());
    let exts: Vec<&str> = exts.split(',').collect();
    // Only the parent determines the folder prefix for a single-component name.
    // Workers may repeat a missed check. They share no data besides this byte per slot.
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
    const OUTSIDE: u8 = 1;
    const INSIDE: u8 = 2;
    let folders: Vec<_> = (0..idx.ents.len()).map(|_| AtomicU8::new(0)).collect();
    let paths = idx.par_filter_map(|rec, n| {
        let entry = folders.get(idx.get(rec)?.0 as usize);
        let cached = entry.map_or(0, |v| v.load(Relaxed));
        if cached == OUTSIDE && !n.contains('\\') { return None; }
        let (_, ext) = n.rsplit_once('.')?;
        if !exts.iter().any(|e| ext.eq_ignore_ascii_case(e)) || excluded(idx, drive, rec, rules) {
            return None;
        }
        let p = full_path(idx, drive, rec);
        if cached == INSIDE { return Some(p); }
        let inside = p.to_lowercase().starts_with(&folder);
        if let Some(v) = entry.filter(|_| !n.contains('\\')) {
            v.store(if inside { INSIDE } else { OUTSIDE }, Relaxed);
        }
        inside.then_some(p)
    });
    format!("{LIST}ok\n{}", paths.join("\n"))
}

#[cfg(test)]
mod hit_key_tests {
    use super::*;

    #[test]
    fn folder_checks_keep_hard_links_and_file_exclusions_separate() {
        let mut idx = Index::new();
        idx.insert(1, 0, "Outside");
        idx.insert(2, 0, "Inside");
        idx.insert(3, 1, "a.txt");
        idx.insert(4, 1, "b.txt");
        idx.insert(5, 2, "show.txt");
        idx.insert(6, 2, "hide.txt");
        idx.insert(7, 2, "last.TXT");
        idx.insert(8, 2, "other.log");
        idx.insert(9, 0, "root.txt");
        idx.insert(10, 0, r"Inside\nested.txt");
        idx.insert(11, 0, "still-outside.txt");
        idx.insert(12, 999, "orphan.txt");
        idx.insert(128, 1, "end.txt"); // keep the first siblings in the same scan chunk
        idx.add_link(3, 2, "linked.txt");
        let rules = parse_excludes("hide.txt");
        let out = list_files(&idx, 'C', "c:/inside\u{2}txt", &rules);
        assert_eq!(out, "\u{2}ok\nC:\\Inside\\show.txt\nC:\\Inside\\last.TXT\nC:\\Inside\\nested.txt\nC:\\Inside\\linked.txt");
        assert!(list_files(&idx, 'C', "c:/outside\u{2}txt", &rules).contains("Outside\\a.txt"));
    }

    #[test]
    fn terms_that_say_nothing_new_are_dropped() {
        for (q, want) in [("a a a a", "a"), ("note notepad note", "note notepad"), ("x notepad note pad", "x notepad"), ("a *.txt txt *.txt", "a *.txt"), ("a *", "a *"), ("txt *.txt", "txt *.txt")] {
            let terms: Vec<String> = q.split(' ').map(String::from).collect();
            assert_eq!(needed(&terms).join(" "), want, "{q}");
            for n in ["a.txt", "Notepad.exe", "xnotepad", "txt.a", "aaa"] {
                assert_eq!(terms.iter().all(|t| term_matches(n, t)), needed(&terms).iter().all(|t| term_matches(n, t)), "{q} {n}");
            }
        }
    }

    fn lowered(name: &str, t: &str) -> (u8, u8, usize) {
        let n = name.to_lowercase();
        let stem = strip_app_ext(&n);
        let rank = if stem == t || n == t { 0 } else if n.starts_with(t) { 1 } else { 2 };
        (!is_launchable_ext(&n) as u8, rank, stem.len())
    }

    #[test]
    fn hit_key_matches_the_lowercased_name() {
        let names = ["Steam.exe.LNK", "steam", "STEAM.exe", "steamapps", "Steam.URL", "notes.txt", "x.lnk", ".exe", "a.exe.lnk",
            "Calc.CMD", "ÄPFEL.exe", "äpfel", "Résumé.lnk", "İstanbul.txt", "", "ab"];
        let terms = ["steam", "steam.exe", "steam.exe.lnk", "äpfel", "x", "", "*.lnk", "Steam", "résumé", "ab", "abc", "i̇stanbul"];
        for n in names {
            for t in terms {
                assert_eq!(hit_key(n, t), lowered(n, t), "{n:?} {t:?}");
            }
        }
    }
}
