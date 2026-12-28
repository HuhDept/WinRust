//! Exercise the production language cache for Hebrew without writing the user's WinRust settings.
use std::{env, fs, path::PathBuf, process::Command, time::{SystemTime, UNIX_EPOCH}};
use winrust_common::{Lang, lang, reload_lang, shortcuts::Action, tables};

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn language_switch_activates_hebrew() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let root = TempDir(env::temp_dir().join(format!("winrust-he-{}-{nanos}", std::process::id())));
    let _ = fs::remove_dir_all(&root.0);
    fs::create_dir_all(root.0.join("WinRust")).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "isolated_switch"])
        .env("ProgramData", &root.0)
        .env("WINRUST_TEST_ROOT", &root.0)
        .status().unwrap();
    assert!(status.success());
}

#[test]
#[ignore = "run with an isolated ProgramData from the parent test"]
fn isolated_switch() {
    let root = std::path::PathBuf::from(env::var_os("WINRUST_TEST_ROOT").unwrap());
    assert_eq!(Some(root.as_os_str()), env::var_os("ProgramData").as_deref());
    for (tag, want, label) in [
        ("en", Lang::En, "Open search"),
        ("\u{feff}he\r\n", Lang::He, "פתיחת החיפוש"),
        ("he-IL", Lang::He, "פתיחת החיפוש"),
        ("iw_IL", Lang::He, "פתיחת החיפוש"),
        ("invalid", Lang::En, "Open search"),
    ] {
        fs::write(root.join("WinRust/lang.txt"), tag).unwrap();
        reload_lang();
        assert_eq!(lang(), want);
        assert_eq!(Action::SearchOpen.label(), label);
        assert_eq!(Action::SearchOpen.id(), "search.open");
        if want == Lang::He {
            assert_eq!(tables::extra("Text file", "Text file"), "קובץ טקסט");
            assert_eq!(tables::extra("Media file", "Media file"), "קובץ מדיה");
            assert_eq!(tables::extra("WinRust Notepad", "WinRust Notepad"), "פנקס הרשימות של WinRust");
            assert_eq!(tables::extra("File search", "File search"), "חיפוש קבצים");
            assert_eq!(tables::start_name("WinRust Notepad"), "פנקס הרשימות של WinRust");
            // the saved update note is recognised again, or the updater reads "nothing to do" as an update
            let note = winrust_common::install::up_to_date("v1.2.3");
            assert!(winrust_common::install::is_up_to_date(&note), "{note}");
        }
    }
}
