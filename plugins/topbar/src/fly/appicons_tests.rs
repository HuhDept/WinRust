use super::*;

#[test]
fn old_icon_result_cannot_consume_a_new_request_for_the_same_path() {
    let mut q = IconQueue::default();
    let path = vec![65, 0];
    assert!(q.ask(path.clone(), 24, false));
    let old = q.next(false).unwrap().generation;
    q.reset();
    assert!(q.next(false).is_none());
    assert!(q.ask(path.clone(), 24, false));
    assert!(!q.finish(&path, old));
    assert!(q.finish(&path, q.generation));
}

#[test]
fn icons_on_screen_come_first_and_each_is_loaded_once() {
    let mut q = IconQueue::default();
    for i in 1..=5 { assert!(q.ask(vec![i], 48, false)); }
    assert!(!q.ask(vec![4], 48, true) && !q.ask(vec![4], 48, true)); // drawn twice while it waits
    assert!(q.ask(vec![9], 48, true));
    q.checks.push_back(Job { path: vec![7], px: 48, generation: 0, check: true });
    let order: Vec<u16> = std::iter::from_fn(|| q.next(false)).map(|j| j.path[0]).collect();
    assert_eq!(order, [4, 9, 1, 2, 3, 5]);
    assert!(!q.ask(vec![4], 48, true)); // being loaded: not a second time
    assert!(q.next(false).is_none());
    assert_eq!(q.next(true).map(|j| j.path), Some(vec![7]));
}

/// How long this PC's Start icons take: `cargo test --release -p topbar icon_times -- --ignored --nocapture`
#[test]
#[ignore]
fn icon_times() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        load_apps();
        let paths: Vec<Vec<u16>> = lock_apps().iter().filter(|a| !a.is_group).map(|a| a.path.clone()).collect();
        let done = || while ICON_WORK.get().is_some_and(|w| { let q = w.0.lock().unwrap(); !q.queued.is_empty() }) { std::thread::sleep(std::time::Duration::from_millis(1)) };
        done();
        clear_icons();
        for round in ["asked of the shell", "again"] {
            let t = std::time::Instant::now();
            paths.iter().for_each(|p| warm_icon(p.clone(), 48));
            done();
            println!("{round}: {} icons in {:?}", paths.len(), t.elapsed());
            clear_icons();
        }
        let all: iconstore::Pictures = paths.iter().filter_map(|p| { let ic = lnk_icon_at(p, 48); let k = iconstore::Kept::of(ic, 48); DestroyIcon(ic); Some((p.clone(), k?)) }).collect();
        let f = std::env::temp_dir().join("winrust-icon-times.bin");
        winrust_common::pictures::save(&f, &all).unwrap();
        let t = std::time::Instant::now();
        let data = std::fs::read(&f).unwrap();
        let made: Vec<HICON> = winrust_common::pictures::parse(&data).values().map(|k| k.icon()).collect();
        println!("from the disk: {} icons, {} KB in {:?}", made.len(), data.len() / 1024, t.elapsed());
        made.into_iter().for_each(|i| { DestroyIcon(i); });
        std::fs::remove_file(f).unwrap();
    }
}
