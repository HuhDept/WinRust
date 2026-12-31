use super::{layout::*, paint::restart_banner, workers::*};
use crate::*;
use i18n::install::stale_components;
use std::sync::{Arc, Mutex};

pub(super) fn spawn_restart(hwnd: HWND, st: Arc<Mutex<State>>, all: bool) {
    #[cfg(debug_assertions)]
    let is_demo = st.lock().unwrap().demo;
    let targets = {
        let mut s = st.lock().unwrap();
        if s.busy || s.restart_needed.is_empty() {
            return;
        }
        let targets: Vec<(&'static str, &'static str)> = s
            .components
            .iter()
            .copied()
            .filter(|(id, _)| s.restart_needed.contains(id) && (all || s.restart_checked.contains(id)))
            .collect();
        if targets.is_empty() {
            return;
        }
        s.busy = true;
        s.has_error = false;
        s.prog_active = true;
        s.prog_pct = 10;
        s.prog_label = tr!("installer.restarting_apps").into();
        s.status = s.prog_label.clone();
        for &(id, _) in &targets {
            s.row_state.insert(id, RowBadge::Waiting);
        }
        targets
    };
    let h = hwnd as isize;
    post(h);

    thread::spawn(move || {
        let total = targets.len().max(1);
        #[cfg(debug_assertions)]
        if is_demo {
            for (idx, &(id, label)) in targets.iter().enumerate() {
                {
                    let mut s = st.lock().unwrap();
                    s.row_state.insert(id, RowBadge::Updating);
                    s.prog_label = trf!("installer.restarting", idx + 1, label = label, total = total);
                    s.prog_pct = (((idx * 100) + 50) / total).min(99) as u8;
                }
                post(h);
                thread::sleep(std::time::Duration::from_millis(260));
                let mut s = st.lock().unwrap();
                s.restart_needed.remove(id);
                s.restart_checked.remove(id);
                s.row_state.insert(id, RowBadge::Restarted);
                s.prog_pct = (((idx + 1) * 100) / total) as u8;
                drop(s);
                post(h);
            }
            let mut s = st.lock().unwrap();
            s.busy = false;
            s.prog_active = false;
            s.status = if s.restart_needed.is_empty() {
                tr!("installer.demo_all_updated_apps_restarted").into()
            } else {
                restart_banner(s.restart_needed.len())
            };
            drop(s);
            post(h);
            return;
        }

        let mut errs: Vec<String> = vec![];
        for (idx, &(id, label)) in targets.iter().enumerate() {
            {
                let mut s = st.lock().unwrap();
                s.row_state.insert(id, RowBadge::Updating);
                s.prog_label = trf!("installer.restarting", idx + 1, label = label, total = total);
                s.prog_pct = (((idx * 100) + 50) / total).min(99) as u8;
            }
            post(h);
            if let Err(e) = restart_component(id) {
                errs.push(format!("{id}: {e}"));
            }
        }
        thread::sleep(std::time::Duration::from_millis(300));
        let comps = i18n::install::installed_components();
        let remaining = stale_components(&comps);
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.prog_active = false;
        s.components = comps;
        for &(id, _) in &targets {
            if !remaining.contains(id) {
                s.row_state.insert(id, RowBadge::Restarted);
            } else {
                s.row_state.remove(id);
            }
        }
        apply_restart_state(&mut s, remaining);
        if !errs.is_empty() {
            s.has_error = true;
            s.status = errs.join("; ");
        } else if !s.restart_needed.is_empty() {
            s.has_error = false;
            s.status = restart_banner(s.restart_needed.len());
        } else {
            s.has_error = false;
            s.status = trf!("installer.done_all_updated_apps_restarted_and_are", update::tracked_version());
        }
        drop(s);
        post(h);
    });
}
