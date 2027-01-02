//! Asynchronous search pipe and content-search queries for the launcher card.
use crate::*;

// The pipe query runs on a worker thread: a service that is slow or stuck must never freeze the card
// (Windows killed the launcher once for exactly that). Only the newest query's answer is applied.
pub(crate) const WM_RESULTS: u32 = WM_APP + 8;
pub(crate) static QUERY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static ANSWER: std::sync::Mutex<Option<(u64, Vec<String>)>> = std::sync::Mutex::new(None);

pub(crate) unsafe fn set_filter(h: HWND, f: filter::Filter) {
    let changed = st(|s| {
        if !filter::visible(s) || s.filter == f {
            return false;
        }
        s.filter = f;
        s.menu = None;
        s.set_stale(true);
        true
    });
    if !changed {
        return;
    }
    KillTimer(h, T_DEBOUNCE);
    refresh(h);
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn refresh(h: HWND) {
    use std::sync::atomic::Ordering::SeqCst;
    let (q, active_filter) = st(|s| (String::from_utf16_lossy(&s.text), s.filter));
    let seq = QUERY_SEQ.fetch_add(1, SeqCst) + 1;
    if q.trim().is_empty() {
        return apply_recent(h);
    }
    let hw = h as isize;
    let mods = st(|s| s.mods.clone());
    let scripts: Vec<_> = st(|s| s.scripts.iter().map(|x| x.2.clone()).collect());
    if q.trim_start().starts_with(content::PREFIX) {
        return if matches!(active_filter, filter::Filter::All | filter::Filter::Files) {
            search_text(h, seq, q)
        } else {
            apply_results(h, vec![])
        };
    }
    std::thread::spawn(move || {
        // Pinned matches precede calculator, commands and mods so Enter opens them.
        let mut found = ask_with_layout(&q);
        let need_apps = matches!(active_filter, filter::Filter::All | filter::Filter::Apps);
        if need_apps {
            winrust_common::apps::include_system_links(&mut found, &q);
        }
        let pins = winrust_common::search::pins();
        let n = found.iter().take_while(|p| winrust_common::search::is_pinned(&pins, p)).count();
        let pinned: Vec<String> = found.drain(..n).collect();
        // apps next, Start Menu shortcuts and Apps folder entries ranked together: Store apps (the new Outlook, Settings,
        // Calculator) have no file whose name is the app's, so only the Apps folder finds them. Among equally good
        // matches the ones launched more often (here or from Start) lead. A pinned one leads them all.
        let mut apps_rows = Vec::new();
        if need_apps {
            let catalog = winrust_common::apps::catalog(); // read before the counts are held: the first read takes a second
            winrust_common::apps::drop_gone(&mut found);
            let apps = winrust_common::usage::with(|used| winrust_common::apps::app_rows_by(&mut found, &catalog, &q, |n| used.get(n).copied().unwrap_or(0)));
            let (pinned_apps, apps): (Vec<String>, Vec<String>) = apps.into_iter().partition(|p| winrust_common::search::is_pinned(&pins, p));
            apps_rows.extend(pinned_apps);
            apps_rows.extend(apps);
        }
        let mut extras = Vec::new();
        if active_filter == filter::Filter::All {
            extras.extend(quick::answers(&q, &mods, winrust_common::proc::list));
            extras.extend(quick::settings(&q));
            extras.extend(mods_rt::search_rows(&q, &scripts));
        }
        let files = if active_filter == filter::Filter::Apps { Vec::new() } else { place::ordered(found) };
        let res = filter::apply_filter(
            active_filter,
            pinned,
            apps_rows,
            extras,
            files,
            |p| std::path::Path::new(p).is_dir(),
            |p| std::path::Path::new(p).is_file(),
        );
        if QUERY_SEQ.load(SeqCst) == seq {
            *ANSWER.lock().unwrap() = Some((seq, res));
            unsafe { PostMessageW(hw as HWND, WM_RESULTS, 0, 0) };
        }
    });
}

/// `text:phrase`: reading files takes seconds, so the card says so at once and the files replace that row.
pub(crate) unsafe fn search_text(h: HWND, seq: u64, q: String) {
    use std::sync::atomic::Ordering::SeqCst;
    let hint = |title: &str| quick::row(title, r"text:phrase *.rs C:\folder", "\u{E721}", "");
    let Some(query) = content::parse(&q) else {
        return apply_results(h, vec![hint(winrust_common::tr!("rust_search.type_the_text_to_find"))]);
    };
    apply_results(h, vec![hint(winrust_common::tr!("rust_search.reading_files"))]);
    let hw = h as isize;
    std::thread::spawn(move || {
        let post = |res: Vec<String>| {
            if QUERY_SEQ.load(SeqCst) == seq {
                *ANSWER.lock().unwrap() = Some((seq, res));
                unsafe { PostMessageW(hw as HWND, WM_RESULTS, 0, 0) };
            }
        };
        // matches appear as they are found: a first search over cold files can take minutes
        let res = match content::search(&query, || QUERY_SEQ.load(SeqCst) == seq, |sofar| post(sofar.to_vec())) {
            Some(found) if !found.is_empty() => found,
            Some(_) => vec![hint(winrust_common::tr!("rust_search.nothing_found"))],
            None => vec![hint(winrust_common::tr!("rust_search.the_search_service_does_not"))],
        };
        post(res);
    });
}

pub(crate) unsafe fn apply_results(h: HWND, res: Vec<String>) {
    st(|s| {
        // a content search adds rows under the old ones: the selection must not jump back
        let grown = !s.results.is_empty() && res.starts_with(&s.results);
        s.results = res;
        s.set_stale(false);
        s.recent = !s.run && s.text.is_empty() && !s.results.is_empty();
        if !grown {
            s.menu = None;
            (s.top, s.sel, s.sel_f) = (0, 0, 0.0);
        }
        s.th = target_height(s);
    });
    probe_results(h);
    start_anim(h);
}

/// Empty query: the files opened most recently.
pub(crate) unsafe fn apply_recent(h: HWND) {
    use std::sync::atomic::Ordering::SeqCst;
    let active_filter = st(|s| s.filter);
    if matches!(active_filter, filter::Filter::Folders | filter::Filter::Files) {
        let seq = QUERY_SEQ.fetch_add(1, SeqCst) + 1;
        let hw = h as isize;
        std::thread::spawn(move || {
            let res = filter::filter_recent(
                active_filter,
                recent::paths(),
                |p| std::path::Path::new(p).is_dir(),
                |p| std::path::Path::new(p).is_file(),
            );
            if QUERY_SEQ.load(SeqCst) == seq {
                *ANSWER.lock().unwrap() = Some((seq, res));
                unsafe { PostMessageW(hw as HWND, WM_RESULTS, 0, 0) };
            }
        });
        return;
    }
    st(|s| {
        s.results = filter::filter_recent(active_filter, recent::paths(), |_| false, |_| false);
        s.recent = !s.results.is_empty();
        s.menu = None;
        s.set_stale(false);
        (s.top, s.sel, s.sel_f) = (0, 0, 0.0);
        s.th = target_height(s);
    });
    start_anim(h);
    check_recent(h);
}
