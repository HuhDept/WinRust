//! Which rows are shown and in what order.
use crate::listing::Row;
use std::{collections::HashMap, rc::Rc};
use winrust_common::{files::name_key, search::{is_wildcard, wildcard_match}, type_name::type_text};

/// The column the rows are sorted by, and whether the other way round.
pub(super) type Order = (usize, bool);

/// The same rule as in the explorer (its state.rs): "hidden" and "system" together mark a protected file, "system" alone hides nothing.
/// `show` = the hidden files, among them the protected ones.
pub(super) fn concealed(attrs: u32, show: (bool, bool)) -> bool {
    let (hidden, system) = (attrs & 2 != 0, attrs & 4 != 0);
    hidden && !(show.0 && (show.1 || !system))
}

/// The masks of a type filter like "*.jpg;*.png", or the one that was typed, and whether each has a wildcard that is not just its beginning.
/// `spec` is lowercase; "" is no file.
fn masks(spec: &str) -> Vec<(&str, bool)> { spec.split(';').map(str::trim).filter(|m| !m.is_empty()).map(|m| (m, is_wildcard(m))).collect() }

fn matches(name: &str, masks: &[(&str, bool)]) -> bool {
    masks.iter().any(|&(mask, wild)| match mask.strip_prefix('*') {
        Some("" | ".*") => true, // "*.*" has always meant every file
        _ if wild => wildcard_match(name, mask),
        Some(end) => name.len().checked_sub(end.len()).and_then(|i| name.get(i..)).is_some_and(|s| s.eq_ignore_ascii_case(end)),
        None => name.eq_ignore_ascii_case(mask),
    })
}

/// Whether `name` has `part`, which is lowercase, in it. An ASCII name is not copied.
fn holds(name: &str, part: &str) -> bool {
    if !name.is_ascii() { return name.to_lowercase().contains(part); }
    let Some(&first) = part.as_bytes().first() else { return true };
    name.as_bytes().windows(part.len()).any(|w| w[0].to_ascii_lowercase() == first && w.eq_ignore_ascii_case(part.as_bytes()))
}

/// Rows with the same one have the same type: its ending; as in the text of the column, a dot at the start of a name begins none.
fn kind(r: &Row) -> String {
    match r.name.rsplit_once('.') {
        _ if let Some(d) = &r.drive => d.kind.to_lowercase(),
        Some((stem, end)) if !r.dir && !stem.is_empty() => end.to_lowercase(),
        _ => String::new(),
    }
}

/// The rows to show: every folder and the files of `mask`, if `query` is in their name. `rows` come folders first and by name; that stays the
/// order of what is equal, and folders stay first.
pub(super) fn arrange(rows: &[Row], query: &str, mask: &str, (column, down): Order, show: (bool, bool)) -> Vec<u32> {
    let (query, mask) = (query.trim().to_lowercase(), mask.to_lowercase());
    let (masks, wild) = (masks(&mask), query.contains(['*', '?']));
    let row = |i: &u32| &rows[*i as usize];
    let mut out: Vec<u32> = (0..rows.len() as u32).filter(|i| {
        let r = row(i);
        let name = r.drive.as_ref().map_or(&r.name, |d| &d.title);
        !concealed(r.attrs, show) && (r.dir || matches(&r.name, &masks)) && if wild { wildcard_match(name, &query) } else { holds(name, &query) }
    }).collect();
    let files = out.partition_point(|i| row(i).dir);
    let (folders, files) = out.split_at_mut(files);
    for part in [folders, files] {
        match column {
            1 => part.sort_by_key(|i| { let r = row(i); r.drive.as_ref().map_or(r.time, |d| d.cap.map_or(0, |c| c.0)) }), // a drive has its free space there
            2 => { // as in the explorer: by the text of the column, then by the ending. Each type is named once, not each row
                let mut keys = HashMap::new();
                part.sort_by_cached_key(|i| {
                    let r = row(i);
                    let text = || r.drive.as_ref().map_or_else(|| type_text(&r.name, r.dir), |d| d.kind.into());
                    Rc::clone(keys.entry(kind(r)).or_insert_with_key(|end| Rc::new((name_key(&text()), end.clone()))))
                });
            }
            3 => part.sort_by_key(|i| row(i).size),
            _ => {}
        }
        if down { part.reverse(); }
    }
    out
}

