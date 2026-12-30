//! The top bar of the Oxid style, as a Mac has one: a thin strip of glass along the main monitor's top edge. At the left a
//! logo with its menu and the name of the app in use; at the right what stood at the dock's right end (tray, language,
//! network, sound, battery, bell, clock), drawn and hit-tested by the dock's own code. The dock keeps Start and the apps.

use super::*;

pub(crate) mod clock_place;
mod draw;
mod left;
mod mouse;
pub(crate) mod speed;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod tests;
pub(crate) mod title;
pub(crate) mod unread;

const H: i32 = 28; // logical px
const SPEED: i32 = LOGO - 1; // the network speed, which opens its details
const FRAME_TIMER: usize = 4;
const WALL_TIMER: usize = 43;

/// Which part of the Oxid dock its code draws, lays out or hit-tests now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Part {
    Whole, // the dock with everything on it
    Dock,  // the main dock beside a top bar: Start and the apps
    Group, // the top bar: the right group alone
}

/// What the bar keeps between two frames: its hover fades and its last click.
struct State {
    hot: i32,
    hv: HashMap<i32, (f32, u64)>,
    press: (i32, u64),
}

thread_local! {
    static WND: Cell<HWND> = const { Cell::new(null_mut()) };
    static GROUP: Cell<bool> = const { Cell::new(false) }; // set while the dock's code runs for the top bar
    static STATE: RefCell<State> = RefCell::new(State { hot: NONE, hv: HashMap::new(), press: (i32::MIN, 0) });
    static UNDER: Cell<(bool, [i32; 4])> = const { Cell::new((false, [0; 4])) }; // the window last seen under it
}

/// The top bar is switched on; only the Oxid dock has one.
pub(crate) fn on() -> bool {
    #[cfg(test)]
    let wanted = TEST_ON.get(); // not this PC's own setting
    #[cfg(not(test))]
    let wanted = opt(Opt::MenuBar) != 0;
    wanted && mac_dock()
}
#[cfg(test)]
thread_local! { pub(crate) static TEST_ON: Cell<bool> = const { Cell::new(false) }; }

pub(crate) fn part() -> Part {
    if GROUP.get() { Part::Group } else if on() && !second::lent() { Part::Dock } else { Part::Whole }
}

/// The setting for the title bars in it.
pub(crate) fn title_words() -> (&'static str, &'static str) { title::setting_words() }

/// Runs `f` with the dock's code laying out and drawing the top bar.
unsafe fn as_group<R>(f: impl FnOnce() -> R) -> R {
    let was = GROUP.replace(true);
    let out = f();
    GROUP.set(was);
    out
}

/// The px the top bar takes at the top of the main monitor, 0 when it is off.
pub(crate) fn height() -> i32 {
    if on() { sc(H) } else { 0 }
}

/// The work area `work` of the monitor that starts at `top`, below the top bar.
pub(crate) fn below(work: RECT, top: i32) -> RECT {
    RECT { top: work.top.max(top + height()), ..work }
}

/// Its window, None when it is off.
pub(crate) fn window() -> Option<HWND> {
    Some(WND.get()).filter(|w| !w.is_null())
}

/// The panel `k` belongs to what stands in the top bar, so it opens under it.
pub(crate) fn holds(k: fly::Kind) -> bool {
    on() && matches!(k, fly::Kind::Quick | fly::Kind::Volume | fly::Kind::Mixer | fly::Kind::Brightness | fly::Kind::Wifi | fly::Kind::Bt | fly::Kind::Night | fly::Kind::Net | fly::Kind::Cal)
}

/// The button of the panel `k` in the bar: its middle on the screen and half its width. The one under the pointer `at`,
/// or without a click the one the panel is known by.
pub(crate) unsafe fn button(k: fly::Kind, at: POINT) -> Option<(i32, i32)> {
    let w = window()?;
    let (x, y) = (at.x - barmon::left(), at.y - barmon::top());
    let own: &[i32] = match k {
        fly::Kind::Wifi => &[WIFI_I],
        fly::Kind::Bt => &[DEV_I, BAT_I, WIFI_I],
        fly::Kind::Cal if fly::notes_only() => &[BELL],
        fly::Kind::Cal => &[CLOCK],
        fly::Kind::Net => &[SPEED],
        fly::Kind::Quick | fly::Kind::Night | fly::Kind::Brightness => &[WIFI_I, BAT_I, DEV_I, VOL_I],
        _ => &[VOL_I],
    };
    let under = if (0..height()).contains(&y) && (0..barmon::width()).contains(&x) { mouse::hit(w, x) } else { NONE };
    // not something else that happens to be under the pointer: a panel can be asked for with a key
    let first = Some(under).filter(|h| own.contains(h) || k == fly::Kind::Net && unread::is(*h));
    let r = first.into_iter().chain(own.iter().copied()).filter_map(|h| mouse::cell(w, h)).find(|r| r.right > r.left)?;
    Some((barmon::left() + (r.left + r.right) / 2, ((r.right - r.left) / 2).min(sc(30))))
}

