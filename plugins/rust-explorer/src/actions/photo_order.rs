//! Supply the active Explorer folder order without a temporary file or a long command line.
use super::*;
use std::{io::Write, process::{Command, Stdio}};
use windows_sys::Win32::Foundation::{S_FALSE, S_OK};
use windows_sys::Win32::UI::Shell::{ASSOCF_NONE, ASSOCF_NOTRUNCATE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
use winrust_common::photo_order::{FLAG, encode};

fn query_exe(dot_ext: &[u16], verb: *const u16) -> Option<String> {
    let mut len = 0u32;
    let hr = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, dot_ext.as_ptr(), verb, ptr::null_mut(), &mut len) };
    if (hr != S_OK && hr != S_FALSE) || !(1..=4096).contains(&len) { return None; }
    let mut buf = vec![0u16; len as usize];
    let hr = unsafe { AssocQueryStringW(ASSOCF_NOTRUNCATE, ASSOCSTR_EXECUTABLE, dot_ext.as_ptr(), verb, buf.as_mut_ptr(), &mut len) };
    if hr != S_OK { return None; }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..end]);
    (!s.is_empty()).then_some(s)
}

fn resolved_exe(ext: &str) -> Option<String> {
    let dot_ext = w(&format!(".{ext}"));
    let open = w("open");
    query_exe(&dot_ext, open.as_ptr()).or_else(|| query_exe(&dot_ext, ptr::null()))
}

fn norm_exe(s: &str) -> String {
    let s = s.trim().trim_matches('"').replace('/', "\\").to_lowercase();
    if let Some(rest) = s.strip_prefix(r"\\?\unc\") {
        format!(r"\\{rest}")
    } else {
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
    }
}

fn same_exe(resolved: Option<&str>, exe: &Path) -> bool {
    let Some(resolved) = resolved else { return false };
    let a = norm_exe(resolved);
    let b = norm_exe(&exe.to_string_lossy());
    !a.is_empty() && a == b
}

/// True only when Windows' effective default executable for `path`'s extension is `exe` (#5516).
pub(super) fn is_default_viewer(path: &Path, exe: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()).filter(|e| !e.is_empty()) else { return false };
    same_exe(resolved_exe(ext).as_deref(), exe)
}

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
        let row = |name: &str, dir, hdr, grp| Row { name: name.into(), dir, hdr, grp, size: 0, time: 0, display_date: None, avail: 0, created: 0, duration: None, icon: -1, thumb: -2 };
        let rows = [row("Later", false, true, 0), row("10.jpg", false, false, 0),
            row("two.png", true, false, 0), row("Folded", false, true, 1),
            row("Older", false, true, 2), row("1.jpg", false, false, 2),
            row("notes.txt", false, false, 2)];
        let hidden = vec![vec![], vec![row("\u{4e2d}.png", false, false, 1)], vec![]];
        assert_eq!(names(&rows, &hidden).collect::<Vec<_>>(), ["10.jpg", "\u{4e2d}.png", "1.jpg"]);
    }

    #[test]
    fn default_viewer_matches_only_when_resolved_exe_matches_photoview_path() {
        let pv = Path::new(r"C:\Program Files\photoview\photoview.exe");
        assert!(same_exe(Some(r"C:\Program Files\photoview\photoview.exe"), pv));
        assert!(same_exe(Some(r#" "c:/program files/photoview/PHOTOVIEW.EXE" "#), pv));
        assert!(same_exe(Some(r"\\?\C:\Program Files\photoview\photoview.exe"), pv));
        assert!(same_exe(Some(r"\\?\UNC\server\share\photoview.exe"), Path::new(r"\\server\share\photoview.exe")));
        assert!(same_exe(Some(r"C:\Users\JÖRG\photoview.exe"), Path::new(r"C:\Users\Jörg\photoview.exe")));
        assert!(!same_exe(Some(r"C:\Program Files\qimgv\qimgv.exe"), pv));
        assert!(!same_exe(Some(r"D:\Other\photoview.exe"), pv));
        assert!(!same_exe(Some(""), pv));
        assert!(!same_exe(None, pv));
        assert!(!is_default_viewer(Path::new(r"C:\pics\noext"), pv));
        assert!(!is_default_viewer(Path::new(r"C:\pics\trailing."), pv));
    }
}
