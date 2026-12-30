use std::{env, fs, path::PathBuf, process::Command, time::{SystemTime, UNIX_EPOCH}};
use winrust_common::{Lang, lang, reload_lang, shortcuts::Action, tables};

#[test]
fn persian_translations_and_english_fallback() {
    // Re-run this test in its own process so the global language cache is isolated.
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = env::temp_dir().join(format!("winrust-fa-{}-{nanos}", std::process::id()));
    fs::create_dir_all(root.join("WinRust")).unwrap();
    let result = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "isolated_switch"])
        .env("ProgramData", &root)
        .env("WINRUST_TEST_ROOT", &root)
        .status();
    fs::remove_dir_all(&root).unwrap();
    assert!(result.unwrap().success());
}

#[test]
#[ignore = "run with an isolated ProgramData from the parent test"]
fn isolated_switch() {
    let root = env::var_os("WINRUST_TEST_ROOT").unwrap();
    assert_eq!(Some(&root), env::var_os("ProgramData").as_ref());
    let file = PathBuf::from(root).join("WinRust/lang.txt");
    fs::write(&file, "\u{feff}fa_IR\r\n").unwrap();
    reload_lang();
    assert_eq!(lang(), Lang::Fa);
    assert!(lang().is_rtl());
    assert_ne!(winrust_common::popup_layout(), 0);
    assert_eq!(lang().name(), "فارسی");
    assert_eq!(Action::SearchOpen.label(), "باز کردن جست‌وجو");
    assert_eq!(tables::extra("Untranslated label", "Untranslated label"), "Untranslated label");
    assert_eq!(tables::extra("File search", "File search"), "جست‌وجوی فایل");
    assert_eq!(tables::start_name("WinRust Notepad"), "دفترچه یادداشت WinRust");
    fs::write(&file, "ar").unwrap();
    reload_lang();
    assert_eq!(lang(), Lang::Ar);
    assert_eq!(lang().name(), "العربية");
    assert!(!lang().is_rtl());
    assert_eq!(lang().window_layout(), 0);
    assert_eq!(winrust_common::popup_layout(), 0);
    fs::write(file, "en").unwrap();
    reload_lang();
    assert_eq!(Action::SearchOpen.label(), "Open search");
    assert!(!lang().is_rtl());
    assert_eq!(winrust_common::popup_layout(), 0);
}
