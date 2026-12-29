//! What a starting bar does once it is on the screen: none of it changes the first picture, and at a sign-in every bit of
//! work before that picture makes the wait longer.

use super::*;

pub(crate) const TIMER: usize = 64;
const AFTER_MS: u32 = 500; // the bar has slid in

pub(super) unsafe fn soon(hwnd: HWND) { SetTimer(hwnd, TIMER, AFTER_MS, None); }

pub(crate) unsafe fn late(hwnd: HWND) {
    KillTimer(hwnd, TIMER);
    super::mark("on the screen");
    thread::spawn(fly::load_apps); // Start's list
    // Speed-page helpers: efficiency mode (Game profile, minimized programs), auto standby purge, packaged shell-process block guard
    for f in [winrust_common::eco::auto_loop as fn(), || winrust_common::calm::auto_loop(winrust_common::audio::playing), winrust_common::mem::auto_loop, winrust_common::shell_block::guard_loop] { thread::spawn(f); }
    quick::refresh();
    touchpad::start(hwnd); // the three-finger swipes Explorer cannot do (or does with its own switcher) without its taskbar
    shared::let_users_write();
    hist::init(hwnd);
    popups::start_desktop_watch();
    island::update(); // Dynamic Island (when on)
    dim::sync(hwnd); // idle dimming
    mac::welcome(); // a first install of Oxid: its welcome page, once
    let legacy_shot = opt(Opt::ShotKey);
    if legacy_shot != 0 {
        if i18n::shortcuts::get(i18n::shortcuts::Action::BarScreenshot) == i18n::shortcuts::Action::BarScreenshot.default() {
            let _ = i18n::shortcuts::set(i18n::shortcuts::Action::BarScreenshot, shotcfg::to_shortcut(legacy_shot));
        }
        set_opt(Opt::ShotKey, 0);
    }
    snip::watch_external_capture();
    pins::kept::check_later(hwnd);
    super::guard::watch(hwnd);
    super::mark("late work done");
}