/// The left edge of the panel `k`, `w` px wide, on the monitor `mon` (`sys`: the same as the bar sees it): it hangs under
/// its button, `air` px inside the screen.
pub(crate) unsafe fn panel_x(k: fly::Kind, w: i32, mon: [i32; 4], sys: [i32; 4], air: i32) -> Option<i32> {
    let mut at: POINT = zeroed();
    GetCursorPos(&mut at);
    let (cx, _) = button(k, at)?;
    let cx = fly::map_coord(cx, sys[0], sys[2], mon[0], mon[2]);
    Some((cx - w / 2).min(mon[2] - w - air).max(mon[0] + air))
}

/// Creates, places or removes the bar to match the setting. Called whenever the main bar is placed.
pub(crate) unsafe fn sync() {
    if !on() {
        return release();
    }
    let mut w = WND.get();
    if w.is_null() {
        let (hi, class) = (GetModuleHandleW(null()), wide("topbar_menubar"));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(mouse::proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed() });
        w = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED, class.as_ptr(), null(), WS_POPUP, barmon::left(), barmon::top(), 1, 1, null_mut(), null_mut(), hi, null());
        if w.is_null() {
            return;
        }
        WND.set(w);
    }
    mac_glass(w);
    liquid::aside(w, true);
    // SWP_NOZORDER: topmost from its creation on; raising it again would put it over a game (see `place`)
    SetWindowPos(w, null_mut(), barmon::left(), barmon::top(), barmon::width(), height(), SWP_NOACTIVATE | SWP_NOZORDER);
    show(!FULLSCREEN.load(Relaxed));
    InvalidateRect(w, null(), 0);
}

/// Away while an app fills the main monitor, back after it.
pub(crate) unsafe fn show(on: bool) {
    let Some(w) = window() else { return };
    if (IsWindowVisible(w) != 0) != on {
        liquid::note(if on { "top bar shown" } else { "top bar hidden" });
        if !on { tray::hover::leave(w); }
        ShowWindow(w, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        InvalidateRect(w, null(), 0);
    }
}

pub(crate) unsafe fn invalidate() {
    if let Some(w) = window() {
        InvalidateRect(w, null(), 0);
    }
}

/// The glass copies the screen again.
unsafe fn refresh(w: HWND) {
    KillTimer(w, WALL_TIMER);
    liquid::refresh(w);
    InvalidateRect(w, null(), 0);
}

/// Once a second: the glass is made anew when a window came under the bar, moved there or left.
pub(crate) unsafe fn tick() {
    let Some(w) = window().filter(|&w| IsWindowVisible(w) != 0) else { return };
    if speed::read() | unread::read() {
        InvalidateRect(w, null(), 0);
    }
    title::update();
    let now = mac::under(GetForegroundWindow(), w);
    let was = UNDER.replace(now);
    if now.0 != was.0 || (now.0 && now.1 != was.1) {
        refresh(w);
    }
}

pub(crate) unsafe fn release() {
    let w = WND.replace(null_mut());
    if w.is_null() {
        return;
    }
    tray::hover::leave(w);
    liquid::forget(w);
    DestroyWindow(w);
    second::drop_frame(w);
}

/// The layout of the bar as the dock's code gives it, for its window `w`.
unsafe fn group_layout(w: HWND) -> Layout {
    let mut c: RECT = zeroed();
    GetClientRect(w, &mut c);
    layout(c.right)
}

/// The tray overflow opens here: the bar and the screen x of the chevron.
pub(crate) unsafe fn chevron_at() -> Option<(HWND, i32)> {
    let w = window()?;
    Some((w, as_group(|| tip_cx(&group_layout(w), TAPP))))
}

/// Where the tray icon `index` (into TAPPS) is drawn, in the bar's window: at the chevron when only the flyout shows it.
pub(crate) unsafe fn tray_rect(index: usize) -> Option<(HWND, RECT)> {
    let w = window()?;
    as_group(|| {
        let slot = tray::bar_idx().iter().position(|&i| i == index).map_or(0, |k| tray::tray_slot(k, tray::chevron_shown()));
        let mut c: RECT = zeroed();
        GetClientRect(w, &mut c);
        Some((w, tray::main_icon_bounds(c, layout(c.right).apps.0 + slot as i32 * sc(24))))
    })
}

/// `--preview menubar`: the bar alone, drawn into the picture.
pub(crate) unsafe fn preview() {
    opt_vals()[Opt::MenuBar as usize].store(1, Relaxed); // for this process only
    let speed = opt(Opt::BarSpeed).max(1);
    opt_vals()[Opt::BarSpeed as usize].store(speed, Relaxed);
    LANG_LABEL.set(lang::short_of(GetKeyboardLayout(0) as u32 & 0xffff));
    refresh_status();
    speed::sample();
    widgets::poll();
    if std::env::var_os("OXID_PREVIEW_TITLE").is_some() { title::sample(); }
    if std::env::var_os("OXID_PREVIEW_UNREAD").is_some() { unread::sample(&[(0, 3), (1, 12)]); }
    sync();
}
