//! A search term that asks for types of files: `ext:xlsx`, or several of them, `ext:xls,xlsx`. No file name holds a colon, so
//! no name is lost to it.

/// The types a lower-case term asks for, "" while they are still being typed. None: the term is about the name.
pub fn types_of(term: &str) -> Option<&str> {
    term.strip_prefix("ext:")
}

/// Whether `name` has one of `types`, written with or without their dot. When none is asked for, every name does.
pub fn has_type(name: &str, types: &str) -> bool {
    let ends_in = |t: &str| {
        let (n, t) = (name.as_bytes(), t.trim_start_matches('.').as_bytes());
        !t.is_empty() && n.len() > t.len() && n[n.len() - t.len() - 1] == b'.' && n[n.len() - t.len()..].eq_ignore_ascii_case(t)
    };
    types.is_empty() || types.split(',').any(ends_in)
}

#[cfg(test)]
mod tests {
    use super::super::{pin_first, sort_paths};
    use super::*;

    #[test]
    fn a_term_with_types_is_told_from_a_name() {
        for (term, want) in [("ext:xls,xlsx", Some("xls,xlsx")), ("ext:", Some("")), ("ext", None), ("next:a", None), ("*.xlsx", None), ("", None)] {
            assert_eq!(types_of(term), want, "{term}");
        }
    }

    #[test]
    fn the_end_of_a_name_is_its_type() {
        for (name, types, want) in [
            ("Report.XLSX", "xls,xlsx", true), ("report.xls", "xls,xlsx", true), ("report.xlsx.zip", "xls,xlsx", false), ("xlsx", "xlsx", false), (".xlsx", "xlsx", true),
            ("report.pdf", ".pdf", true), ("report.pdf", "xls,", false), ("report.", "xls,", false), ("report", "", true), ("backup.TAR.gz", "tar.gz", true), ("backupgz", "gz", false),
            ("報告.pdf", "pdf", true), ("a.é", "x", false), ("é", "x,xx,xxx", false),
        ] {
            assert_eq!(has_type(name, types), want, "{name} {types}");
        }
    }

    #[test]
    fn the_results_are_ranked_by_the_words_alone() {
        let mut paths = vec![r"D:\a report.xlsx".to_string(), r"D:\report 2026.xlsx".to_string()];
        sort_paths(&mut paths, "EXT:xlsx report");
        assert_eq!(paths, [r"D:\report 2026.xlsx", r"D:\a report.xlsx"]);
    }

    #[test]
    fn a_pinned_file_needs_the_type_too() {
        let pins = [r"D:\report.pdf".to_string(), r"D:\my report.xlsx".to_string()];
        let mut paths = vec![r"D:\report.xlsx".to_string(), r"D:\my report.xlsx".to_string()];
        assert_eq!(pin_first(&mut paths, "report ext:xls,xlsx", &pins, |_| true), 1);
        assert_eq!(paths, [r"D:\my report.xlsx", r"D:\report.xlsx"]);
    }
}
