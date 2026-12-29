use super::*;
use super::backdrop::hash;
use super::bar::valid_icon_size;
use super::fonts::{message_face, parse_font_substitute, set_custom_ui_font_in};
use super::storage::{is_writable_in, keep_tmp_on_replace_error, split_atomic_target, write_file_in};
use super::themes::{b64url_decode, b64url_encode};
use std::path::Path;

#[test]
fn icons_have_a_colour_of_their_own() {
    let c = parse_colors("text=FF0000;icon=00FF00");
    assert_eq!((c[5], c[7]), (rgb(255, 0, 0), rgb(0, 255, 0)));
    assert_eq!(colors_text(&c, ";"), "text=FF0000;icon=00FF00;");
    assert_eq!(parse_colors("text=FF0000")[7], u32::MAX); // a look saved before this: its icons still follow the text
}

#[test]
fn starts_links_and_recent_apps_are_kept_in_the_settings_file() {
    let on: Vec<&str> = start_links(GLASS_DEFAULT.links).into_iter().map(|i| START_LINKS[i].2).collect();
    assert_eq!(on, ["File Explorer", "Downloads", "Documents", "Settings", "Microsoft Store", "Installed apps", "Terminal", "Task Manager"]);
    // a file from before these settings existed has them as a new install does
    let old = parse_glass("liquid=0\nappearance=1\n");
    assert_eq!((old.recent, old.links, old.store), (6, START_LINKS_DEFAULT, false));
    let mine = GlassCfg { recent: 8, links: 0b101, store: true, ..GLASS_DEFAULT };
    assert_eq!(parse_glass(&glass_text(&mine)), mine);
    // a bit past the table is dropped, the list switched off stays off
    assert_eq!(parse_glass("links=4294967295\n").links, (1 << START_LINKS.len()) - 1);
    assert_eq!(parse_glass("links=0\nrecent=99\n").links, 0);
    assert_eq!(parse_glass("recent=99\n").recent, 12);
    // the glass looks behind itself every other second unless told otherwise; never less often than every ten
    assert_eq!((old.look, parse_glass("look=0\n").look, parse_glass("look=1\n").look, parse_glass("look=60\n").look), (2, 0, 1, 10));
    assert_eq!(parse_glass(&glass_text(&GlassCfg { look: 5, ..GLASS_DEFAULT })).look, 5);
    // the most opened apps fill Start's grid unless switched off
    assert!(old.mostused && !parse_glass(&glass_text(&GlassCfg { mostused: false, ..GLASS_DEFAULT })).mostused);
    // the on-screen keyboard button defaults to Auto (0) and clamps out-of-range values to Never (2)
    assert_eq!((old.kbd, parse_glass("kbd=1\n").kbd, parse_glass("kbd=99\n").kbd), (0, 1, 2));
    assert_eq!(parse_glass(&glass_text(&GlassCfg { kbd: 2, ..GLASS_DEFAULT })).kbd, 2);
}

#[test]
fn names_round_trip_and_junk_is_normal() {
    for s in ALL {
        assert_eq!(Style::parse(s.name()), s);
    }
    assert_eq!(Style::parse(" Tiling\r\n"), Style::Tiling);
    assert_eq!(Style::parse(""), Style::Normal);
    assert_eq!(Style::parse("neon"), Style::Normal);
    assert_eq!(PALS.len(), ALL.len());
}

#[test]
fn oxid_is_a_beta_style_with_a_legacy_alias() {
    assert_eq!(Style::parse(" Oxid "), Style::Mac);
    assert_eq!(Style::parse("MACOS"), Style::Mac);
    assert_eq!(Style::Mac.name(), "oxid");
    assert!(Style::Mac.beta());
    let index = ALL.iter().position(|&s| s == Style::Mac).unwrap();
    assert_eq!(PALS[index].accent, rgb(10, 132, 255));
}

#[test]
fn win7_dark_is_the_dark_look_of_the_win7_family() {
    assert_eq!(Style::parse("WIN7-DARK"), Style::Win7Dark);
    assert!(Style::Win7.is_win7() && Style::Win7Dark.is_win7());
    assert!(!Style::Win98.is_win7() && !Style::Win11Dark.is_win7());
    let pal = &PALS[ALL.iter().position(|&s| s == Style::Win7Dark).unwrap()];
    assert_eq!((pal.bg, pal.accent), (rgb(18, 20, 26), rgb(88, 156, 255)));
    assert!(!Style::Win7Dark.light() && !Style::Win7Dark.glass() && !Style::Win7Dark.beta());
}

