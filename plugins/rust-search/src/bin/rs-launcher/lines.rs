//! Windows 11-style sections for the result list ("Best match", "Apps", "Commands", "Files") and the layout of the
//! visible lines. Pure: the painter, hit testing and keyboard navigation all ask the same functions.
use crate::*;

/// Heading height above a group of rows, logical px.
pub(crate) const HEADER_H: i32 = 30;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Header(String),
    Row(usize), // index into St::results
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Apps,
    Commands,
    Files,
}

impl Section {
    fn title(self) -> String {
        match self {
            Section::Apps => winrust_common::tr!("rust_search.apps").to_string(),
            Section::Commands => winrust_common::tr!("rust_search.commands").to_string(),
            Section::Files => winrust_common::tr!("rust_search.files").to_string(),
        }
    }
}

/// The section a result belongs to. Instant rows (calculator, tools, mods) are commands; Apps-folder entries and
/// Start-menu shortcuts are apps; everything the file services found is a file.
pub(crate) fn section(row: &str) -> Section {
    if quick::split(row).is_some() {
        Section::Commands
    } else if winrust_common::apps::id_of(row).is_some() || is_app(row) {
        Section::Apps
    } else {
        Section::Files
    }
}

/// The display lines for `results`. The first hit of a search is the "Best match"; the rest follow under their
/// section in the fixed order Apps, Commands, Files. A recent list has one "Recent" heading and Run mode is a plain
/// list of commands.
pub(crate) fn build(results: &[String], run: bool, recent: bool) -> Vec<Line> {
    if results.is_empty() {
        return Vec::new();
    }
    if run {
        return results.iter().enumerate().map(|(i, _)| Line::Row(i)).collect();
    }
    if recent {
        let mut v = vec![Line::Header(winrust_common::tr!("rust_search.recent").to_string())];
        v.extend((0..results.len()).map(Line::Row));
        return v;
    }
    let mut v = vec![Line::Header(winrust_common::tr!("rust_search.best_match").to_string()), Line::Row(0)];
    for sec in [Section::Apps, Section::Commands, Section::Files] {
        let rows: Vec<usize> = (1..results.len()).filter(|&i| section(&results[i]) == sec).collect();
        if rows.is_empty() {
            continue;
        }
        v.push(Line::Header(sec.title()));
        v.extend(rows.into_iter().map(Line::Row));
    }
    v
}

/// One line of the visible window: its index in the line list, its y offset from the top of the list and its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub line: usize,
    pub y: i32,
    pub h: i32,
}

fn height(line: &Line) -> i32 {
    match line {
        Line::Header(_) => HEADER_H,
        Line::Row(_) => ROW_H,
    }
}

/// The lines from `top` on that fit the list area: at most `max_rows` result rows and at most `max_h` logical px.
/// A section heading is only shown when its first row fits below it too (no dangling heading at the bottom).
pub(crate) fn window(lines: &[Line], top: usize, max_rows: usize, max_h: i32) -> Vec<Shown> {
    let mut out = Vec::new();
    let (mut y, mut rows) = (0, 0usize);
    for (i, line) in lines.iter().enumerate().skip(top) {
        let h = height(line);
        let need = match line {
            Line::Header(_) => HEADER_H + ROW_H,
            Line::Row(_) => ROW_H,
        };
        if rows >= max_rows.max(1) || y + need > max_h {
            break;
        }
        out.push(Shown { line: i, y, h });
        y += h;
        if matches!(line, Line::Row(_)) {
            rows += 1;
        }
    }
    out
}

pub(crate) fn line_of_row(lines: &[Line], row: usize) -> Option<usize> {
    lines.iter().position(|l| *l == Line::Row(row))
}

pub(crate) fn row_count(lines: &[Line]) -> usize {
    lines.iter().filter(|l| matches!(l, Line::Row(_))).count()
}

