//! The place of every folder, worked out once: thousands of hits share their folders.
use super::*;
use crate::place::{Kind, Place, kind};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// By number, as `seen` holds them from 1 on.
const PLACES: [Place; 8] = [Place::Root, Place::Users, Place::Profile, Place::Top, Place::Own, Place::Other, Place::Programs, Place::Parts];

pub(crate) struct Places<'a> {
    idx: &'a Index,
    drive: char,
    seen: Vec<AtomicU8>, // by record, 0 = not looked at yet; the threads of a search share what they find
}

impl<'a> Places<'a> {
    pub(crate) fn new(idx: &'a Index, drive: char) -> Self {
        Self { idx, drive, seen: (0..idx.ents.len()).map(|_| AtomicU8::new(0)).collect() }
    }

    pub(crate) fn kind(&self, rec: u32, name: &str) -> Kind {
        let at = self.idx.get(rec).map_or(Place::Root, |(parent, _)| self.inside(parent));
        kind(at, name, || full_path(self.idx, self.drive, rec))
    }

    /// The place of what lies in folder `rec`.
    fn inside(&self, rec: u32) -> Place {
        let (mut unknown, mut at) = (Vec::new(), rec);
        let mut place = loop {
            let known = self.seen.get(at as usize).map_or(0, |s| s.load(Relaxed));
            if let Some(p) = usize::from(known).checked_sub(1).and_then(|i| PLACES.get(i)) { break *p; }
            // the root is no record
            let Some((parent, name)) = self.idx.get(at) else { break Place::Root };
            unknown.push((at, name));
            at = parent;
            if unknown.len() > 256 { return Place::Other; } // a cycle in a corrupt index
        };
        for (rec, name) in unknown.into_iter().rev() {
            place = place.step(name);
            if let Some(s) = self.seen.get(rec as usize) { s.store(place as u8, Relaxed); }
        }
        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::kind_of;
    use std::collections::{HashMap, HashSet};

    /// An index of these paths and of the folders they lie in.
    fn index(paths: &[String]) -> Index {
        let (mut idx, mut known) = (Index::new(), HashMap::new());
        for path in paths {
            let (mut parent, mut so_far) = (0, String::new());
            for name in path.split('\\').skip(1) {
                so_far = format!("{so_far}\\{name}");
                let next = known.len() as u64 + 1;
                parent = *known.entry(so_far.clone()).or_insert_with(|| {
                    idx.insert(next, parent, name);
                    next
                });
            }
        }
        idx
    }

    fn find(idx: &Index, q: &str) -> (Vec<String>, usize) {
        query(idx, 'C', &q.split(' ').map(String::from).collect::<Vec<_>>(), &[])
    }

    #[test]
    fn a_word_in_thousands_of_names_still_finds_the_users_documents() {
        let mine = [r"C:\Users\me\OneDrive - Contoso\Clients\Sales report 2026, final version.docx", r"C:\Users\me\Documents\Notes on the report.pdf"];
        let mut paths = mine.map(String::from).to_vec();
        for i in 0..1200 {
            paths.push(format!(r"C:\Program Files\App {i}\report.exe"));
            paths.push(format!(r"C:\Windows\System32\report{i}.dll"));
            paths.push(format!(r"C:\Users\me\Documents\site\node_modules\p{i}\report.pdf"));
        }
        let (found, total) = find(&index(&paths), "report");
        assert_eq!(total, 3602);
        assert_eq!(found[..2], mine);
        assert!(found[2..].iter().all(|p| p.ends_with(r"\report.exe")), "the programs come next, whatever else has the word");
    }

    #[test]
    fn programs_and_documents_then_exe_files_then_the_rest() {
        let want = [
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\My budget.lnk",
            r"C:\Users\me\Desktop\Household budget.lnk",
            r"C:\Users\me\OneDrive - Contoso\The budget of 2026.xlsx",
            r"C:\Users\me\house\Our second budget.docx",
            r"C:\Users\me\Documents\Another budget.pdf",
            r"C:\Users\me\OneDrive - Contoso\Budgets",
            r"C:\Users\me\house\Our budget.pdf",
            r"C:\Users\me\Downloads\budget.zip",
            r"C:\Work\budget.txt",
            r"C:\Program Files\Budget app\budget.exe",
            r"C:\Users\me\Documents\app\budget.ts",
            r"C:\Windows\budget.dll",
            r"C:\Users\me\Documents\app\node_modules\x\budget.pdf",
        ];
        let paths: Vec<String> = want.iter().rev().map(|p| p.to_string()).collect();
        let found = find(&index(&paths), "budget").0;
        assert_eq!(found.into_iter().filter(|p| p != r"C:\Program Files\Budget app").collect::<Vec<_>>(), want);
    }

    #[test]
    fn a_common_word_leaves_room_for_every_kind() {
        assert_eq!(ROOM.iter().sum::<usize>(), SHOW);
        let mut paths = Vec::new();
        for i in 0..300 {
            paths.push(format!(r"C:\Users\me\Documents\setup {i}.docx"));
            paths.push(format!(r"C:\Users\me\Downloads\setup {i}.zip"));
            paths.push(format!(r"C:\Work\setup {i}.pdf"));
            paths.push(format!(r"C:\Program Files\App {i}\setup.exe"));
            paths.push(format!(r"C:\Windows\setup{i}.dll"));
        }
        let kinds: Vec<Kind> = find(&index(&paths), "setup").0.iter().map(|p| kind_of(p)).collect();
        // what nobody needs goes to the best kind
        assert_eq!(kinds, [vec![Kind::OwnOffice; 72], vec![Kind::Paper; 10], vec![Kind::OwnLoose; 8], vec![Kind::Executable; 10]].concat());
    }

    #[test]
    fn pages_of_mixed_kinds_give_every_hit_once() {
        let mut paths = Vec::new();
        for i in 0..700 {
            paths.push(format!(r"C:\Users\me\Pictures\photo{i}.jpg"));
            paths.push(format!(r"C:\Program Files\P{i}\photo.exe"));
            paths.push(format!(r"C:\Windows\photo{i}.dll"));
        }
        let idx = index(&paths);
        let pages: Vec<String> = (0..21).flat_map(|n| query_page(&idx, 'C', &["photo".into()], &[], n * SHOW).0).collect();
        assert_eq!((pages.len(), pages.iter().collect::<HashSet<_>>().len()), (2100, 2100));
        let kinds: Vec<Kind> = pages.iter().map(|p| kind_of(p)).collect();
        assert!(kinds[..SHOW].is_sorted() && kinds[SHOW..].is_sorted(), "after the first answer a later page never holds a better kind");
    }

    #[test]
    fn folders_are_remembered_with_the_same_answer_as_every_path_read() {
        assert!(PLACES.iter().enumerate().all(|(i, p)| *p as usize == i + 1));
        let names = ["Users", "me", "AppData", "Documents", "OneDrive - Contoso", "node_modules", "Windows", ".git", "Work", "a.pdf", "b.exe", "c.lnk", "d.ts"];
        let mut idx = Index::new();
        // every name in folders of every depth
        for rec in 1..30_000u64 { idx.insert(rec, if rec < 14 { 0 } else { rec / 13 }, names[(rec % 13) as usize]); }
        idx.add_link(29_000, 4, "second name.pdf");
        idx.sort_links();
        let places = Places::new(&idx, 'C');
        let kinds = idx.par_filter_map(|rec, n| Some((rec, places.kind(rec, n))));
        assert_eq!(kinds.len(), 30_000);
        for (rec, kind) in kinds { assert_eq!(kind, kind_of(&full_path(&idx, 'C', rec)), "{}", full_path(&idx, 'C', rec)); }
    }

    #[test]
    fn a_circle_of_folders_ends() {
        let mut idx = Index::new();
        for (rec, parent) in [(1, 2), (2, 1), (3, 1)] { idx.insert(rec, parent, "loop.pdf"); }
        assert_eq!(Places::new(&idx, 'C').kind(3, "loop.pdf"), Kind::Paper);
    }
}
