use super::{layout::*, paint::restart_banner};
use crate::*;
use i18n::install::stale_components;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub(super) fn post(h: isize) {
    unsafe { PostMessageW(h as HWND, WM_UPD_DONE, 0, 0) };
}

pub(super) fn apply_restart_state(s: &mut State, stale: HashSet<&'static str>) {
    s.restart_checked.retain(|id| stale.contains(id));
    for &id in &stale {
        if !s.restart_needed.contains(id) {
            s.restart_checked.insert(id);
        }
    }
    s.restart_needed = stale;
}

pub(super) fn spawn_check(hwnd: HWND, st: Arc<Mutex<State>>) {
    if i18n::install::update_channel() == i18n::install::UpdateChannel::Developer {
        super::channel::spawn_dev_check(hwnd, st);
        return;
    }
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.has_error = false;
        s.prog_active = false;
        s.row_state.clear();
        s.epoch = s.epoch.wrapping_add(1);
        s.status = tr!("installer.checking_for_updates").into();
        s.epoch
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let res = update::probe_latest();
        let (checked, _, _) = i18n::install::read_update_state();
        let comps = i18n::install::installed_components();
        let stale = stale_components(&comps);
        let mut s = st.lock().unwrap();
        if s.epoch != ep { return; }
        s.busy = false;
        s.checked = checked;
        s.components = comps;
        s.prev_backup = i18n::install::previous_backup_info();
        apply_restart_state(&mut s, stale);
        match res {
            Ok(Some(v)) => {
                s.has_error = false;
                s.latest = Some(v.clone());
                s.status = trf!("installer.update_available_2", v = v);
            }
            Ok(None) if !s.restart_needed.is_empty() => {
                s.has_error = false;
                s.latest = None;
                s.status = restart_banner(s.restart_needed.len());
            }
            Ok(None) => {
                s.has_error = false;
                s.latest = None;
                s.status = tr!("installer.everything_is_up_to_date").into();
            }
            Err(e) => {
                s.has_error = true;
                s.status = i18n::install::friendly_update_error(&e);
            }
        }
        drop(s);
        post(h);
    });
}

#[cfg(debug_assertions)]
pub(super) fn spawn_demo_apply(hwnd: HWND, st: Arc<Mutex<State>>, version: String) {
    let mut s = st.lock().unwrap();
    if s.busy { return; }
    s.busy = true;
    s.has_error = false;
    s.prog_active = true;
    s.prog_pct = 0;
    let comps = s.components.clone();
    s.row_state.clear();
    for &(id, _) in &comps {
        s.row_state.insert(id, RowBadge::Waiting);
    }
    s.prog_label = trf!("installer.updating_to", version = version);
    s.status = trf!("installer.demo_updating_to", version = version);
    drop(s);
    let h = hwnd as isize;
    post(h);
    thread::spawn(move || {
        let total = comps.len().max(1);
        for (idx, &(id, label)) in comps.iter().enumerate() {
            {
                let mut s = st.lock().unwrap();
                s.row_state.insert(id, RowBadge::Updating);
                s.prog_label = trf!("installer.updating_2", idx + 1, label = label, total = total);
                s.prog_pct = (((idx * 100) + 50) / total).min(99) as u8;
            }
            post(h);
            thread::sleep(std::time::Duration::from_millis(450));
            {
                let mut s = st.lock().unwrap();
                s.row_state.insert(id, RowBadge::Updated);
                s.prog_pct = (((idx + 1) * 100) / total) as u8;
            }
            post(h);
            thread::sleep(std::time::Duration::from_millis(120));
        }
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.latest = None;
        s.prog_active = false;
        s.row_state.clear();
        let demo_stale: HashSet<&'static str> = comps.iter().map(|&(id, _)| id).collect();
        apply_restart_state(&mut s, demo_stale);
        s.status = if s.restart_needed.is_empty() {
            trf!("installer.demo_complete_nothing_changed_on_disk", version = version)
        } else {
            restart_banner(s.restart_needed.len())
        };
        drop(s);
        post(h);
    });
}