/// The first row at or after `start`, then from the top, one of whose names begins with `typed`; case is ignored.
pub(super) fn find<'a, N: IntoIterator<Item = &'a str>>(len: usize, start: usize, typed: &str, names: impl Fn(usize) -> N) -> Option<usize> {
    let typed = typed.to_lowercase();
    if typed.is_empty() { return None; }
    let begins = |name: &str| {
        if name.contains('Σ') { return name.to_lowercase().starts_with(&typed); } // its lowercase depends on what follows
        let mut have = name.chars().flat_map(char::to_lowercase);
        typed.chars().all(|c| have.next() == Some(c))
    };
    (0..len).map(|k| (start.min(len)+k) % len).find(|&i| names(i).into_iter().any(begins))
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::drives::Drive;

    fn row(name: &str, dir: bool, size: u64, time: u64, attrs: u32) -> Row { Row { name: name.into(), dir, size, time, attrs, drive: None } }

    fn names(rows: &[Row], query: &str, mask: &str, order: Order, show: (bool, bool)) -> String {
        arrange(rows, query, mask, order, show).into_iter().map(|i| rows[i as usize].name.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_mask_is_endings_names_or_wildcards() {
        for (name, spec, want) in [("家.JPG", "*.jpeg; *.jpg", true), ("invoice.pdf.exe", "*.pdf", false), ("é", "*.txt", false), ("README", "*.*", true), ("README", "*", true),
            ("readme", "readme", true), ("readme.txt", "readme", false), ("a.txt", "", false), ("a.txt", ";", false), ("Report 1.pdf", "report*.pdf", true), ("img_1.jpg", "*.png;img_?.jpg", true)] {
            assert_eq!(matches(name, &masks(spec)), want, "{name} {spec}");
        }
    }

    #[test]
    fn folders_come_first_and_equal_rows_stay_in_the_order_of_their_names() {
        let rows = [row("b", true, 0, 5, 0), row("c", true, 0, 9, 0), row("1.txt", false, 7, 3, 0), row("2.jpg", false, 7, 1, 0), row("3.TXT", false, 1, 3, 0)];
        let by = |order| names(&rows, "", "*.*", order, (false, false));
        assert_eq!(by((0, false)), "b c 1.txt 2.jpg 3.TXT");
        assert_eq!(by((0, true)), "c b 3.TXT 2.jpg 1.txt");
        assert_eq!(by((1, false)), "b c 2.jpg 1.txt 3.TXT");
        assert_eq!(by((1, true)), "c b 3.TXT 1.txt 2.jpg");
        // "Application" and "Application extension": the names Windows gives them, not their endings
        let rows = [row("b", true, 0, 0, 0), row("1.dll", false, 0, 0, 0), row("2.exe", false, 0, 0, 0), row("3.DLL", false, 0, 0, 0), row("4.exe", false, 0, 0, 0)];
        assert_eq!(names(&rows, "", "*.*", (2, false), (false, false)), "b 2.exe 4.exe 1.dll 3.DLL");
        assert_eq!(by((3, false)), "b c 3.TXT 1.txt 2.jpg");
    }

    #[test]
    fn a_query_leaves_out_folders_too_and_a_mask_only_files() {
        let rows = [row("Bilder", true, 0, 0, 0), row("Übung", true, 0, 0, 0), row("bild.png", false, 0, 0, 0), row("text.txt", false, 0, 0, 0)];
        let q = |query, mask| names(&rows, query, mask, (0, false), (false, false));
        assert_eq!(q("", ""), "Bilder Übung", "folders only");
        assert_eq!(q("", "*.txt"), "Bilder Übung text.txt");
        assert_eq!(q(" BILD ", "*.*"), "Bilder bild.png");
        assert_eq!(q("übu", "*.*"), "Übung");
        assert_eq!(q("*.png", "*.*"), "bild.png", "a term with wildcards covers the whole name");
        assert_eq!(q("b*d*", "*.*"), "Bilder bild.png");
    }

    #[test]
    fn hidden_rows_follow_both_switches_and_drives_are_found_by_their_title() {
        let rows = [row("h", false, 0, 0, 2), row("p", false, 0, 0, 6), row("s", false, 0, 0, 4)];
        for (show, want) in [((false, false), "s"), ((false, true), "s"), ((true, false), "h s"), ((true, true), "h p s")] { assert_eq!(names(&rows, "", "*", (0, false), show), want); }
        let drive = |root: &str, title: &str, free| Row { drive: Some(Box::new(Drive { root: root.into(), title: title.into(), kind: "", cap: Some((free, 9)), icon: 0, sys: 0 })), ..row(root, true, 9, 0, 0) };
        let rows = [drive("C:\\", "System (C:)", 5), drive("D:\\", "Data (D:)", 2)];
        assert_eq!(names(&rows, "sys", "", (0, false), (false, false)), "C:\\");
        assert_eq!(names(&rows, "", "", (1, false), (false, false)), "D:\\ C:\\", "by free space");
    }

    #[test]
    fn typing_goes_on_from_the_row_after_and_round() {
        let rows = [["notes.txt"], ["Übung"], ["Report"], ["reports"]];
        let at = |start, typed| find(rows.len(), start, typed, |i| rows[i]);
        assert_eq!([at(0, "rep"), at(3, "REP"), at(0, "ü"), at(2, "n"), at(9, "n"), at(0, "x"), at(0, "")], [Some(2), Some(3), Some(1), Some(0), Some(0), None, None]);
        assert_eq!(find(0, 0, "a", |_| [""]), None);
    }

    /// cargo test --release -p winrust-picker --lib -- --ignored --nocapture arrange_100
    #[test]
    #[ignore = "a measurement"]
    fn arrange_100_000_rows() {
        let rows: Vec<Row> = (0..100_000u64).map(|i| row(&format!("Holiday picture {i:06} from the beach.{}", ["jpg", "png", "txt", "docx"][i as usize % 4]), i < 5000, i*7919 % 1_000_003, i*104_729 % 1_000_003, 0)).collect();
        for (what, query, mask, order) in [("all", "", "*.*", (0, false)), ("query", "beach", "*.*", (0, false)), ("query, none", "zebra", "*.*", (0, false)), ("wildcard", "*99*jpg", "*.*", (0, false)),
            ("8 endings", "", "*.bmp;*.gif;*.tif;*.tiff;*.webp;*.jpeg;*.jpg;*.png", (0, false)), ("by date", "", "*.*", (1, true)), ("by type", "", "*.*", (2, false)), ("by size", "", "*.*", (3, false))] {
            let best = (0..10).map(|_| { let t = std::time::Instant::now(); std::hint::black_box(arrange(&rows, query, mask, order, (false, false))); t.elapsed() }).min().unwrap();
            println!("{what}: {best:?}");
        }
    }
}
