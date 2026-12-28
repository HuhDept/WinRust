//! Round-trip saved update notes using the production language selector in an isolated process.
#![cfg(debug_assertions)]

use std::{env, fs, path::PathBuf, process::Command};
use winrust_common::{Lang, install::{is_up_to_date, up_to_date}, lang, reload_lang};

#[test]
fn up_to_date_notes_round_trip_in_every_language() {
    let root = env::temp_dir().join(format!("winrust-update-notes-{}", std::process::id()));
    let dir = root.join("WinRust");
    let lang_file = dir.join("lang.txt");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(&lang_file, "en").unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "isolated_round_trip"])
        .env("ProgramData", &root)
        .env("WINRUST_TEST_ROOT", &root)
        .status();
    fs::remove_file(lang_file).unwrap();
    fs::remove_dir(dir).unwrap();
    fs::remove_dir(root).unwrap();
    assert!(status.unwrap().success());
}

#[test]
#[ignore = "the parent test supplies a private WINRUST_TEST_ROOT"]
fn isolated_round_trip() {
    let root = PathBuf::from(env::var_os("WINRUST_TEST_ROOT").unwrap());
    assert_eq!(Some(root.as_os_str()), env::var_os("ProgramData").as_deref());
    assert!(root.file_name().unwrap().to_string_lossy().starts_with("winrust-update-notes-"));
    let lang_file = root.join("WinRust/lang.txt");
    let mut next = Lang::En;
    let mut unrecognized = Vec::new();
    for (tag, expected) in [
        ("en", Lang::En), ("ru", Lang::Ru), ("ja", Lang::Ja), ("pt", Lang::Pt), ("zh", Lang::Zh),
        ("cs", Lang::Cs), ("es", Lang::Es), ("de", Lang::De), ("fr", Lang::Fr), ("tr", Lang::Tr),
        ("zh-TW", Lang::ZhTw), ("ko", Lang::Ko), ("uk", Lang::Uk), ("ar", Lang::Ar), ("pl", Lang::Pl),
    ] {
        assert_eq!(expected, next);
        fs::write(&lang_file, tag).unwrap();
        reload_lang();
        assert_eq!(lang(), expected, "{tag}");
        let note = up_to_date("v0.8.9");
        if !is_up_to_date(&note) {
            unrecognized.push((tag, note));
        }
        next = expected.next();
    }
    assert_eq!(next, Lang::En);
    assert!(unrecognized.is_empty(), "unrecognized up-to-date notes: {unrecognized:?}");
}