/// The row line before (`dir < 0`) or after (`dir > 0`) line `from`, skipping headings.
pub(crate) fn next_row(lines: &[Line], from: usize, dir: i32) -> Option<usize> {
    let mut i = from as isize + dir.signum() as isize;
    while i >= 0 && (i as usize) < lines.len() {
        if matches!(lines[i as usize], Line::Row(_)) {
            return Some(i as usize);
        }
        i += dir.signum() as isize;
    }
    None
}

/// One step up or down from result row `row`; returns the next result index.
pub(crate) fn step_row(lines: &[Line], row: usize, dir: i32) -> Option<usize> {
    let at = line_of_row(lines, row)?;
    let line = next_row(lines, at, dir)?;
    match &lines[line] {
        Line::Row(r) => Some(*r),
        Line::Header(_) => None,
    }
}

/// Start of the section `line` belongs to: the heading right above it when it is the first row of a section.
fn section_start(lines: &[Line], line: usize) -> usize {
    if line > 0 && matches!(lines[line - 1], Line::Header(_)) {
        line - 1
    } else {
        line
    }
}

/// The first visible line after the selection moved to result row `row`: unchanged when it is already on screen,
/// otherwise the list scrolls just enough to bring it in (to the bottom when moving down, with its section heading
/// when it starts one).
pub(crate) fn reveal(lines: &[Line], top: usize, max_rows: usize, max_h: i32, row: usize) -> usize {
    let Some(sel) = line_of_row(lines, row) else { return 0 };
    let win = window(lines, top, max_rows, max_h);
    if win.is_empty() {
        return section_start(lines, sel);
    }
    if win.iter().any(|s| s.line == sel) {
        return top.min(sel);
    }
    if sel < win[0].line {
        return section_start(lines, sel);
    }
    // below the window: make it the last visible row
    let rows_in = win.iter().filter(|s| matches!(lines[s.line], Line::Row(_))).count().max(1);
    let mut line = sel;
    for _ in 1..rows_in {
        match next_row(lines, line, -1) {
            Some(prev) => line = prev,
            None => break,
        }
    }
    let mut cand = section_start(lines, line);
    // a heading above the new first row eats a row slot: move the top down until the selected row fits again
    while !window(lines, cand, max_rows, max_h).iter().any(|s| s.line == sel) {
        match next_row(lines, cand, 1) {
            Some(next) if next <= sel => cand = next,
            _ => break,
        }
    }
    cand
}

/// The result row at logical y `dy` below the top of the list; headings are not selectable.
pub(crate) fn row_at(lines: &[Line], top: usize, max_rows: usize, max_h: i32, dy: f32) -> Option<usize> {
    window(lines, top, max_rows, max_h)
        .into_iter()
        .find(|s| dy >= s.y as f32 && dy < (s.y + s.h) as f32)
        .and_then(|s| match lines[s.line] {
            Line::Row(r) => Some(r),
            Line::Header(_) => None,
        })
}

/// `(first visible row ordinal, visible rows, total rows)` for the slim scrollbar.
pub(crate) fn scroll_state(lines: &[Line], top: usize, max_rows: usize, max_h: i32) -> (usize, usize, usize) {
    let total = row_count(lines);
    let win = window(lines, top, max_rows, max_h);
    let visible = win.iter().filter(|s| matches!(lines[s.line], Line::Row(_))).count();
    let first = lines.iter().take(top.min(lines.len())).filter(|l| matches!(l, Line::Row(_))).count();
    (first, visible, total)
}

/// Number of result rows the window shows from `top` (one Page Up / Page Down step).
pub(crate) fn page(lines: &[Line], top: usize, max_rows: usize, max_h: i32) -> usize {
    window(lines, top, max_rows, max_h).iter().filter(|s| matches!(lines[s.line], Line::Row(_))).count().max(1)
}