pub(super) fn spawn_apply(hwnd: HWND, st: Arc<Mutex<State>>, version: String) {
    #[cfg(debug_assertions)]
    if st.lock().unwrap().demo {
        spawn_demo_apply(hwnd, st, version);
        return;
    }
    let mut s = st.lock().unwrap();
    if s.busy { return; }
    s.busy = true;
    s.has_error = false;
    s.prog_active = true;
    s.epoch = s.epoch.wrapping_add(1);
    s.prog_pct = 5;
    let comps = s.components.clone();
    s.row_state.clear();
    for &(id, _) in &comps {
        s.row_state.insert(id, RowBadge::Waiting);
    }
    s.prog_label = trf!("installer.updating_to", version = version);
    s.status = s.prog_label.clone();
    drop(s);
    let h = hwnd as isize;
    post(h);

    // Smooth single progress bar while downloading, verifying, swapping, and applying components.
    let done_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let df = done_flag.clone();
    let st_anim = st.clone();
    let comps_anim = comps.clone();
    thread::spawn(move || {
        let total = comps_anim.len().max(1);
        let mut pct: u8 = 5;
        let mut cur_idx: usize = 0;
        while !df.load(Relaxed) && pct < 92 {
            thread::sleep(std::time::Duration::from_millis(380));
            if df.load(Relaxed) { break; }
            pct = (pct + 4).min(92);
            let target_idx = ((pct as usize) * total / 100).min(total - 1);
            let mut s = st_anim.lock().unwrap();
            // Re-check after locking so a completed update cannot be overwritten with RowBadge::Updating.
            if df.load(Relaxed) { break; }
            s.prog_pct = pct;
            // no component found: the update goes on, only the bar moves
            let Some(&(id, label)) = comps_anim.get(target_idx) else { drop(s); post(h); continue };
            if target_idx != cur_idx {
                for &(prev_id, _) in comps_anim.iter().take(target_idx) {
                    s.row_state.insert(prev_id, RowBadge::Updated);
                }
                cur_idx = target_idx;
            }
            s.row_state.insert(id, RowBadge::Updating);
            s.prog_label = trf!("installer.updating_2", target_idx + 1, label = label, total = total);
            drop(s);
            post(h);
        }
    });

    thread::spawn(move || {
        let res = update::autoupdate(Some(&version));
        done_flag.store(true, Relaxed);
        let new_comps = i18n::install::installed_components();
        let stale = stale_components(&new_comps);
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.components = new_comps;
        s.prev_backup = i18n::install::previous_backup_info();
        match res {
            Ok(m) => {
                s.has_error = false;
                s.latest = None;
                s.prog_pct = 100;
                s.prog_active = false;
                s.row_state.clear();
                apply_restart_state(&mut s, stale);
                if !s.restart_needed.is_empty() {
                    for &(id, _) in &s.components.clone() {
                        if !s.restart_needed.contains(id) {
                            s.row_state.insert(id, RowBadge::Updated);
                        }
                    }
                    s.status = restart_banner(s.restart_needed.len());
                } else {
                    for &(id, _) in &s.components.clone() {
                        s.row_state.insert(id, RowBadge::Updated);
                    }
                    s.status = if m.is_empty() { tr!("installer.update_complete").into() } else { m };
                }
            }
            Err(e) => {
                s.has_error = true;
                s.prog_active = false;
                for &(id, _) in &s.components.clone() {
                    s.row_state.insert(id, RowBadge::Failed);
                }
                s.status = i18n::install::friendly_update_error(&e);
            }
        }
        drop(s);
        post(h);
    });
}

pub(super) fn spawn_restore_previous(hwnd: HWND, st: Arc<Mutex<State>>, target_ver: String) {
    {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.mutating = true;
        s.has_error = false;
        s.prog_active = true;
        s.prog_pct = 35;
        s.epoch = s.epoch.wrapping_add(1);
        s.prog_label = trf!("installer.restoring_previous", v = target_ver);
        s.status = s.prog_label.clone();
    }
    let h = hwnd as isize;
    post(h);
    thread::spawn(move || {
        let res = update::restore_previous_version();
        let comps = i18n::install::installed_components();
        let stale = stale_components(&comps);
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.mutating = false;
        s.prog_active = false;
        s.components = comps;
        s.prev_backup = i18n::install::previous_backup_info();
        apply_restart_state(&mut s, stale);
        match res {
            Ok(m) => {
                s.has_error = false;
                s.latest = None;
                s.status = if !s.restart_needed.is_empty() { restart_banner(s.restart_needed.len()) } else { m };
            }
            Err(e) => {
                s.has_error = true;
                s.status = i18n::install::friendly_update_error(&e);
            }
        }
        drop(s);
        post(h);
    });
}
