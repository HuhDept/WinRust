//! The launcher as a command bar, step 3: files, from WinRust's search service (rust-search's `rs.exe --serve`, one
//! pipe per indexed drive, asked through `winrust_common::search`). Typing two or more characters asks it on a worker
//! thread, 150 ms after the last key; the answer comes back to the launcher as a window message. `/` asks for files
//! only. Without the service there are simply no files.
//!
//! The row's text and what is left out are pure and tested; the worker is `sys`.

/// How many files the launcher lists next to apps and commands, and with `/` alone.
pub const MIXED: usize = 3;

/// A query worth asking the service: two characters at least, not a command prefix other than `/`.
pub fn worth_asking(q: &str) -> Option<&str> {
    let q = q.trim();
    let q = match q.strip_prefix('/') {
        Some(rest) => rest.trim(),
        None if q.starts_with(['>', '?', '=']) => return None,
        None => q,
    };
    (q.chars().count() >= 2).then_some(q)
}

/// The files to list from the service's answer, best first: no Start menu shortcuts (the launcher lists those apps
/// already), no Windows Recent shortcuts (links to files listed anyway), at most `n`.
pub fn pick(paths: &[String], n: usize) -> Vec<String> {
    paths
        .iter()
        .filter(|p| {
            let l = p.to_lowercase();
            !(l.ends_with(".lnk") && (l.contains("\\start menu\\programs\\") || l.contains("\\windows\\recent\\")))
        })
        .take(n)
        .cloned()
        .collect()
}

/// A file's row: its name, then the folder it is in (the window trims what does not fit).
pub fn label(path: &str) -> String {
    let path = path.trim_end_matches('\\');
    match path.rsplit_once('\\') {
        Some((folder, name)) if !name.is_empty() => {
            let folder = if folder.ends_with(':') { format!("{folder}\\") } else { folder.to_string() };
            format!("{name}  ·  {folder}")
        }
        _ => path.to_string(),
    }
}

#[cfg(windows)]
pub mod sys {
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::Duration;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

    /// Posted to the launcher when an answer is ready; `wParam` is the request's number.
    pub const WM_APP_FILES: u32 = WM_APP + 21;

    /// The newest request: its number, the query, the launcher window.
    type Request = (u64, String, isize);

    struct Shared {
        request: Mutex<Option<Request>>,
        wake: Condvar,
        /// The newest answer: request number, files (best first), whether any drive's service answered.
        answer: Mutex<(u64, Vec<String>, bool)>,
    }

    fn shared() -> &'static Shared {
        static S: OnceLock<Shared> = OnceLock::new();
        S.get_or_init(|| {
            let _ = std::thread::Builder::new().name("files".into()).spawn(worker);
            Shared { request: Mutex::new(None), wake: Condvar::new(), answer: Mutex::new((0, Vec::new(), false)) }
        })
    }

    /// Asks for files matching `q`; the launcher `hwnd` gets `WM_APP_FILES` with `number` once they are there.
    pub fn ask(number: u64, q: &str, hwnd: HWND) {
        let s = shared();
        if let Ok(mut r) = s.request.lock() {
            *r = Some((number, q.to_string(), hwnd.0 as isize));
        }
        s.wake.notify_one();
    }

    /// The answer to request `number`, if that is the newest one: (files, whether the service answered).
    pub fn answer(number: u64) -> Option<(Vec<String>, bool)> {
        let a = shared().answer.lock().ok()?;
        (a.0 == number).then(|| (a.1.clone(), a.2))
    }

    fn worker() {
        let s = shared();
        let mut done = 0;
        loop {
            // Wait for a request newer than the last one answered, then for typing to pause.
            let (number, q, hwnd) = {
                let Ok(mut g) = s.request.lock() else { return };
                loop {
                    if let Some(r) = g.as_ref().filter(|r| r.0 != done) {
                        break r.clone();
                    }
                    let Ok(next) = s.wake.wait(g) else { return };
                    g = next;
                }
            };
            std::thread::sleep(Duration::from_millis(150));
            if s.request.lock().map(|g| g.as_ref().is_some_and(|r| r.0 != number)).unwrap_or(true) {
                continue; // typed on: ask for the newer query instead
            }
            done = number;
            let (files, up) = ask_services(&q);
            if let Ok(mut a) = s.answer.lock() {
                *a = (number, super::pick(&files, 8), up);
            }
            // SAFETY: posting to the launcher window; a window that is gone ignores it.
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_FILES, WPARAM(number as usize), LPARAM(0)) };
        }
    }

    /// `winrust_common::search::ask_all`, also telling whether any drive's service answered at all.
    fn ask_services(q: &str) -> (Vec<String>, bool) {
        use winrust_common::search;
        let rules = search::excludes();
        let mut up = false;
        let mut out: Vec<String> = Vec::new();
        for d in search::drive_letters() {
            let Some(reply) = search::ask_excluding(d, q, &rules) else { continue };
            up = true;
            if let Ok(text) = reply {
                out.extend(text.lines().filter(|l| !l.is_empty() && !l.starts_with("... ")).map(String::from));
            }
        }
        search::sort_paths(&mut out, q);
        search::pin_first(&mut out, q, &search::pins(), |p| std::path::Path::new(p).exists());
        (out, up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked() {
        assert_eq!(worth_asking("report"), Some("report"));
        assert_eq!(worth_asking("/ report "), Some("report"));
        assert_eq!(worth_asking("r"), None);
        assert_eq!(worth_asking("/"), None);
        assert_eq!(worth_asking("> wifi"), None);
        assert_eq!(worth_asking("=12*3"), None);
    }

    #[test]
    fn start_menu_and_recent_shortcuts_are_left_out() {
        let paths: Vec<String> = [
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Report Builder.lnk",
            r"C:\Users\A\AppData\Roaming\Microsoft\Windows\Recent\report.docx.lnk",
            r"C:\Users\A\Documents\report.docx",
            r"D:\Work\report.xlsx",
            r"C:\Users\A\Desktop\Report.lnk",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(pick(&paths, 8), paths[2..5]);
        assert_eq!(pick(&paths, 1), paths[2..3]);
    }

    #[test]
    fn rows_show_the_name_then_the_folder() {
        assert_eq!(label(r"C:\Users\A\Documents\report.docx"), "report.docx  ·  C:\\Users\\A\\Documents");
        assert_eq!(label(r"D:\notes.txt"), "notes.txt  ·  D:\\");
        assert_eq!(label(r"D:\Work\"), "Work  ·  D:\\");
    }
}