#[test]
fn windows_11_styles_have_light_and_dark_palettes() {
    assert_eq!(Style::parse("WIN11-LIGHT"), Style::Win11Light);
    assert_eq!(Style::parse("win11-dark"), Style::Win11Dark);
    assert!(Style::Win11Light.light());
    assert!(!Style::Win11Dark.light());
    assert!(!square_with(Style::Win11Light, Corners::Style) && !square_with(Style::Win11Dark, Corners::Style));
    assert!(!Style::Win11Light.beta() && !Style::Win11Dark.beta());
    assert_eq!(PALS[9].bg, rgb(243, 243, 243));
    assert_eq!(PALS[10].bg, rgb(32, 32, 32));
    assert_eq!(PALS[9].accent, rgb(0, 103, 192));
    assert_eq!(PALS[10].accent, rgb(96, 205, 255));
}

#[test]
fn hash_is_stable_and_in_range() {
    assert_eq!(hash(3, 4, 1), hash(3, 4, 1));
    assert!((0..50).all(|i| (0.0..=1.0).contains(&hash(i, -i, 2))));
    assert_eq!(mix(rgb(0, 0, 0), rgb(200, 100, 50), 0.5), rgb(100, 50, 25));
}

#[test]
fn theme_line_round_trips() {
    let mut c = [u32::MAX; 8];
    c[0] = rgb(1, 2, 3);
    c[4] = rgb(250, 128, 0);
    let t = Theme { name: "Ночь\tтест".into(), style: Style::Ruby, colors: c, opacity: 70 };
    let back = Theme::parse(&t.line()).unwrap();
    assert_eq!(back.name, "Ночь тест");
    assert_eq!((back.style, back.colors, back.opacity), (Style::Ruby, c, 70));
    assert_eq!(Theme::parse("a\tnormal\t150\t").unwrap().opacity, 100);
    assert!(Theme::parse("").is_none() && Theme::parse("x\tnormal").is_none());
    let mut one = [u32::MAX; 8];
    one[0] = rgb(1, 2, 3);
    assert_eq!(parse_colors("bg=010203\nzz=1;text=GG"), one);
}

#[test]
fn a_file_of_looks_round_trips_through_text() {
    let mut c = [u32::MAX; 8];
    c[4] = rgb(250, 128, 0);
    let looks = vec![
        Theme { name: "Ночь".into(), style: Style::Ruby, colors: c, opacity: 70 },
        Theme { name: "Day".into(), style: Style::Win11Light, colors: [u32::MAX; 8], opacity: 100 },
    ];
    let text = themes_text(&looks);
    assert_eq!(themes_from_text(&text), looks);
    // a byte order mark, comments and junk lines change nothing; order is kept
    let marked = format!("\u{FEFF}# my looks\n{text}junk line\n");
    assert_eq!(themes_from_text(&marked), looks);
    assert!(themes_from_text("nothing here").is_empty() && themes_from_text("").is_empty());
}

#[test]
fn theme_share_code_round_trips() {
    let mut c = [u32::MAX; 8];
    c[0] = rgb(1, 2, 3);
    c[6] = rgb(200, 100, 50);
    let t = Theme { name: "Ночь 🌙".into(), style: Style::Mac, colors: c, opacity: 70 };
    let code = t.share_code();
    assert!(code.starts_with("WINRUST-LOOK-1:") && !code.contains(char::is_whitespace));
    let back = Theme::from_share_code(&format!("```text\n{code}\n```\n")).unwrap();
    assert_eq!(back, t);
    assert!(Theme::from_share_code("WINRUST-LOOK-1:not-base64!").is_none());
    assert!(Theme::from_share_code("other").is_none());
    assert_eq!(b64url_encode(b"hello"), "aGVsbG8");
    assert_eq!(b64url_decode("aGVsbG8"), Some(b"hello".to_vec()));
    assert!(b64url_decode("a").is_none() && b64url_decode("a!").is_none());
}

#[test]
fn side_parses_and_defaults_to_bottom() {
    assert_eq!(Side::parse(" Left\n"), Side::Left);
    assert_eq!(Side::parse("right"), Side::Right);
    assert_eq!(Side::parse("TOP"), Side::Top);
    assert_eq!(Side::Top.name(), "top");
    assert_eq!(Side::parse(""), Side::Bottom);
    assert_eq!(Side::parse("unknown"), Side::Bottom);
}

