//! Supply the active Explorer folder order without a temporary file or a long command line.
use super::*;
use std::{io::Write, process::{Command, Stdio}};
use winrust_common::photo_order::{FLAG, encode};

fn names<'a>(rows: &'a [Row], hidden: &'a [Vec<Row>]) -> impl Iterator<Item = &'a str> {
    rows.iter().flat_map(move |r| {
        // Folded detail groups retain their rows separately. Put them back at their heading.
        if r.hdr { hidden.get(r.grp as usize).map_or(&[][..], Vec::as_slice) }
        else { std::slice::from_ref(r) }
    }).filter(|r| !r.hdr && !r.dir && is_pic(Path::new(&r.name))).map(|r| r.name.as_str())
}

fn snapshot(p: &Path) -> Option<Vec<u8>> {
    // Desktop, search, archive and namespace launches keep their previous behavior.
    if desk() || ui::searching() { return None; }
    ST.with_borrow(|st| {
        if p.parent() != Some(st.dir.as_path()) || no_folder(&st.dir)
            || zipx::split_zip(&st.dir).is_some() || sh::is_portable(&st.dir) { return None; }
        let selected = p.file_name()?.to_str()?;
        if !names(&st.rows, &st.hidden).any(|name| name == selected) { return None; }
        encode(names(&st.rows, &st.hidden))
    })
}

pub(super) fn launch(exe: &Path, p: &Path) {
    let mut cmd = Command::new(exe);
    cmd.arg(p);
    if let Some(data) = snapshot(p) {
        // Old PhotoView builds ignore the extra argument; a closed pipe is harmless.
        if let Ok(mut child) = cmd.arg(FLAG).stdin(Stdio::piped()).spawn()
            && let Some(mut input) = child.stdin.take()
        {
            // A large album must not block the Explorer UI.
            let _ = std::thread::Builder::new().spawn(move || { let _ = input.write_all(&data); });
        }
    } else {
        let _ = cmd.spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_order_includes_folded_groups_skips_headers_folders_and_non_pictures() {
        let row = |name: &str, dir, hdr, grp| Row { name: name.into(), dir, hdr, grp, size: 0, time: 0, display_date: None, avail: 0, ntfs: 0, created: 0, duration: None, icon: -1, thumb: -2 };
        let rows = [row("Later", false, true, 0), row("10.jpg", false, false, 0),
            row("two.png", true, false, 0), row("Folded", false, true, 1),
            row("Older", false, true, 2), row("1.jpg", false, false, 2),
            row("notes.txt", false, false, 2)];
        let hidden = vec![vec![], vec![row("\u{4e2d}.png", false, false, 1)], vec![]];
        assert_eq!(names(&rows, &hidden).collect::<Vec<_>>(), ["10.jpg", "\u{4e2d}.png", "1.jpg"]);
    }
}
