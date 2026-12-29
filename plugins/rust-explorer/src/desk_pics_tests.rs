use super::*;

fn picture(px: i32, v: u32) -> Box<[u32]> { (0..(px * px) as u32).map(|i| v ^ i).collect() }

#[test]
fn a_picture_goes_to_the_file_and_back_unchanged() {
    let buf = picture(48, 0xFF10_2030);
    let k = to_kept(48, &buf);
    assert_eq!(of_kept(&k), Some(buf));
    assert_eq!(of_kept(&Kept { w: 32, ..k.clone() }), None); // not the square it was asked for at
    assert_eq!(of_kept(&Kept { px: vec![0; 8], ..k }), None);
}

#[test]
fn a_kept_picture_is_drawn_only_at_its_own_size() {
    crate::ui::gdiplus_start();
    let p = Path::new(r"C:\Users\a\Desktop\App.lnk");
    take_old(Pictures::from([(key(p), to_kept(48, &picture(48, 1)))]));
    unsafe {
        assert!(!old(p, 48).is_null());
        assert_eq!(old(p, 48), old(p, 48));
        assert!(old(p, 64).is_null());
        assert!(old(Path::new(r"C:\Users\a\Desktop\Other.lnk"), 48).is_null());
    }
}

#[test]
fn a_row_shows_its_last_icon_while_the_new_one_is_read() {
    let dir = std::env::temp_dir().join("wr-desk-pics");
    let row = |n: &str, icon| (n.to_string(), n.to_string(), false, false, icon);
    LAST.with_borrow_mut(|m| m.insert(dir.join("a.exe"), 7));
    let mut rows = vec![row("a.exe", ICON_ASKED), row("b.exe", ICON_ASKED), row("c.exe", 3), ("?x".into(), "x".into(), false, true, -1)];
    fill(0, &dir, 48, &mut rows);
    assert_eq!(rows.iter().map(|r| r.4).collect::<Vec<_>>(), [7, -1, 3, -1]);
}

#[test]
fn an_answer_reaches_its_row_by_name_and_no_other_folder() {
    let dir = PathBuf::from(r"C:\desk-pics-test");
    ST.with(|c| crate::navigate::sample_state(r"C:\desk-pics-test", &["a.lnk", "b.lnk"]).swap(c));
    let answer = |dir: &Path, name: &str, icon| PicResult { dir: dir.into(), name: name.into(), is_dir: false, px: 48, icon, buf: None };
    unsafe {
        on_result(ptr::null_mut(), answer(&dir, "b.lnk", 9));
        on_result(ptr::null_mut(), answer(Path::new(r"C:\other"), "a.lnk", 5));
        on_result(ptr::null_mut(), answer(&dir, "gone.lnk", 5));
    }
    assert_eq!(ST.with_borrow(|st| st.rows.iter().map(|r| r.icon).collect::<Vec<_>>()), [-1, 9]);
    assert_eq!(last(&dir.join("b.lnk")), 9);
}

#[test]
fn only_files_that_are_gone_leave_the_store() {
    assert!(special(&format!(r"C:\Users\a\Desktop\{}", crate::BIN)));
    assert!(!special(r"C:\Users\a\Desktop\App.lnk"));
}

/// `cargo test --release -p rust-explorer desk_icon_times -- --ignored --nocapture`
#[test]
#[ignore = "measures this PC's desktop"]
fn desk_icon_times() {
    crate::ui::gdiplus_start();
    crate::sh::init();
    let files: Vec<PathBuf> = crate::sh::desktop_dirs().iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).collect();
    let t = std::time::Instant::now();
    let all: Pictures = files.iter().filter_map(|p| Some((key(p), to_kept(48, &unsafe { desk_icons::icon_pixels(crate::icon_of(p, p.is_dir()), 48) }?)))).collect();
    println!("shell: {} icons in {:?}", all.len(), t.elapsed());
    let f = std::env::temp_dir().join("winrust-desk-times.bin");
    pictures::save(&f, &all).unwrap();
    let t = std::time::Instant::now();
    take_old(pictures::parse(&std::fs::read(&f).unwrap()));
    let drawn = files.iter().filter(|p| !unsafe { old(p, 48) }.is_null()).count();
    println!("kept: {drawn} icons in {:?}, {} KB", t.elapsed(), f.metadata().unwrap().len() / 1024);
    std::fs::remove_file(f).unwrap();
}
