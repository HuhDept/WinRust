//! Match-quality ordering for file results: exact and prefix hits first, then word-start and inside matches,
//! shorter names before longer ones, and only then the place-kind order of `place` (documents before folders, ...).
use crate::*;

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn lower(s: &str) -> String {
    s.chars().map(fold).collect()
}

fn score_name(name: &str, q: &str) -> (u8, usize) {
    let l = lower(name);
    let stem = l.rsplit_once('.').map_or(l.as_str(), |(s, _)| s);
    let rank = if l == q || stem == q {
        0
    } else if l.starts_with(q) || stem.starts_with(q) {
        1
    } else if word_start(&l, q) {
        2
    } else if l.contains(q) {
        3
    } else {
        4
    };
    (rank, l.chars().count())
}

/// The query appears right after a non-alphanumeric character (space, dash, underscore, dot, bracket...).
fn word_start(hay: &str, q: &str) -> bool {
    let hc: Vec<char> = hay.chars().collect();
    let qc: Vec<char> = q.chars().collect();
    if qc.is_empty() || qc.len() > hc.len() {
        return false;
    }
    (1..=hc.len() - qc.len()).any(|i| !hc[i - 1].is_alphanumeric() && hc[i..i + qc.len()] == qc[..])
}

/// Quality of one path for the (lowercase, trimmed) query: `(rank, length of the file name)`.
pub(crate) fn score(path: &str, q: &str) -> (u8, usize) {
    let name = path.rsplit('\\').next().unwrap_or(path);
    score_name(name, q)
}

/// `paths` best first. All results already match the query; this only decides which ones are seen first.
pub(crate) fn best(mut paths: Vec<String>, query: &str) -> Vec<String> {
    let q = lower(query.trim());
    if q.is_empty() {
        return place::ordered(paths);
    }
    paths.sort_by_cached_key(|p| {
        let (rank, len) = score(p, &q);
        (rank, len.min(64), place::kind_of(p))
    });
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_prefix_matches_come_before_word_starts_and_inside_matches() {
        let paths: Vec<String> = [
            r"C:\x\my_report_final.pdf",
            r"C:\x\annual report.pdf",
            r"C:\x\report-2026.docx",
            r"C:\x\report.pdf",
            r"C:\x\unrelated-reporting.txt",
            r"C:\x\other.doc",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let got = best(paths, "report");
        let names: Vec<&str> = got.iter().map(|p| p.rsplit('\\').next().unwrap()).collect();
        assert_eq!(names, ["report.pdf", "report-2026.docx", "annual report.pdf", "my_report_final.pdf", "unrelated-reporting.txt", "other.doc"]);
    }

    #[test]
    fn matching_ignores_case_and_prefers_shorter_names_of_equal_quality() {
        let got = best(vec![r"C:\x\REPORTING-GUIDE.PDF".into(), r"C:\x\Report.PDF".into(), r"C:\x\Readme.txt".into()], "report");
        let names: Vec<&str> = got.iter().map(|p| p.rsplit('\\').next().unwrap()).collect();
        assert_eq!(names, ["Report.PDF", "REPORTING-GUIDE.PDF", "Readme.txt"]);
        assert_eq!(score(r"C:\x\Report.md", "report"), (0, 9), "the extension is not part of the stem match");
        assert_eq!(score(r"C:\x\photo-2026.png", "2026").0, 2);
        assert_eq!(score(r"C:\x\2026photo.png", "2026").0, 1);
    }

    #[test]
    fn kind_order_breaks_ties_of_equal_match_quality() {
        // same name, different places: the user's document wins over a copy under Program Files
        let got = best(vec![r"C:\Program Files\App\notes.txt".into(), r"C:\Users\jay\Documents\notes.txt".into()], "notes");
        assert_eq!(got[0], r"C:\Users\jay\Documents\notes.txt");
        let empty = vec![r"C:\x\a.txt".to_string(), r"C:\x\b.txt".to_string()];
        assert_eq!(best(empty.clone(), "  "), place::ordered(empty));
    }
}
