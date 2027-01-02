use super::{layout::{*, ID_CHECK, ID_UPDATE}, paint::{paint, restart_banner}, restart::*, workers::*};
use crate::*;
use i18n::install::stale_components;
use std::collections::HashMap;
#[cfg(debug_assertions)]
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => { paint(hwnd); 0 }
        WM_UPD_DONE => { InvalidateRect(hwnd, null(), 0); 0 }
        WM_UPD_ASK => { handle_ask_dialog(hwnd); 0 }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let changed = ST.with_borrow(|c| c.as_ref().is_some_and(|st| {
                let mut s = st.lock().unwrap();
                let h = hit_at(x, y, !s.restart_needed.is_empty(), s.prog_active, s.components.len(), s.busy, s.dev_on, s.prev_backup.is_some());
                let ch = s.hover != h;
                s.hover = h;
                ch
            }));
            if changed { InvalidateRect(hwnd, null(), 0); }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            if let Some(st) = ST.with_borrow(|c| c.clone()) {
                let hit = {
                    let s = st.lock().unwrap();
                    hit_at(x, y, !s.restart_needed.is_empty(), s.prog_active, s.components.len(), s.busy, s.dev_on, s.prev_backup.is_some())
                };
                if let Some(id) = hit {
                    match id {
                        ID_CHECK => {
                            let is_dev = i18n::install::update_channel() == i18n::install::UpdateChannel::Developer;
                            if is_dev { super::channel::spawn_dev_check(hwnd, st); } else { spawn_check(hwnd, st); }
                        }
                        ID_UPDATE => {
                            let (ver, dev_on, retry) = { let s = st.lock().unwrap(); (s.latest.clone(), s.dev_on, s.retry_refresh) };
                            let live_ch = i18n::install::update_channel();
                            if retry {
                                super::channel::spawn_retry_refresh(hwnd, st);
                            } else if dev_on {
                                if live_ch == i18n::install::UpdateChannel::Developer {
                                    super::dev_panel::handle_dev_primary(hwnd, st);
                                } else {
                                    let mut s = st.lock().unwrap();
                                    s.dev_on = false; s.dev_build = None; s.dev_manifest = None; s.dev_zip = None; s.latest = None;
                                    drop(s);
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            } else if let Some(v) = ver {
                                let allowed = i18n::install::filter_stable_release(Some(v.clone()), Some(&update::tracked_version()), i18n::install::dev_wait_baseline().as_deref(), live_ch).is_some();
                                if allowed {
                                    spawn_apply(hwnd, st, v);
                                } else {
                                    let mut s = st.lock().unwrap();
                                    s.dev_on = live_ch == i18n::install::UpdateChannel::Developer;
                                    s.latest = None;
                                    s.status = tr!("installer.update_channel_changed_click_check_to_re").into();
                                    drop(s);
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                        }
                        ID_RESTART_SEL => spawn_restart(hwnd, st, false),
                        ID_RESTART_ALL => spawn_restart(hwnd, st, true),
                        ID_RESTORE_PREV => {
                            let prev = st.lock().unwrap().prev_backup.clone();
                            if let Some(info) = prev {
                                let spec = i18n::dialog::DialogSpec {
                                    title: tr!("installer.restore_previous_title").into(),
                                    brand: "WinRust Updater".into(),
                                    heading: tr!("installer.restore_previous_title").into(),
                                    body: trf!("installer.restore_previous_body", from = info.from_version, to = info.to_version),
                                    bullets: vec![],
                                    icon: "\u{E777}",
                                    icon_tone: i18n::dialog::Tone::Warn,
                                    layout: i18n::dialog::ButtonLayout::Row,
                                    default_id: i18n::dialog::BTN_CANCEL,
                                    buttons: vec![
                                        i18n::dialog::DialogButton::new(i18n::dialog::BTN_CANCEL, tr!("installer.not_now"), None),
                                        i18n::dialog::DialogButton::new(i18n::dialog::BTN_PRIMARY, trf!("installer.restore_previous_btn", v = info.from_version), Some(i18n::dialog::Tone::Warn)),
                                    ],
                                };
                                if i18n::dialog::ask(hwnd, &spec) == i18n::dialog::BTN_PRIMARY {
                                    spawn_restore_previous(hwnd, st, info.from_version);
                                }
                            }
                        }
                        ID_AUTO => {
                            let want = !st.lock().unwrap().auto_on;
                            let r = update::set_autoupdate(want);
                            let mut s = st.lock().unwrap();
                            s.auto_on = i18n::install::autoupdate_enabled();
                            s.has_error = r.is_err();
                            s.status = match r { Ok(m) => m, Err(e) => i18n::install::friendly_update_error(&e) };
                            drop(s);
                            InvalidateRect(hwnd, null(), 0);
                        }
                        ID_NOTIFY => {
                            let want = !st.lock().unwrap().notify_on;
                            let r = update::set_notify_only(want);
                            let mut s = st.lock().unwrap();
                            s.notify_on = i18n::install::notify_only_enabled();
                            s.has_error = r.is_err();
                            s.status = match r { Ok(m) => m, Err(e) => i18n::install::friendly_update_error(&e) };
                            drop(s);
                            InvalidateRect(hwnd, null(), 0);
                        }
                        ID_DEV => super::channel::handle_dev_toggle(hwnd, st),
                        ID_DEV_AUTO => super::dev_panel::handle_dev_pref(hwnd, st, true),
                        ID_DEV_NOTIFY => super::dev_panel::handle_dev_pref(hwnd, st, false),
                        ID_DEV_COMMIT => super::dev_panel::handle_dev_link(st, false),
                        ID_DEV_FOLDER => super::dev_panel::handle_dev_link(st, true),
                        ID_VER_LINK => super::channel::open_installed_commit(),
                        n if n >= ID_ROW_BASE => {
                            let idx = n - ID_ROW_BASE;
                            let mut s = st.lock().unwrap();
                            if let Some(&(cid, _)) = s.components.get(idx)
                                && s.restart_needed.contains(cid)
                            {
                                if !s.restart_checked.remove(cid) {
                                    s.restart_checked.insert(cid);
                                }
                                drop(s);
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                        _ => {}
                    }
                }
            }
            0
        }
        WM_CLOSE if ST.with_borrow(|c| c.as_ref().is_some_and(|st| { let s = st.lock().unwrap(); !can_close(s.busy, s.prog_active, s.mutating) })) => 0, // closing mid-update or channel transition would stop it halfway
        WM_DESTROY => { cancel_pending_asks(); PostQuitMessage(0); 0 }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn localize_saved_note(note: &str) -> String {
    if note.is_empty() {
        String::new()
    } else if i18n::install::is_up_to_date(note) {
        tr!("installer.everything_is_up_to_date").into()
    } else if let Some(v) = note.strip_prefix("Update available: ") {
        trf!("installer.update_available_2", v = v)
    } else {
        note.to_string()
    }
}

pub(crate) fn run(#[cfg_attr(not(debug_assertions), allow(unused_variables))] demo: bool, apply_now: Option<String>, dev_intent: Option<i18n::install::DevNoticeAction>) {
    let live_channel = i18n::install::update_channel();
    let is_dev = live_channel == i18n::install::UpdateChannel::Developer;
    let (checked, raw_latest, raw_note) = if is_dev {
        let ds = i18n::install::read_dev_update_state();
        (ds.checked, None, ds.note)
    } else {
        i18n::install::read_update_state()
    };
    let cur_ver_str = update::tracked_version();
    let wait_base = i18n::install::dev_wait_baseline();
    let latest = i18n::install::filter_stable_release(raw_latest, Some(&cur_ver_str), wait_base.as_deref(), live_channel);
    let note = if !is_dev && latest.is_none() && raw_note.starts_with("Update available:") {
        localize_saved_note("Up to date")
    } else {
        localize_saved_note(&raw_note)
    };
    let components = i18n::install::installed_components();
    #[cfg(debug_assertions)]
    let stale = if demo { HashSet::new() } else { stale_components(&components) };
    #[cfg(not(debug_assertions))]
    let stale = stale_components(&components);
    let restart_checked = stale.clone();
    #[cfg(debug_assertions)]
    let demo_pair = demo.then(|| (Some("v0.8.8".into()), tr!("installer.demo_mode_update_available_v0_8_8_click").into()));
    #[cfg(not(debug_assertions))]
    let demo_pair: Option<(Option<String>, String)> = None;
    let live_channel = i18n::install::update_channel();
    let pending_refresh = demo_pair.is_none() && apply_now.is_none() && i18n::install::plugins_refresh_pending();
    let dev_plan = dev_intent.map(|_| i18n::install::resolve_dev_action(live_channel, pending_refresh));
    let stale_dev_notice = dev_plan == Some(i18n::install::DevLaunchPlan::OpenStableUpdates);
    let had_apply = apply_now.is_some();
    let allowed_apply = apply_now.filter(|v| {
        dev_intent.is_none()
            && i18n::install::filter_stable_release(Some(v.clone()), Some(&cur_ver_str), wait_base.as_deref(), live_channel).is_some()
    });
    let stale_stable_apply = had_apply && allowed_apply.is_none();
    let (init_latest, init_status) = if let Some(pair) = demo_pair {
        pair
    } else if pending_refresh {
        (Some(super::channel::retry_label().into()), super::channel::pending_status(i18n::install::installed_dev_build().as_ref()))
    } else if stale_dev_notice {
        (latest, tr!("installer.update_channel_is_now_stable_this_develo").into())
    } else if stale_stable_apply {
        (latest, tr!("installer.stable_update_notification_skipped_for_t").into())
    } else if !stale.is_empty() {
        (latest, restart_banner(stale.len()))
    } else if !note.is_empty() {
        (latest, note)
    } else if let Some(v) = &latest {
        (latest.clone(), trf!("installer.update_available_2", v = v))
    } else {
        (latest, tr!("installer.click_check_to_look_for_updates").into())
    };
    let st = Arc::new(Mutex::new(State {
        #[cfg(debug_assertions)]
        demo,
        busy: false,
        has_error: pending_refresh,
        status: init_status,
        latest: init_latest,
        checked,
        auto_on: i18n::install::autoupdate_enabled(),
        notify_on: i18n::install::notify_only_enabled(),
        dev_on: i18n::install::update_channel() == i18n::install::UpdateChannel::Developer,
        dev_auto_on: i18n::install::dev_autoupdate_enabled(),
        dev_notify_on: !i18n::dev_updates::dev_signing_configured() || i18n::install::dev_notify_only_enabled(),
        dev_build: None,
        dev_manifest: None,
        dev_zip: None,
        prev_backup: i18n::install::previous_backup_info(),
        retry_refresh: pending_refresh,
        epoch: 1,
        prog_active: false,
        mutating: false,
        prog_label: String::new(),
        prog_pct: 0,
        components,
        row_state: HashMap::new(),
        restart_needed: stale,
        restart_checked,
        hover: None,
    }));
    ST.set(Some(st.clone()));

    unsafe {
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
        let hi = GetModuleHandleW(null());
        let cls = wide("WinRustUpdater");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: cls.as_ptr(), ..zeroed() });
        let s = ui::scale();
        SCALE.set(s);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT { left: 0, top: 0, right: (UW_W * s) as i32, bottom: (UW_H * s) as i32 };
        AdjustWindowRect(&mut r, style, 0);
        let hwnd = CreateWindowExW(0, cls.as_ptr(), wide("WinRust Updater").as_ptr(), style | WS_VISIBLE, CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), hi, null());
        winrust_common::icons::apply(hwnd, 1);
        DwmSetWindowAttribute(hwnd, 20, &1i32 as *const i32 as *const _, 4);
        DwmSetWindowAttribute(hwnd, 35, &rgb(24, 24, 24) as *const u32 as *const _, 4);
        #[cfg(debug_assertions)]
        let skip_auto_check = demo;
        #[cfg(not(debug_assertions))]
        let skip_auto_check = false;
        if let Some(ver) = allowed_apply {
            spawn_apply(hwnd, st, ver);
        } else if !pending_refresh && !stale_dev_notice && !stale_stable_apply && !skip_auto_check && update::internet_online() {
            if dev_plan == Some(i18n::install::DevLaunchPlan::OpenDevCheck)
                || live_channel == i18n::install::UpdateChannel::Developer
            {
                super::channel::spawn_dev_check(hwnd, st);
            } else {
                spawn_check(hwnd, st);
            }
        }
        let mut m: MSG = zeroed();
        while winrust_common::msg::next(&mut m) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