/// Brings `top` back to a row line when the results shrank or the list moved.
pub(crate) fn clamp_top(lines: &[Line], top: usize) -> usize {
    if lines.is_empty() {
        return 0;
    }
    let top = top.min(lines.len() - 1);
    match lines[top] {
        Line::Row(_) => top,
        Line::Header(_) => (top..lines.len()).find(|&i| matches!(lines[i], Line::Row(_))).unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> Vec<String> {
        (0..n).map(|i| format!(r"C:\Users\jay\Documents\file{i}.txt")).collect()
    }

    #[test]
    fn search_results_are_best_match_then_sections() {
        let res = vec![
            quick::row("= 4", "Calculator", "\u{E8EF}", "copy:4"),
            r"C:\Users\jay\Documents\notes.txt".into(),
            r"C:\Users\jay\Documents\report.pdf".into(),
            quick::row("Kill", "kill <name>", "\u{E711}", "kill:foo"),
            r"C:\Users\jay\Documents\report-old.pdf".into(),
        ];
        let lines = build(&res, false, false);
        assert!(matches!(&lines[0], Line::Header(t) if t == winrust_common::tr!("rust_search.best_match")));
        assert_eq!(lines[1], Line::Row(0));
        // fixed section order: Commands (remaining instant rows), then Files; no Apps here
        let heads: Vec<&str> = lines.iter().filter_map(|l| if let Line::Header(t) = l { Some(t.as_str()) } else { None }).collect();
        assert_eq!(heads.len(), 3);
        assert_eq!(heads[1], winrust_common::tr!("rust_search.commands"));
        assert_eq!(heads[2], winrust_common::tr!("rust_search.files"));
        // rows under the Commands heading are the instant row 3; the files follow in their original order
        let h = lines.iter().position(|l| *l == Line::Header(winrust_common::tr!("rust_search.commands").to_string())).unwrap();
        assert_eq!(lines[h + 1], Line::Row(3));
        let f = lines.iter().position(|l| *l == Line::Header(winrust_common::tr!("rust_search.files").to_string())).unwrap();
        assert_eq!(&lines[f + 1..], &[Line::Row(1), Line::Row(2), Line::Row(4)]);
        // every result appears exactly once
        let mut got: Vec<usize> = lines.iter().filter_map(|l| if let Line::Row(r) = l { Some(*r) } else { None }).collect();
        got.sort();
        assert_eq!(got, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn recent_gets_one_heading_and_run_mode_none() {
        let res = rows(3);
        let recent = build(&res, false, true);
        assert_eq!(recent.len(), 4);
        assert!(matches!(&recent[0], Line::Header(t) if t == winrust_common::tr!("rust_search.recent")));
        assert!(recent[1..].iter().all(|l| matches!(l, Line::Row(_))));
        let run = build(&res, true, false);
        assert_eq!(run.len(), 3);
        assert!(run.iter().all(|l| matches!(l, Line::Row(_))));
        assert!(build(&[], false, false).is_empty());
    }

    #[test]
    fn window_keeps_headings_with_their_first_row_and_respects_the_height() {
        // Best match (30 + 52) + Files heading (30) + rows (52 each) within 320 px: 82 + 30 + 4*52 = 320
        let lines = build(&rows(12), false, false);
        let win = window(&lines, 0, 6, CONTENT_H);
        assert_eq!(win.iter().filter(|s| matches!(lines[s.line], Line::Row(_))).count(), 5, "{win:?}");
        assert_eq!(win.len(), 7, "two headings and five rows");
        assert_eq!(win.last().map(|s| s.y + s.h), Some(CONTENT_H));
        assert!(matches!(lines[win[2].line], Line::Header(_)));
        // scrolled to the end: no heading without a row under it
        let win = window(&lines, 3, 6, CONTENT_H);
        assert!(win.iter().all(|s| matches!(lines[s.line], Line::Row(_))));
        assert_eq!(win.len(), 6);
        assert_eq!(win.last().map(|s| s.y + s.h), Some(6 * ROW_H));
        // a heading that would be the last line of the window is dropped: room for Best match + row 0, none for the Files heading with its row
        let win = window(&lines, 0, 6, HEADER_H + ROW_H + HEADER_H);
        assert_eq!(win.last().map(|s| s.line), Some(1), "Files heading without room for its first row is not shown: {win:?}");
    }

    #[test]
    fn navigation_skips_headings_and_reveals_the_selected_row() {
        let res = vec![
            quick::row("= 4", "Calculator", "\u{E8EF}", "copy:4"),
            r"C:\Users\jay\Documents\a.txt".into(),
            r"C:\Users\jay\Documents\b.txt".into(),
            r"C:\Users\jay\Documents\c.txt".into(),
            r"C:\Users\jay\Documents\d.txt".into(),
            r"C:\Users\jay\Documents\e.txt".into(),
            r"C:\Users\jay\Documents\f.txt".into(),
        ];
        let lines = build(&res, false, false); // best match 0, Commands (row 0), Files rows 1..=6
        assert_eq!(step_row(&lines, 0, 1), Some(1), "the next row is the first file, not the heading");
        assert_eq!(step_row(&lines, 1, -1), Some(0));
        assert_eq!(step_row(&lines, 0, -1), None);
        assert_eq!(step_row(&lines, 6, 1), None);
        // walk down to the last row: the window follows and always contains the selection
        let mut top = 0;
        for r in 0..7 {
            top = reveal(&lines, top, MAX_ROWS, CONTENT_H, r);
            let win = window(&lines, top, MAX_ROWS, CONTENT_H);
            let sel = line_of_row(&lines, r).unwrap();
            assert!(win.iter().any(|s| s.line == sel), "row {r} not visible from top {top}: {win:?}");
            assert!(matches!(lines[top], Line::Row(_) | Line::Header(_)));
        }
        // and back up
        for r in (0..7).rev() {
            top = reveal(&lines, top, MAX_ROWS, CONTENT_H, r);
            let win = window(&lines, top, MAX_ROWS, CONTENT_H);
            let sel = line_of_row(&lines, r).unwrap();
            assert!(win.iter().any(|s| s.line == sel), "row {r} not visible from top {top}");
        }
    }

    #[test]
    fn hit_testing_returns_rows_only_and_never_headings() {
        let lines = build(&rows(8), false, false);
        // line 0: "Best match" heading 0..30, line 1: row 0 at 30..82, line 2: "Files" heading 82..112, row 1 at 112..164
        let (h, r) = (HEADER_H as f32, ROW_H as f32);
        assert_eq!(row_at(&lines, 0, MAX_ROWS, CONTENT_H, 10.0), None);
        assert_eq!(row_at(&lines, 0, MAX_ROWS, CONTENT_H, h + 10.0), Some(0));
        assert_eq!(row_at(&lines, 0, MAX_ROWS, CONTENT_H, h + r + 10.0), None, "the Files heading is not a row");
        assert_eq!(row_at(&lines, 0, MAX_ROWS, CONTENT_H, 2.0 * h + r + 10.0), Some(1));
        assert_eq!(row_at(&lines, 0, MAX_ROWS, CONTENT_H, 500.0), None, "below the window");
    }

    #[test]
    fn scroll_state_counts_rows_for_the_thumb() {
        let lines = build(&rows(20), false, false);
        let (first, visible, total) = scroll_state(&lines, 0, MAX_ROWS, CONTENT_H);
        assert_eq!((first, total), (0, 20));
        assert!((4..=MAX_ROWS).contains(&visible));
        let top = reveal(&lines, 0, MAX_ROWS, CONTENT_H, 19);
        let (first, _, _) = scroll_state(&lines, top, MAX_ROWS, CONTENT_H);
        assert!(first + visible <= total);
        assert!(first > 10, "scrolled well down: {first}");
        assert_eq!(clamp_top(&lines, top), top);
    }
}
