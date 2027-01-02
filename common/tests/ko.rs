//! Korean labels and commands in the production language cache, using isolated settings.
use std::{env, fs, process::Command};
use winrust_common::{Lang, lang, reload_lang, shortcuts::Action, tables};

#[test]
fn korean_language_switch_preserves_commands_and_refreshes_labels() {
    let root = env::temp_dir().join(format!("winrust-ko-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("WinRust")).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "isolated_switch"])
        .env("ProgramData", &root)
        .env("WINRUST_TEST_ROOT", &root)
        .status().unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(status.success());
}

#[test]
#[ignore = "run with an isolated ProgramData from the parent test"]
fn isolated_switch() {
    let root = std::path::PathBuf::from(env::var_os("WINRUST_TEST_ROOT").unwrap());
    assert_eq!(Some(root.as_os_str()), env::var_os("ProgramData").as_deref());
    for (tag, want, label, start) in [
        ("en", Lang::En, "Open search", "WinRust Notepad"),
        ("ko-KR", Lang::Ko, "검색 열기", "WinRust 메모장"),
        ("ko", Lang::Ko, "검색 열기", "WinRust 메모장"),
        ("en", Lang::En, "Open search", "WinRust Notepad"),
    ] {
        fs::write(root.join("WinRust/lang.txt"), tag).unwrap();
        reload_lang();
        assert_eq!(lang(), want);
        assert_eq!(Action::SearchOpen.label(), label);
        // tr! deliberately pins the language to Russian in test callers. Exercise the
        // same generated catalog using the actual language chosen by this integration test.
        let item_type = winrust_common::locales::lookup(lang(), const {
            winrust_common::locales::key_or_panic("rust_explorer.item_type")
        });
        assert_eq!(item_type, if want == Lang::Ko { "항목 유형" } else { "Item type" });
        assert_eq!(Action::SearchOpen.id(), "search.open");
        assert_eq!(tables::start_name("WinRust Notepad"), start);
        assert_eq!(tables::start_name("My Notepad"), "My Notepad");
    }
}