#[test]
fn icon_size_accepts_menu_choices_only() {
    assert_eq!(valid_icon_size(50), Some(50));
    assert_eq!(valid_icon_size(60), Some(60));
    assert_eq!(valid_icon_size(100), Some(100));
    assert_eq!(valid_icon_size(55), None);
    assert_eq!(valid_icon_size(0), None);
}

#[test]
fn shared_files_and_option_tables_are_complete() {
    let mut seen = std::collections::HashSet::new();
    for &name in SHARED_FILES {
        assert!(seen.insert(name), "duplicate shared file {name}");
    }
    for required in ["icons.txt", "windows-looks.txt", "tray-all.txt", "alttab-monitor.txt", "style.txt", "colors.txt", "ui-font.txt", "explorer-icon.txt", "overrides.txt"] {
        assert!(seen.contains(required), "missing shared file {required}");
    }
    assert!(ICON_SIZES.iter().all(|&v| valid_icon_size(v) == Some(v)));
    assert!(OPACITIES.iter().all(|&v| v <= 100));
    assert_eq!(SIDES.len(), 4);
    assert_eq!(AUTOHIDES.len(), 3);
}

#[test]
fn cached_flag_and_u8_round_trip_invalidate_and_propagate_errors() {
    let dir = std::env::temp_dir().join(format!("winrust-style-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let flag = Flag::new("test-flag.txt");
    assert!(!flag.get_in(Some(&dir), || false));
    flag.set_in(Some(&dir), true).unwrap();
    assert!(flag.get_in(Some(&dir), || false));
    // Disk edit is cached until invalidated.
    std::fs::write(dir.join("test-flag.txt"), "0").unwrap();
    assert!(flag.get_in(Some(&dir), || false));
    flag.invalidate();
    assert!(!flag.get_in(Some(&dir), || false));
    // Missing root propagates error and leaves cached state untouched.
    assert!(flag.set_in(None, true).is_err());
    assert!(!flag.get_in(Some(&dir), || false));

    let num = CachedU8::new("test-num.txt", 60);
    assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 60);
    num.set_in(Some(&dir), 80, "80").unwrap();
    assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 80);
    std::fs::write(dir.join("test-num.txt"), "90").unwrap();
    assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 80);
    num.invalidate();
    assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 90);
    assert!(num.set_in(None, 50, "50").is_err());
    assert_eq!(num.get_in(Some(&dir), |s| s.and_then(|v| v.trim().parse().ok()).unwrap_or(60)), 90);

    assert!(is_writable_in(Some(&dir), "new-file.txt"));
    assert!(is_writable_in(Some(&dir), "test-flag.txt"));
    assert!(!is_writable_in(None, "test-flag.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn message_face_reads_horizontal_logfont_names_up_to_the_first_nul() {
    let face = |s: &str| message_face(&s.encode_utf16().collect::<Vec<_>>());
    assert_eq!(face("DejaVu Sans Mono\0old name").as_deref(), Some("DejaVu Sans Mono"));
    assert_eq!(face("微软雅黑").as_deref(), Some("微软雅黑"));
    assert_eq!(face("@微软雅黑"), None);
    assert_eq!(face(" \0stale"), None);
    assert_eq!(message_face(&[0xd800, 0]), None);
}

#[test]
fn parse_font_substitute_handles_custom_names_and_defaults() {
    assert_eq!(parse_font_substitute(""), None);
    assert_eq!(parse_font_substitute("   "), None);
    assert_eq!(parse_font_substitute("Segoe UI"), None);
    assert_eq!(parse_font_substitute("segoe ui,0"), None);
    assert_eq!(parse_font_substitute("Pacifico"), Some("Pacifico"));
    assert_eq!(parse_font_substitute("  JetBrains Mono, 0 "), Some("JetBrains Mono"));
}

#[test]
fn a_font_change_leaves_an_unreadable_glass_file_alone() {
    let dir = std::env::temp_dir().join(format!("winrust-style-glass-unreadable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let other = b"\xff\xfel\0"; // UTF-16
    std::fs::write(dir.join("glass.txt"), other).unwrap();
    let (font_cache, glass_cache) = (Cached::new("ui-font.txt", None), Cached::new("glass.txt", GLASS_DEFAULT));
    let res = set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "JetBrains Mono");
    let (left, font) = (std::fs::read(dir.join("glass.txt")).unwrap(), std::fs::read_to_string(dir.join("ui-font.txt")));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(left, other);
    assert!(res.is_ok());
    assert_eq!(font.unwrap(), "JetBrains Mono");
}

#[test]
fn cached_and_custom_ui_font_sync_glass_and_leave_no_temp_files() {
    let dir = std::env::temp_dir().join(format!("winrust-style-font-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let font_cache = Cached::new("ui-font.txt", None);
    let glass_cache = Cached::new("glass.txt", GLASS_DEFAULT);

    set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "JetBrains Mono").unwrap();
    assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))).as_deref(), Some("JetBrains Mono"));
    assert_eq!(glass_cache.get_in(Some(&dir), |t| parse_glass(t.unwrap_or_default())).font, 3);
    assert_eq!(std::fs::read_to_string(dir.join("ui-font.txt")).unwrap(), "JetBrains Mono");

    // Disk change is cached until invalidated.
    std::fs::write(dir.join("ui-font.txt"), "Fira Code").unwrap();
    assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))).as_deref(), Some("JetBrains Mono"));
    font_cache.invalidate();
    assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))).as_deref(), Some("Fira Code"));

    // Clearing removes ui-font.txt and resets glass.txt font 3 -> 0.
    set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "").unwrap();
    assert!(!dir.join("ui-font.txt").exists());
    assert_eq!(font_cache.get_in(Some(&dir), |t| t.and_then(|s| parse_font_substitute(s).map(str::to_string))), None);
    assert_eq!(glass_cache.get_in(Some(&dir), |t| parse_glass(t.unwrap_or_default())).font, 0);

    // Clearing when glass.txt already chose another built-in font (e.g. 1) keeps it intact.
    let mut custom_g = GLASS_DEFAULT;
    custom_g.font = 1;
    write_file_in(Some(&dir), "glass.txt", &glass_text(&custom_g)).unwrap();
    glass_cache.invalidate();
    write_file_in(Some(&dir), "ui-font.txt", "Inter").unwrap();
    set_custom_ui_font_in(Some(&dir), &font_cache, &glass_cache, "").unwrap();
    assert!(!dir.join("ui-font.txt").exists());
    assert_eq!(glass_cache.get_in(Some(&dir), |t| parse_glass(t.unwrap_or_default())).font, 1);

    // Atomic writes must leave no sibling .tmp files behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn keep_tmp_only_on_replace_move_errors() {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_MOVE_REPLACEMENT, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2, ERROR_UNABLE_TO_REMOVE_REPLACED};
    assert!(keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_UNABLE_TO_MOVE_REPLACEMENT as i32)));
    assert!(keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 as i32)));
    assert!(!keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_UNABLE_TO_REMOVE_REPLACED as i32)));
    assert!(!keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_SHARING_VIOLATION as i32)));
    assert!(!keep_tmp_on_replace_error(&io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32)));
}

