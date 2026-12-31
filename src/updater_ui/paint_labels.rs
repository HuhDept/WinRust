pub(super) fn fmt_age(secs: Option<u64>) -> String {
    let Some(ts) = secs else {
        return tr!("installer.never_checked").into();
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(ts, |d| d.as_secs());
    let diff = now.saturating_sub(ts);
    if diff < 60 {
        tr!("installer.just_now").into()
    } else if diff < 3600 {
        trf!("installer.min_ago", diff / 60)
    } else {
        trf!("installer.hr_ago", diff / 3600)
    }
}

pub(crate) fn restart_banner(count: usize) -> String {
    if count == 1 {
        tr!("installer.k_1_running_app_needs_to_restart_to_apply").into()
    } else {
        trf!("installer.running_apps_need_to_restart_to_apply_th", count = count)
    }
}