#[test]
fn write_atomic_bytes_validates_targets_and_supports_non_utf8_names() {
    assert_eq!(split_atomic_target(Path::new("bare.txt")).unwrap(), (Path::new("."), std::ffi::OsStr::new("bare.txt")));
    assert_eq!(split_atomic_target(Path::new("sub/file.txt")).unwrap(), (Path::new("sub"), std::ffi::OsStr::new("file.txt")));
    for bad in ["", ".", "sub/dir/", "dir/.", "/"] {
        assert_eq!(write_atomic_bytes(Path::new(bad), b"x").unwrap_err().kind(), io::ErrorKind::InvalidInput, "bad={bad:?}");
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        for bad in ["C:\\", "sub\\dir\\", "dir\\."] {
            assert_eq!(write_atomic_bytes(Path::new(bad), b"x").unwrap_err().kind(), io::ErrorKind::InvalidInput, "bad={bad:?}");
        }
        let dir = std::env::temp_dir().join(format!("winrust-atomic-nonutf8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let name = std::ffi::OsString::from_wide(&[b'a' as u16, 0xD800, b'.' as u16, b't' as u16, b'x' as u16, b't' as u16]);
        let target = dir.join(&name);
        write_atomic_bytes(&target, b"first").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"first");
        write_atomic_bytes(&target, b"second").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"second");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().as_encoded_bytes().ends_with(b".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
