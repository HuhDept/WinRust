//! The window: drawing (GDI+ shapes, GDI text), layout, dialogs and the message loop handler.
use crate::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
use winrust_i18n::{tr, tr_fmt};
use winrust_ui::dpi::{DpiScale, PhysicalPx};
use winrust_ui::render::gdi::{
    DoubleBufferedDc, DpiFontCache, FontSelection, Gfx, client_rect, draw_text, fill_solid,
    font_for, frame_solid, select_font, text_width,
};
use winrust_ui::widgets::{MouseEv, RectP, VirtualList};
use winrust_ui::window::{
    MouseInfo, WindowConfig, WindowEvent, WindowHandler, create_window, run_message_loop,
};

// ---------- drawing ----------
//
// One back buffer per paint: GDI+ for the anti-aliased shapes, then GDI (ClearType) for text on top.

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// COLORREF (0x00BBGGRR) + alpha -> GDI+ ARGB.
pub(crate) const fn argb(c: u32, a: u8) -> u32 {
    (a as u32) << 24 | (c & 255) << 16 | (c >> 8 & 255) << 8 | (c >> 16 & 255)
}

pub(crate) fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let m = |sh: u32| (((a >> sh & 255) as f32) * (1.0 - t) + ((b >> sh & 255) as f32) * t) as u32;
    m(0) | m(8) << 8 | m(16) << 16
}

pub(crate) type Box4 = [f32; 4]; // left, top, right, bottom in logical px

/// Draw helper over winrust-ui's RAII: cached fonts, GDI+ shapes, no manual GDI object
/// management in the screens code (`CreateFontW`/`BeginPaint`/`DeleteObject` live in winrust-ui).
pub(crate) struct Painter<'a> {
    dc: HDC,
    gfx: Option<&'a Gfx>,
    s: f32,
    fonts: &'a DpiFontCache,
}

impl<'a> Painter<'a> {
    fn new(dc: HDC, gfx: Option<&'a Gfx>, s: f32, fonts: &'a DpiFontCache) -> Painter<'a> {
        Painter { dc, gfx, s, fonts }
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
    fn dev(&self, b: Box4) -> RectP {
        RectP {
            left: self.px(b[0]),
            top: self.px(b[1]),
            right: self.px(b[2]),
            bottom: self.px(b[3]),
        }
    }

    /// Solid box; `rad > 0` gives rounded corners; `color` is ARGB (screens pass `argb(...)`).
    fn shape(&self, b: Box4, rad: f32, color: u32) {
        let r = self.dev(b);
        match self.gfx {
            Some(g) => g.fill_round_argb(r, rad, color),
            None => fill_solid(self.dc, r, color & 0x00FF_FFFF),
        }
    }

    /// Rounded box with a 1 px outline (`line == fill` for none); plain colours.
    fn round(&self, b: Box4, rad: f32, fill: u32, line: u32) {
        let r = self.dev(b);
        match self.gfx {
            Some(g) => g.round_box(r, rad, fill, line),
            None => {
                fill_solid(self.dc, r, fill);
                if line != fill {
                    frame_solid(self.dc, r, line);
                }
            }
        }
    }

    fn font(&self, size: f32, weight: i32, face: &str) -> FontSelection {
        self.fonts
            .custom(self.dc, face, self.px(size).max(6), weight)
    }

    #[allow(clippy::too_many_arguments)] // mirrors the DrawText call shape
    fn text_in(
        &self,
        s: impl AsRef<str>,
        b: Box4,
        size: f32,
        weight: i32,
        color: u32,
        flags: u32,
        face: &str,
    ) {
        let s = s.as_ref();
        let _f = self.font(size, weight, face);
        draw_text(self.dc, self.dev(b), s, color, flags);
    }

    fn text(&self, s: impl AsRef<str>, b: Box4, size: f32, weight: i32, color: u32, flags: u32) {
        self.text_in(
            s,
            b,
            size,
            weight,
            color,
            flags,
            winrust_common::style::sans_face(),
        );
    }

    /// Width of a single line of text, logical px.
    fn width(&self, s: impl AsRef<str>, size: f32, weight: i32) -> f32 {
        let s = s.as_ref();
        let _f = self.font(size, weight, winrust_common::style::sans_face());
        text_width(self.dc, s) as f32 / self.s
    }
}

// layout, logical px: a setup wizard. A dark header with the accent line under it, the steps on the left, one page at a
// time on the right, the buttons at the bottom right.
pub(crate) const WIN_W: f32 = 800.0;
pub(crate) const WIN_H: f32 = 650.0;
const HEAD_H: f32 = 64.0;
const SIDE_W: f32 = 210.0;
const PAD: f32 = 32.0;
const X0: f32 = SIDE_W + PAD; // left edge of the page
const X1: f32 = WIN_W - PAD; // right edge of the page
const FOOT_Y: f32 = WIN_H - 68.0; // the footer's hairline
pub(crate) const BTN_H: f32 = 34.0;
const BTN_Y: f32 = WIN_H - 50.0;
pub(crate) const BTN_W: f32 = 130.0;
pub(crate) const N_READY: usize = {
    let (mut n, mut i) = (0, 0);
    while i < PLUGINS.len() {
        if PLUGINS[i].actions.is_some() && PLUGINS[i].bulk {
            n += 1;
        }
        i += 1;
    }
    n
};
/// Tools that change system behaviour (debloat) or remove apps for good (purge): their own group, never ticked by default.
pub(crate) const N_EXTRA: usize = {
    let (mut n, mut i) = (0, 0);
    while i < PLUGINS.len() {
        if PLUGINS[i].actions.is_some() && !PLUGINS[i].bulk {
            n += 1;
        }
        i += 1;
    }
    n
};
pub(crate) const ROW_H: f32 = 28.0;
const LIST_TOP: f32 = 180.0; // the custom page's first row
const EXTRA_SEC_Y: f32 = LIST_TOP + N_READY as f32 * ROW_H + 12.0;
const EXTRA_TOP: f32 = EXTRA_SEC_Y + 26.0;
const NOTE_Y: f32 = FOOT_Y - 50.0; // status / the hovered component's description
const _: () = assert!(
    EXTRA_TOP + N_EXTRA as f32 * ROW_H <= NOTE_Y,
    "the custom list runs into the note: make WIN_H taller"
);

// clickable things
pub(crate) const ID_MAIN: usize = 0; // the primary button of the page
pub(crate) const ID_ROLLBACK: usize = 1;
pub(crate) const ID_OK: usize = 2;
pub(crate) const ID_CANCEL: usize = 3;
pub(crate) const ID_SWITCH: usize = 4;
pub(crate) const ID_GEAR: usize = 5;
pub(crate) const ID_LANG: usize = 6;
pub(crate) const ID_SHELL: usize = 7; // settings panel: replace Explorer with rust-explorer
pub(crate) const ID_ALL: usize = 8; // "select all / none" on the custom page
pub(crate) const ID_UPDATE: usize = 9; // "update available" link at the bottom of the step list
const ID_BACK: usize = 10;
const ID_EXPRESS: usize = 11;
const ID_CUSTOM: usize = 12;
const ID_TRY: usize = 13; // "try without installing" on the first page, nothing installed yet
const ID_SAFE: usize = 14;
const MODE_CARDS: [usize; 3] = [ID_EXPRESS, ID_CUSTOM, ID_SAFE];
pub(crate) const ID_CHECK: usize = 100; // + plugin index: the whole row toggles it
pub(crate) const STARTING: usize = usize::MAX - 1; // JOB before apply() picks its first step

pub(crate) const HEAD: u32 = rgb(16, 16, 16); // header and title bar
const SIDE: u32 = rgb(24, 24, 24); // the step list
const ON_ACCENT: u32 = rgb(12, 12, 12); // text and ticks on the accent colour

/// What the last job did, (plugin, install?, error) in order: the done page lists it.
pub(crate) static RESULTS: Mutex<Vec<(usize, bool, Option<String>)>> = Mutex::new(Vec::new());

/// Installable components, in install order (topbar comes before rust-explorer, which needs it).
pub(crate) fn ready() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && PLUGINS[i].bulk)
}

/// The second group: on request only (command line `install debloat` or its box here).
pub(crate) fn extras() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && !PLUGINS[i].bulk)
}

/// Every row of the custom page: the components, then the extras.
pub(crate) fn rows() -> impl Iterator<Item = usize> {
    ready().chain(extras())
}

/// The rows that are ticked, in install order (extras last).
pub(crate) fn chosen() -> impl Iterator<Item = usize> {
    rows().filter(|&i| SELECTED[i].load(Relaxed))
}

/// What the button would do now: (to remove, to install).
pub(crate) fn diff() -> (Vec<usize>, Vec<usize>) {
    plan(
        &rows().collect::<Vec<_>>(),
        |i| INSTALLED[i].load(Relaxed),
        |i| SELECTED[i].load(Relaxed),
    )
}

/// The ticks as the custom page starts: what is installed, plus the recommended components on a fresh machine.
pub(crate) fn reset_selection() {
    for i in ready() {
        SELECTED[i].store(
            selected_by_default(PLUGINS[i].name, INSTALLED[i].load(Relaxed)),
            Relaxed,
        );
    }
    for i in extras() {
        SELECTED[i].store(INSTALLED[i].load(Relaxed), Relaxed); // an applied extra shows as on; a new one is never pre-ticked
    }
}

/// What "Express" installs (the components not there yet), in install order.
fn express_adds() -> Vec<usize> {
    rows()
        .filter(|&i| {
            !INSTALLED[i].load(Relaxed) && express_pick(PLUGINS[i].name, PLUGINS[i].bulk, false)
        })
        .collect()
}

fn safe_steps() -> (Vec<usize>, bool) {
    safe_plan(ready().map(|i| (i, PLUGINS[i].name, INSTALLED[i].load(Relaxed))))
}

/// The running job's steps, (plugin, install?) in order: the progress page reads it.
pub(crate) static STEPS: Mutex<Vec<(usize, bool)>> = Mutex::new(Vec::new());

fn primary_box() -> Box4 {
    [X1 - BTN_W, BTN_Y, X1, BTN_Y + BTN_H]
}

fn back_box() -> Box4 {
    let p = primary_box();
    [p[0] - 10.0 - BTN_W, p[1], p[0] - 10.0, p[3]]
}

/// "Remove WinRust": plain red text at the bottom left of the first page.
pub(crate) fn rollback_box(_w: f32) -> Box4 {
    [X0 - 4.0, BTN_Y, X0 + 170.0, BTN_Y + BTN_H]
}

/// "Try for 15 minutes": where "Remove WinRust" is once something is installed, a bit wider.
fn try_box() -> Box4 {
    [X0 - 4.0, BTN_Y, X0 + 330.0, BTN_Y + BTN_H]
}

/// The choice cards of the first page, in MODE_CARDS order.
fn card_box(k: usize) -> Box4 {
    let t = 206.0 + k as f32 * 104.0;
    [X0, t, X1, t + 90.0]
}

/// Row `k` of rows() on the custom page: the first N_READY in the components group, the rest in the extras group.
pub(crate) fn row_box(k: usize, _w: f32) -> Box4 {
    let t = if k < N_READY {
        LIST_TOP + k as f32 * ROW_H
    } else {
        EXTRA_TOP + (k - N_READY) as f32 * ROW_H
    };
    [X0, t, X1, t + ROW_H]
}

const NAME_X: f32 = X0 + 54.0; // the name column of a row
const DESC_X: f32 = X0 + 232.0; // the short description column

/// Settings gear after the name of the plugin that has settings (topbar): (plugin index, box).
pub(crate) fn gear_box(w: f32) -> Option<(usize, Box4)> {
    let (k, i) = ready().enumerate().find(|&(_, i)| PLUGINS[i].settings)?;
    let r = row_box(k, w);
    Some((i, [DESC_X - 30.0, r[1] + 5.0, DESC_X - 6.0, r[3] - 5.0]))
}

/// "Select all / none" at the right end of the components caption.
pub(crate) fn all_box(_w: f32) -> Box4 {
    [X1 - 160.0, LIST_TOP - 28.0, X1, LIST_TOP - 6.0]
}

/// On/off switch inside the settings panel's first row.
pub(crate) fn switch_box(w: f32) -> Box4 {
    let (d, _, _) = dialog_boxes(w);
    let mid = d[1] + 72.0 + 32.0;
    [
        d[2] - 24.0 - 16.0 - 40.0,
        mid - 12.0,
        d[2] - 24.0 - 16.0,
        mid + 12.0,
    ]
}

/// Second switch row of the settings panel: which shell to install.
pub(crate) fn shell_switch_box(w: f32) -> Box4 {
    let b = switch_box(w);
    [b[0], b[1] + 64.0, b[2], b[3] + 64.0]
}

/// Index of rust-explorer in PLUGINS.
fn explorer_idx() -> Option<usize> {
    PLUGINS
        .iter()
        .position(|p| p.name == crate::selection::RUST_EXPLORER)
}

/// "Update available: v0.6.0" at the bottom of the step list.
pub(crate) fn update_box(_w: f32) -> Box4 {
    [20.0, WIN_H - 78.0, SIDE_W - 12.0, WIN_H - 56.0]
}

/// The language drop-down at the right end of the header, and one item of its list.
pub(crate) fn lang_box(_w: f32) -> Box4 {
    [X1 - 132.0, 19.0, X1, 45.0]
}
const LANG_ITEM_H: f32 = 26.0; // one item of the open list
const LANG_LIST: &str = "WinRustLangList";

/// Dialog panel and its (cancel, ok) buttons.
pub(crate) fn dialog_boxes(w: f32) -> (Box4, Box4, Box4) {
    let (dw, dh) = (520.0, 440.0);
    let (l, t) = ((w - dw) / 2.0, (WIN_H - dh) / 2.0);
    let (bt, r) = (t + dh - 20.0 - BTN_H, l + dw - 20.0);
    (
        [l, t, l + dw, t + dh],
        [r - BTN_W - 8.0 - BTN_W, bt, r - BTN_W - 8.0, bt + BTN_H],
        [r - BTN_W, bt, r, bt + BTN_H],
    )
}

/// Pixels per logical px: the screen's DPI, shrunk so the whole window fits the work area (small screens, big DPI).
pub(crate) fn scale() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        let mut s = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);
        let mut wa: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) != 0 {
            let frame = GetSystemMetrics(SM_CYCAPTION) + 2 * GetSystemMetrics(SM_CYFIXEDFRAME) + 8;
            s = s.min(((wa.bottom - wa.top - frame) as f32 / WIN_H).max(0.5));
        }
        s
    }
}

/// A button: `kind` 0 = primary (accent), 1 = secondary (outlined), 2 = danger (red), 3 = disabled.
fn button(ui: &Painter, b: Box4, label: impl AsRef<str>, kind: u8, hot: bool) {
    let label = label.as_ref();
    let (fill, line, fg, wt) = match kind {
        0 => (ACCENT, ACCENT, ON_ACCENT, 700),
        1 => (BG, rgb(120, 120, 120), TEXT, 600),
        2 => (BAD, BAD, rgb(255, 255, 255), 700),
        _ => (rgb(52, 52, 52), rgb(52, 52, 52), lerp(DIM, BG, 0.3), 600),
    };
    let (fill, line) = if hot && kind != 3 {
        (
            lerp(fill, rgb(255, 255, 255), 0.12),
            lerp(line, rgb(255, 255, 255), 0.2),
        )
    } else {
        (fill, line)
    };
    ui.round(b, 3.0, fill, line);
    ui.text(
        label.to_uppercase(),
        b,
        12.5,
        wt,
        fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

/// The on/off switch of the settings panel.
fn switch(ui: &Painter, b: Box4, on: bool, dim: bool) {
    let track = if on { ACCENT } else { rgb(72, 72, 74) };
    let track = if dim { lerp(track, PANEL, 0.5) } else { track };
    let h = b[3] - b[1];
    ui.round(b, h / 2.0, track, track);
    let k = h - 4.0;
    let x = if on { b[2] - 2.0 - k } else { b[0] + 2.0 };
    ui.round(
        [x, b[1] + 2.0, x + k, b[3] - 2.0],
        k / 2.0,
        rgb(255, 255, 255),
        rgb(255, 255, 255),
    );
}

/// A square check box: accent with a tick when on.
fn check(ui: &Painter, b: Box4, on: bool, dim: bool) {
    let c = if dim { lerp(ACCENT, BG, 0.5) } else { ACCENT };
    if on {
        ui.round(b, 2.0, c, c);
        ui.text_in(
            "\u{E73E}",
            b,
            11.0,
            700,
            ON_ACCENT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            winrust_common::style::icon_face(),
        );
    } else {
        ui.round(b, 2.0, BG, if dim { BORDER } else { rgb(120, 120, 120) });
    }
}

/// A round option button centred on (x, y).
fn radio(ui: &Painter, x: f32, y: f32, on: bool) {
    let r = 9.0;
    ui.round(
        [x - r, y - r, x + r, y + r],
        r,
        BG,
        if on { ACCENT } else { rgb(120, 120, 120) },
    );
    if on {
        ui.round([x - 5.0, y - 5.0, x + 5.0, y + 5.0], 5.0, ACCENT, ACCENT);
    }
}

/// The coloured glyph of a component.
fn tile_color(name: &str) -> u32 {
    match name {
        "rust-search" => rgb(10, 132, 255),
        "rtaskmgr-win32" => rgb(48, 209, 88),
        "topbar" => rgb(94, 92, 230),
        "rust-explorer" | "rust-explorer-app" => rgb(255, 159, 10),
        "wiztree" => rgb(191, 90, 242),
        "photoview" => rgb(255, 55, 95),
        "wintools" => rgb(48, 176, 199),
        "debloat" => rgb(100, 210, 255),
        "purge" => rgb(255, 69, 58),
        _ => rgb(142, 142, 147),
    }
}

/// The page's title and the line under it.
fn title(ui: &Painter, t: impl AsRef<str>, sub: impl AsRef<str>) {
    let t = t.as_ref();
    let sub = sub.as_ref();
    ui.text(
        t,
        [X0, 90.0, X1, 122.0],
        22.0,
        600,
        TEXT,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    ui.text(
        sub,
        [X0, 122.0, X1, 144.0],
        13.0,
        400,
        DIM,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
}

/// The status line (the last job's message, a language switch) or `fallback`, wrapped over two lines above the footer.
fn note(ui: &Painter, fallback: impl AsRef<str>) {
    let fallback = fallback.as_ref();
    let (m, ok) = MSG.lock().unwrap().clone();
    let (m, fg) = if m.is_empty() {
        (fallback.to_string(), DIM)
    } else if ok {
        (m, GOOD)
    } else {
        (m, BAD)
    };
    ui.text(
        &m,
        [X0, NOTE_Y, X1, FOOT_Y - 8.0],
        12.0,
        400,
        fg,
        DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
    );
}

fn names(v: &[usize]) -> String {
    v.iter()
        .map(|&i| PLUGINS[i].name)
        .collect::<Vec<_>>()
        .join(", ")
}

impl InstallerUi {
    pub(crate) fn paint(&self, hwnd: HWND, hdc: HDC) {
        let rc = client_rect(hwnd);
        let (cw, _ch) = (rc.right, rc.bottom);
        let mut mem = DoubleBufferedDc::new(hdc, rc, BG);
        let s = scale();
        let gfx = Gfx::from_dc(mem.dc());
        let ui = Painter::new(mem.dc(), gfx.as_ref(), s, &self.fonts);
        let w = cw as f32 / s;
        let hover = self.hover;
        let focus = self.focus;
        let hot = |id: usize| hover == Some(id) || focus == id;
        let icons = winrust_common::style::icon_face();
        let hair = 1.0 / s;
        let page = self.page;
        let mode = self.mode;

        // header: the name on the left, the language on the right, the accent line under it
        ui.shape([0.0, 0.0, w, HEAD_H], 0.0, argb(HEAD, 255));
        ui.shape([0.0, HEAD_H, w, HEAD_H + 3.0], 0.0, argb(ACCENT, 255));
        let mark = [PAD - 6.0, 19.0, PAD + 20.0, 45.0];
        ui.round(mark, 3.0, ACCENT, ACCENT);
        ui.text(
            "W",
            mark,
            16.0,
            800,
            ON_ACCENT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        ui.text(
            "WinRust",
            [PAD + 32.0, 0.0, X1, HEAD_H],
            20.0,
            700,
            TEXT,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER,
        );
        let tw = ui.width("WinRust", 20.0, 700);
        ui.text(
            tr("Setup"),
            [PAD + 40.0 + tw, 0.0, X1 - 140.0, HEAD_H],
            16.0,
            300,
            DIM,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER,
        );
        let lb = lang_box(w);
        let open = LANG_OPEN.get().is_some();
        ui.round(
            lb,
            3.0,
            if hot(ID_LANG) || open {
                rgb(40, 40, 40)
            } else {
                HEAD
            },
            if open { ACCENT } else { rgb(70, 70, 70) },
        );
        ui.text(
            i18n::lang().name(),
            [lb[0] + 10.0, lb[1], lb[2] - 26.0, lb[3]],
            13.0,
            400,
            TEXT,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        ui.text_in(
            if open { "\u{E70E}" } else { "\u{E70D}" },
            [lb[2] - 22.0, lb[1], lb[2] - 8.0, lb[3]],
            9.0,
            400,
            DIM,
            DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
            icons,
        );

        // the steps on the left: the current one lit, the done ones ticked
        ui.shape(
            [0.0, HEAD_H + 3.0, SIDE_W, WIN_H + 1.0],
            0.0,
            argb(SIDE, 255),
        );
        let steps_names = [
            tr("Options"),
            tr("Components"),
            tr("Installing"),
            tr("Finish"),
        ];
        for (k, label) in steps_names.iter().enumerate() {
            let y = 100.0 + k as f32 * 46.0;
            let cur = k as u8 == page;
            // Express picks the components itself: that step counts as done once it is past
            let done = (k as u8) < page;
            if cur {
                ui.shape([0.0, y, 4.0, y + 38.0], 0.0, argb(ACCENT, 255));
                ui.shape([4.0, y, SIDE_W, y + 38.0], 0.0, argb(rgb(34, 34, 34), 255));
            }
            let c = [22.0, y + 8.0, 44.0, y + 30.0];
            if done {
                ui.round(c, 11.0, ACCENT, ACCENT);
                ui.text_in(
                    "\u{E73E}",
                    c,
                    10.0,
                    700,
                    ON_ACCENT,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    icons,
                );
            } else {
                let line = if cur { ACCENT } else { rgb(80, 80, 80) };
                ui.round(c, 11.0, SIDE, line);
                ui.text(
                    (k + 1).to_string(),
                    c,
                    11.0,
                    600,
                    if cur { TEXT } else { DIM },
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
            let fg = if cur {
                TEXT
            } else if done {
                lerp(TEXT, DIM, 0.3)
            } else {
                DIM
            };
            ui.text(
                label,
                [56.0, y, SIDE_W - 8.0, y + 38.0],
                13.5,
                if cur { 600 } else { 400 },
                fg,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        if let Some(v) = update::NEWER.lock().unwrap().clone() {
            let t = tr_fmt("New version {0} ›", &[("0", &(v).to_string())]);
            ui.text(
                &t,
                update_box(w),
                12.0,
                600,
                if hot(ID_UPDATE) { TEXT } else { ACCENT },
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        ui.text(
            update::current(),
            [20.0, WIN_H - 48.0, SIDE_W - 12.0, WIN_H - 24.0],
            12.0,
            400,
            lerp(DIM, SIDE, 0.25),
            DT_LEFT | DT_SINGLELINE | DT_VCENTER,
        );
        ui.shape([SIDE_W, FOOT_Y, w, FOOT_Y + hair], 0.0, argb(BORDER, 255));

        let n = PLUGINS.len();
        let n_inst = rows().filter(|&i| INSTALLED[i].load(Relaxed)).count();
        match page {
            0 => {
                let sub = if n_inst == 0 {
                    tr("Choose how to install WinRust.").to_string()
                } else {
                    tr_fmt(
                        "{0} components installed. Choose what to do.",
                        &[("0", &(n_inst).to_string())],
                    )
                };
                title(&ui, tr("Installation options"), &sub);
                // the system check
                let admin = winrust_common::proc::elevated();
                let checks = [
                    (
                        admin,
                        if admin {
                            tr("Running as administrator")
                        } else {
                            tr("Not an administrator: run the installer as administrator")
                        },
                    ),
                    (
                        true,
                        tr("A restore point is made if System Protection is on"),
                    ),
                ];
                for (k, (ok, text)) in checks.iter().enumerate() {
                    let y = 156.0 + k as f32 * 22.0;
                    ui.text_in(
                        if *ok { "\u{E73E}" } else { "\u{E711}" },
                        [X0, y, X0 + 16.0, y + 20.0],
                        11.0,
                        700,
                        if *ok { ACCENT } else { BAD },
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                        icons,
                    );
                    ui.text(
                        text,
                        [X0 + 22.0, y, X1, y + 20.0],
                        12.5,
                        400,
                        DIM,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                    );
                }
                let adds = express_adds();
                let express_text = if adds.is_empty() {
                    tr("Everything recommended is already there: the installed components are updated from this version, settings are kept.").to_string()
                } else {
                    tr_fmt(
                        "Installs {0}. Explorer and the Windows clean-up are left alone, nothing is removed.",
                        &[("0", &(names(&adds)).to_string())],
                    )
                };
                let cards = [
                (tr("Express (recommended)"), express_text),
                (
                    tr("Custom (advanced)"),
                    tr("Pick the components yourself, including the Explorer replacement, the Windows clean-up and removing what is installed.").to_string(),
                ),
                (
                    tr("Safe Mode"),
                    if ready().any(|i| INSTALLED[i].load(Relaxed) && matches!(PLUGINS[i].name, "rust-search" | "rtaskmgr-win32" | RUST_EXPLORER)) {
                        tr("Settings, WinRust Disk and Photo Viewer only. Existing replacements stay installed.").to_string()
                    } else {
                        tr("Settings, WinRust Disk and Photo Viewer. Keeps Windows Search, Task Manager and Explorer.").to_string()
                    },
                ),
            ];
                for (k, (&id, (head, text))) in MODE_CARDS.iter().zip(&cards).enumerate() {
                    let b = card_box(k);
                    let sel = mode == id;
                    let h = hot(id);
                    ui.round(
                        b,
                        3.0,
                        if sel {
                            lerp(BG, ACCENT, 0.07)
                        } else if h {
                            rgb(44, 44, 44)
                        } else {
                            PANEL
                        },
                        if sel { ACCENT } else { BORDER },
                    );
                    radio(&ui, b[0] + 24.0, b[1] + 26.0, sel);
                    ui.text(
                        head,
                        [b[0] + 46.0, b[1] + 14.0, b[2] - 16.0, b[1] + 38.0],
                        15.0,
                        600,
                        TEXT,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                    );
                    ui.text(
                        text,
                        [b[0] + 46.0, b[1] + 40.0, b[2] - 16.0, b[3] - 8.0],
                        12.5,
                        400,
                        DIM,
                        DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
                    );
                }
                note(&ui, "");
                if n_inst == 0 {
                    ui.text(
                        tr("Try for 15 minutes without installing"),
                        try_box(),
                        13.0,
                        600,
                        if hot(ID_TRY) { TEXT } else { ACCENT },
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                    );
                }
                if n_inst > 0 {
                    let rb = rollback_box(w);
                    ui.text(
                        tr("Remove WinRust"),
                        rb,
                        13.0,
                        400,
                        if hot(ID_ROLLBACK) {
                            lerp(BAD, TEXT, 0.3)
                        } else {
                            BAD
                        },
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                    );
                }
                let update = if mode == ID_SAFE {
                    safe_steps().1
                } else {
                    adds.is_empty() && n_inst > 0
                };
                let label = if mode == ID_CUSTOM {
                    tr("Next")
                } else if update {
                    tr("Update")
                } else {
                    tr("Install")
                };
                button(&ui, primary_box(), label, 0, hot(ID_MAIN));
            }
            1 => {
                title(
                    &ui,
                    tr("Custom installation"),
                    tr(
                        "Tick what should be installed. Unticking an installed component removes it.",
                    ),
                );
                ui.text(
                    tr("Components"),
                    [X0, LIST_TOP - 28.0, X1, LIST_TOP - 6.0],
                    12.0,
                    700,
                    DIM,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                );
                let all_on = chosen().filter(|&i| PLUGINS[i].bulk).count() == N_READY;
                ui.text(
                    if all_on {
                        tr("Select none")
                    } else {
                        tr("Select all")
                    },
                    all_box(w),
                    12.5,
                    600,
                    if hot(ID_ALL) { TEXT } else { ACCENT },
                    DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                );
                if N_EXTRA > 0 {
                    ui.text(
                        tr("Extras"),
                        [X0, EXTRA_SEC_Y, X1, EXTRA_SEC_Y + 22.0],
                        12.0,
                        700,
                        DIM,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                    );
                    ui.text(
                        tr("Only when you choose"),
                        [X0, EXTRA_SEC_Y, X1, EXTRA_SEC_Y + 22.0],
                        12.0,
                        400,
                        lerp(DIM, BG, 0.3),
                        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                    );
                }
                let (to_rm, to_add) = diff();
                let gear = gear_box(w);
                for (k, i) in rows().enumerate() {
                    let p = &PLUGINS[i];
                    let r = row_box(k, w);
                    let mid = (r[1] + r[3]) / 2.0;
                    if hot(ID_CHECK + i) {
                        ui.shape(r, 0.0, argb(rgb(44, 44, 44), 255));
                    }
                    ui.shape(
                        [r[0], r[3] - hair, r[2], r[3]],
                        0.0,
                        argb(rgb(48, 48, 48), 255),
                    );
                    check(
                        &ui,
                        [X0 + 8.0, mid - 9.0, X0 + 26.0, mid + 9.0],
                        SELECTED[i].load(Relaxed),
                        locked(i),
                    );
                    ui.text_in(
                        p.glyph,
                        [X0 + 32.0, mid - 10.0, X0 + 50.0, mid + 10.0],
                        14.0,
                        400,
                        tile_color(p.name),
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        icons,
                    );
                    ui.text(
                        p.name,
                        [NAME_X, r[1], DESC_X - 34.0, r[3]],
                        13.5,
                        600,
                        TEXT,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                    );
                    if let Some((_, gb)) = gear.filter(|&(gi, _)| gi == i) {
                        ui.text_in(
                            "\u{E713}",
                            gb,
                            14.0,
                            400,
                            if hot(ID_GEAR) { TEXT } else { DIM },
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            icons,
                        );
                    }
                    let installed = INSTALLED[i].load(Relaxed);
                    let status = if to_rm.contains(&i) {
                        Some((tr("Will be removed"), BAD))
                    } else if to_add.contains(&i) {
                        Some((tr("Will be installed"), ACCENT))
                    } else if installed {
                        Some((
                            if p.bulk {
                                tr("Installed")
                            } else {
                                tr("Applied")
                            },
                            DIM,
                        ))
                    } else {
                        None
                    };
                    let mut right = r[2] - 8.0;
                    if let Some((st, c)) = status {
                        let sw = ui.width(&st, 12.0, 400);
                        ui.text(
                            st,
                            [right - sw - 2.0, r[1], right, r[3]],
                            12.0,
                            400,
                            c,
                            DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                        );
                        right -= sw + 14.0;
                    }
                    let desc = p.desc.get();
                    let short = desc
                        .split(". ")
                        .next()
                        .unwrap_or(desc)
                        .trim_end_matches('.');
                    ui.text(
                        short,
                        [DESC_X, r[1], right, r[3]],
                        12.0,
                        400,
                        DIM,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                    );
                }
                // the hovered component's full description, else the status line
                match hover.filter(|&h| h >= ID_CHECK).map(|h| h - ID_CHECK) {
                    Some(i) => ui.text(
                        PLUGINS[i].desc.get(),
                        [X0, NOTE_Y, X1, FOOT_Y - 8.0],
                        12.0,
                        400,
                        DIM,
                        DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
                    ),
                    None => note(&ui, tr("Point at a component to read what it changes.")),
                }
                button(&ui, back_box(), tr("Back"), 1, hot(ID_BACK));
                let (label, kind) = match (to_rm.len(), to_add.len()) {
                    (0, 0) if n_inst == 0 => (tr("Nothing selected").to_string(), 3),
                    (0, 0) => (tr("Update").to_string(), 0),
                    (0, a) => (tr_fmt("Install ({a})", &[("a", &(a).to_string())]), 0),
                    (r, 0) => (tr_fmt("Remove ({r})", &[("r", &(r).to_string())]), 2),
                    (r, a) => (
                        tr_fmt(
                            "Apply +{a} −{r}",
                            &[("a", &(a).to_string()), ("r", &(r).to_string())],
                        ),
                        0,
                    ),
                };
                button(&ui, primary_box(), &label, kind, hot(ID_MAIN) && kind != 3);
            }
            2 => {
                let all = self.removing_all;
                title(
                    &ui,
                    if all {
                        tr("Removing WinRust")
                    } else {
                        tr("Installing WinRust")
                    },
                    tr(
                        "Keep the window open until it finishes. The screen may flicker while Windows parts are swapped.",
                    ),
                );
                let steps = STEPS.lock().unwrap().clone();
                let job = JOB.load(Relaxed);
                let pos = steps.iter().position(|&(i, _)| i == job);
                let total = steps.len().max(1);
                let bar = [X0, 186.0, X1, 194.0];
                ui.round(bar, 1.0, rgb(58, 58, 58), rgb(58, 58, 58));
                let (now_text, frac) = if all || pos.is_none() {
                    // no steps to count: a segment sweeps along the track
                    let t = (std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis())
                        % 1400) as f32
                        / 1400.0;
                    let (a, b) = ((-0.3 + 1.3 * t).max(0.0), (1.3 * t).min(1.0));
                    let bw = bar[2] - bar[0];
                    ui.round(
                        [bar[0] + bw * a, bar[1], bar[0] + bw * b, bar[3]],
                        1.0,
                        ACCENT,
                        ACCENT,
                    );
                    (
                        if all {
                            tr("Bringing the stock Windows parts back…").to_string()
                        } else {
                            tr("Preparing and making a restore point…").to_string()
                        },
                        None,
                    )
                } else {
                    let q = pos.unwrap_or(0);
                    let f = (q as f32 + 0.5) / total as f32;
                    ui.round(
                        [bar[0], bar[1], bar[0] + (bar[2] - bar[0]) * f, bar[3]],
                        1.0,
                        ACCENT,
                        ACCENT,
                    );
                    let (i, install) = steps[q];
                    let verb = if install {
                        tr("Installing")
                    } else {
                        tr("Removing")
                    };
                    (
                        format!("{verb}: {}  ({} / {total})", PLUGINS[i].name, q + 1),
                        Some(f),
                    )
                };
                ui.text(
                    &now_text,
                    [X0, 160.0, X1 - 60.0, 182.0],
                    13.0,
                    400,
                    TEXT,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                if let Some(f) = frac {
                    ui.text(
                        format!("{}%", (f * 100.0) as u32),
                        [X1 - 60.0, 160.0, X1, 182.0],
                        13.0,
                        600,
                        ACCENT,
                        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                    );
                }
                for (k, &(i, install)) in steps.iter().enumerate() {
                    let y = 216.0 + k as f32 * 30.0;
                    let (glyph, gc, word) = match pos {
                        Some(q) if k < q => (
                            "\u{E73E}",
                            ACCENT,
                            if install { tr("Done") } else { tr("Removed") },
                        ),
                        Some(q) if k == q => (
                            "\u{E768}",
                            ACCENT,
                            if install {
                                tr("Installing…")
                            } else {
                                tr("Removing…")
                            },
                        ),
                        _ => ("\u{E915}", rgb(90, 90, 90), tr("Queued")),
                    };
                    ui.text_in(
                        glyph,
                        [X0, y, X0 + 18.0, y + 24.0],
                        11.0,
                        700,
                        gc,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                        icons,
                    );
                    ui.text(
                        PLUGINS[i].name,
                        [X0 + 26.0, y, X0 + 260.0, y + 24.0],
                        13.0,
                        400,
                        TEXT,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                    );
                    ui.text(
                        word,
                        [X0 + 260.0, y, X1, y + 24.0],
                        12.5,
                        400,
                        DIM,
                        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                    );
                }
                let _ = n;
            }
            _ => {
                let (msg, ok) = MSG.lock().unwrap().clone();
                let all = self.removing_all;
                let results = RESULTS.lock().unwrap().clone();
                let c = [X0, 92.0, X0 + 44.0, 136.0];
                let col = if ok { ACCENT } else { BAD };
                ui.round(c, 22.0, col, col);
                ui.text_in(
                    if ok { "\u{E73E}" } else { "\u{E711}" },
                    c,
                    18.0,
                    700,
                    ON_ACCENT,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    icons,
                );
                let head = match (ok, all) {
                    (true, true) => tr("WinRust has been removed"),
                    (true, false) => tr("WinRust setup has finished"),
                    (false, _) => tr("Finished, but not everything worked"),
                };
                ui.text(
                    head,
                    [c[2] + 16.0, 92.0, X1, 118.0],
                    21.0,
                    600,
                    TEXT,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                let sub = if !ok {
                    tr(
                        "The error is shown below. The rest is installed; go back to the options to try again.",
                    )
                } else if all {
                    tr("Windows Search, the stock Task Manager, the taskbar and Explorer are back.")
                } else {
                    tr("The components are already running. No restart is needed.")
                };
                ui.text(
                    sub,
                    [c[2] + 16.0, 118.0, X1, 138.0],
                    12.5,
                    400,
                    DIM,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                if !results.is_empty() {
                    ui.text(
                        tr("Component"),
                        [X0, 166.0, X0 + 260.0, 188.0],
                        12.0,
                        700,
                        DIM,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                    );
                    ui.text(
                        tr("Status"),
                        [X0 + 260.0, 166.0, X1, 188.0],
                        12.0,
                        700,
                        DIM,
                        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                    );
                    ui.shape([X0, 190.0, X1, 190.0 + hair], 0.0, argb(BORDER, 255));
                }
                for (k, (i, install, err)) in results.iter().enumerate() {
                    let y = 196.0 + k as f32 * 28.0;
                    if y + 26.0 > NOTE_Y {
                        break;
                    }
                    ui.text(
                        PLUGINS[*i].name,
                        [X0, y, X0 + 260.0, y + 26.0],
                        13.0,
                        400,
                        TEXT,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                    );
                    let (word, c) = match err {
                        Some(_) => (tr("Failed"), BAD),
                        None if *install => (tr("Installed"), ACCENT),
                        None => (tr("Removed"), DIM),
                    };
                    ui.text(
                        word,
                        [X0 + 260.0, y, X1, y + 26.0],
                        13.0,
                        600,
                        c,
                        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
                    );
                }
                ui.text(
                    &msg,
                    [X0, NOTE_Y, X1, FOOT_Y - 8.0],
                    12.0,
                    400,
                    if ok { DIM } else { BAD },
                    DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
                );
                button(&ui, back_box(), tr("Options"), 1, hot(ID_BACK));
                button(&ui, primary_box(), tr("Close"), 0, hot(ID_MAIN));
            }
        }

        // confirmation dialog over the dimmed window
        let dialog = self
            .dialog
            .as_ref()
            .map(|d| (d.title.clone(), d.text.clone(), d.ok.clone(), d.danger));
        if let Some((title, text, ok_label, danger)) = dialog {
            ui.shape([0.0, 0.0, w, WIN_H + 1.0], 0.0, argb(0, 160));
            let (d, cancel, okb) = dialog_boxes(w);
            ui.round(d, 4.0, PANEL, BORDER);
            ui.shape(
                [d[0], d[1], d[2], d[1] + 3.0],
                0.0,
                argb(if danger { BAD } else { ACCENT }, 255),
            );
            ui.text(
                &title,
                [d[0] + 24.0, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0],
                16.0,
                600,
                TEXT,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            ui.text(
                &text,
                [d[0] + 24.0, d[1] + 60.0, d[2] - 24.0, cancel[1] - 14.0],
                12.5,
                400,
                DIM,
                DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
            );
            button(&ui, cancel, tr("Cancel"), 1, hot(ID_CANCEL));
            button(&ui, okb, &ok_label, if danger { 2 } else { 0 }, hot(ID_OK));
        }

        // settings panel of a plugin (topbar: OneDrive switch, which shell)
        if let Some(i) = self.settings {
            ui.shape([0.0, 0.0, w, WIN_H + 1.0], 0.0, argb(0, 160));
            let (d, _, closeb) = dialog_boxes(w);
            ui.round(d, 4.0, PANEL, BORDER);
            ui.shape([d[0], d[1], d[2], d[1] + 3.0], 0.0, argb(ACCENT, 255));
            ui.text(
                tr_fmt("{0} settings", &[("0", (PLUGINS[i].name))]),
                [d[0] + 24.0, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0],
                16.0,
                600,
                TEXT,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            let group = [d[0] + 24.0, d[1] + 72.0, d[2] - 24.0, d[1] + 72.0 + 128.0];
            let inner = rgb(56, 56, 56);
            ui.round(group, 3.0, inner, inner);
            ui.shape(
                [
                    group[0] + 16.0,
                    group[1] + 64.0,
                    group[2],
                    group[1] + 64.0 + hair,
                ],
                0.0,
                argb(rgb(72, 72, 74), 255),
            );
            let rows = [
                (
                    tr("Hide the OneDrive icon"),
                    tr("Sync keeps working"),
                    od_hidden(),
                    switch_box(w),
                ),
                (
                    tr("Replace Explorer"),
                    tr("rust-explorer becomes the shell"),
                    explorer_idx().is_some_and(|e| SELECTED[e].load(Relaxed)),
                    shell_switch_box(w),
                ),
            ];
            for (k, (name, note, on, sw)) in rows.into_iter().enumerate() {
                let t = group[1] + k as f32 * 64.0;
                ui.text(
                    name,
                    [group[0] + 16.0, t + 12.0, sw[0] - 12.0, t + 32.0],
                    14.0,
                    500,
                    TEXT,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER,
                );
                ui.text(
                    note,
                    [group[0] + 16.0, t + 32.0, sw[0] - 12.0, t + 52.0],
                    12.0,
                    400,
                    DIM,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                switch(&ui, sw, on, false);
            }
            button(&ui, closeb, tr("Done"), 0, hot(ID_CANCEL));
        }

        mem.commit();
    }
}

// ---------- window ----------

/// What a confirmed dialog runs.
#[derive(Clone, Copy)]
pub(crate) enum Act {
    InstallAll,
    Rollback,
}
pub(crate) struct Dialog {
    title: String,
    text: String,
    ok: String,
    danger: bool,
    act: Act,
}

/// Clickable thing under the cursor (ID_*). While a panel is up only its buttons count; while a job runs nothing does.
impl InstallerUi {
    pub(crate) fn hit(&self, hwnd: HWND, x: i32, y: i32) -> Option<usize> {
        let s = scale();
        let w = client_rect(hwnd).right as f32 / s;
        let inside = |b: Box4| {
            x >= (b[0] * s) as i32
                && x <= (b[2] * s) as i32
                && y >= (b[1] * s) as i32
                && y <= (b[3] * s) as i32
        };
        if self.settings.is_some() {
            let (_, _, closeb) = dialog_boxes(w);
            return if inside(switch_box(w)) {
                Some(ID_SWITCH)
            } else if inside(shell_switch_box(w)) {
                Some(ID_SHELL)
            } else if inside(closeb) {
                Some(ID_CANCEL)
            } else {
                None
            };
        }
        if self.dialog.is_some() {
            let (_, cancel, ok) = dialog_boxes(w);
            return if inside(ok) {
                Some(ID_OK)
            } else if inside(cancel) {
                Some(ID_CANCEL)
            } else {
                None
            };
        }
        if BUSY.load(Relaxed) {
            return None;
        }
        if inside(lang_box(w)) {
            return Some(ID_LANG);
        }
        if update::NEWER.lock().unwrap().is_some() && inside(update_box(w)) {
            return Some(ID_UPDATE);
        }
        let n_inst = rows().any(|i| INSTALLED[i].load(Relaxed));
        match self.page {
            0 => {
                for (k, &id) in MODE_CARDS.iter().enumerate() {
                    if inside(card_box(k)) {
                        return Some(id);
                    }
                }
                if n_inst && inside(rollback_box(w)) {
                    return Some(ID_ROLLBACK);
                }
                if !n_inst && inside(try_box()) {
                    return Some(ID_TRY);
                }
                inside(primary_box()).then_some(ID_MAIN)
            }
            1 => {
                if gear_box(w).is_some_and(|(_, b)| inside(b)) {
                    return Some(ID_GEAR);
                }
                if inside(all_box(w)) {
                    return Some(ID_ALL);
                }
                if let Some(i) = rows()
                    .enumerate()
                    .find_map(|(k, i)| inside(row_box(k, w)).then_some(i))
                {
                    return Some(ID_CHECK + i);
                }
                if inside(back_box()) {
                    return Some(ID_BACK);
                }
                (inside(primary_box()) && !(diff() == (vec![], vec![]) && !n_inst))
                    .then_some(ID_MAIN)
            }
            3 => {
                if inside(back_box()) {
                    return Some(ID_BACK);
                }
                inside(primary_box()).then_some(ID_MAIN)
            }
            _ => None,
        }
    }
}

/// Runs `job` off the UI thread; its Ok/Err text becomes the status line and the done page follows. `which` = plugin
/// index, n = rollback.
impl InstallerUi {
    pub(crate) fn start(
        &mut self,
        hwnd: HWND,
        which: usize,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        arm_progress_channel();
        JOB.store(which, Relaxed);
        BUSY.store(true, Relaxed);
        self.removing_all = which == PLUGINS.len();
        RESULTS.lock().unwrap().clear();
        MSG.lock().unwrap().0.clear();
        self.hover = None;
        self.page = 2;
        unsafe {
            SetTimer(hwnd, 1, 40, None); // the progress page animates while it waits
            InvalidateRect(hwnd, null(), 0);
        }
        let h = hwnd as isize;
        thread::spawn(move || {
            *MSG.lock().unwrap() = match job() {
                Ok(m) => (m, true),
                Err(e) => (tr_fmt("Error: {e}", &[("e", &(e).to_string())]), false),
            };
            refresh();
            BUSY.store(false, Relaxed);
            unsafe {
                if let Ok(tx) = PROG_TX.lock()
                    && let Some(tx) = tx.as_ref()
                {
                    let _ = tx.send(Prog::Done);
                }
                PostMessageW(h as HWND, WM_DONE, 0, 0)
            };
        });
    }
}

/// The job ended (WM_DONE): the done page.
impl InstallerUi {
    pub(crate) fn finished(&mut self, hwnd: HWND) {
        unsafe {
            KillTimer(hwnd, 1);
        }
        self.page = 3;
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

/// The button's job: removes what was unticked, installs what was ticked, nothing else. With no change it updates the
/// installed components from this installer (not the extras: purge would run again). A failed step does not stop the
/// others; the failures are listed at the end. `h` = window to repaint between steps.
pub(crate) fn apply(h: isize) -> Result<String, String> {
    let (rm, add) = diff();
    let update = rm.is_empty() && add.is_empty();
    let steps: Vec<(usize, bool)> = if update {
        ready()
            .filter(|&i| INSTALLED[i].load(Relaxed))
            .map(|i| (i, true))
            .collect()
    } else {
        // removals in reverse install order: rust-explorer before topbar, else rs-shell restarts the bar or starts an Explorer that never becomes the shell (#324)
        rm.iter()
            .rev()
            .map(|&i| (i, false))
            .chain(add.iter().map(|&i| (i, true)))
            .collect()
    };
    apply_steps(h, steps, update)
}

fn apply_steps(h: isize, steps: Vec<(usize, bool)>, update: bool) -> Result<String, String> {
    *STEPS.lock().unwrap() = steps.clone();
    let (mut added, mut removed, mut failed, mut warned) =
        (Vec::new(), Vec::new(), Vec::new(), false);
    for (i, install) in steps {
        JOB.store(i, Relaxed);
        unsafe { InvalidateRect(h as HWND, null(), 0) };
        let r = if install {
            install_plugin(i)
        } else {
            uninstall_plugin(i)
        };
        match r {
            Ok(_) => {
                warned |= !WARN.lock().unwrap().is_empty(); // each step clears the list first
                if install {
                    added.push(PLUGINS[i].name)
                } else {
                    removed.push(PLUGINS[i].name)
                }
                RESULTS.lock().unwrap().push((i, install, None));
                progress_step(h);
            }
            Err(e) => {
                failed.push(format!("{}: {e}", PLUGINS[i].name));
                RESULTS.lock().unwrap().push((i, install, Some(e)));
                progress_step(h);
            }
        }
        refresh();
    }
    STEPS.lock().unwrap().clear();
    let mut done = vec![];
    if !added.is_empty() {
        done.push(format!(
            "{} {}",
            if update {
                tr("Updated:")
            } else {
                tr("Installed:")
            },
            added.join(", ")
        ));
    }
    if !removed.is_empty() {
        done.push(format!("{} {}", tr("Removed:"), removed.join(", ")));
    }
    let done = done.join(". ");
    if !failed.is_empty() {
        return Err(format!(
            "{}.{}",
            failed.join("; "),
            if done.is_empty() {
                String::new()
            } else {
                format!(" {done}.")
            }
        ));
    }
    let note = if warned {
        tr(" There are warnings (see %ProgramData%\\plugin-launcher\\install.log).")
    } else {
        String::new()
    };
    Ok(format!("{done}.{note}"))
}

/// A purge that has run stays on: unticking it would only delete purge.exe, the apps do not come back.
fn locked(i: usize) -> bool {
    PLUGINS[i].name == "purge" && INSTALLED[i].load(Relaxed)
}

impl InstallerUi {
    pub(crate) fn ask(&mut self, hwnd: HWND, d: Dialog) {
        self.dialog = Some(d);
        self.hover = None;
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

impl InstallerUi {
    pub(crate) fn close_dialog(&mut self, hwnd: HWND, run: bool) {
        let Some(d) = self.dialog.take() else { return };
        self.hover = None;
        unsafe { InvalidateRect(hwnd, null(), 0) };
        if !run {
            return;
        }
        match d.act {
            Act::Rollback => self.start(hwnd, PLUGINS.len(), rollback),
            Act::InstallAll => {
                let h = hwnd as isize;
                self.start(hwnd, STARTING, move || apply(h))
            }
        }
    }
}

impl InstallerUi {
    pub(crate) fn click(&mut self, hwnd: HWND, id: usize) {
        if self.settings.is_some() {
            if id == ID_SWITCH {
                if let Err(e) = set_od_hidden(!od_hidden()) {
                    *MSG.lock().unwrap() =
                        (tr_fmt("Error: {e}", &[("e", &(e).to_string())]), false);
                }
            } else if id == ID_SHELL {
                if let Some(e) = explorer_idx() {
                    let on = !SELECTED[e].fetch_xor(true, Relaxed);
                    if let Some((other, v)) = linked(PLUGINS[e].name, on) {
                        PLUGINS
                            .iter()
                            .position(|p| p.name == other)
                            .inspect(|&o| SELECTED[o].store(v, Relaxed));
                    }
                }
            } else if id == ID_CANCEL {
                self.settings = None;
            }
            self.hover = None;
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return;
        }
        if id == ID_OK || id == ID_CANCEL {
            return self.close_dialog(hwnd, id == ID_OK);
        }
        if BUSY.load(Relaxed) {
            return;
        }
        let repaint = || unsafe { InvalidateRect(hwnd, null(), 0) };
        match (self.page, id) {
        (_, ID_LANG) => {
            open_lang_list(hwnd);
            self.hover = None;
            repaint();
        }
        (_, ID_UPDATE) => {
            let _ = Command::new("explorer.exe").arg(format!("{}/latest", update::BASE)).spawn();
        }
        (0, ID_EXPRESS | ID_CUSTOM | ID_SAFE) => {
            self.mode = id;
            repaint();
        }
        (0, ID_MAIN) if self.mode == ID_CUSTOM => {
            MSG.lock().unwrap().0.clear();
            self.page = 1;
            self.hover = None;
            repaint();
        }
        (0, ID_MAIN) if self.mode == ID_SAFE => {
            let (indices, update) = safe_steps();
            let steps = indices.into_iter().map(|i| (i, true)).collect();
            let h = hwnd as isize;
            self.start(hwnd, STARTING, move || apply_steps(h, steps, update));
        }
        (0, ID_MAIN) => {
            // Express: the recommended set on top of what is there, no questions (nothing is removed or replaced beyond
            // the components' own job); with everything there already it is an update
            for i in rows() {
                SELECTED[i].store(express_pick(PLUGINS[i].name, PLUGINS[i].bulk, INSTALLED[i].load(Relaxed)), Relaxed);
            }
            let h = hwnd as isize;
            self.start(hwnd, STARTING, move || apply(h));
        }
        (0, ID_TRY) => {
            // its own process: the trial outlives this window and always puts the taskbar back
            match env::current_exe().and_then(|e| Command::new(e).arg("try").spawn()) {
                Ok(_) => {
                    unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
                }
                Err(e) => *MSG.lock().unwrap() = (tr_fmt("Error: {e}", &[("e", &(e).to_string())]), false),
            }
            repaint();
        }
        (0, ID_ROLLBACK) => self.ask(hwnd, Dialog {
            title: tr("Remove WinRust?"),
            text: tr("All components will be removed. Windows Search, the stock Task Manager, the taskbar and regular Explorer come back."),
            ok: tr("Remove all"),
            danger: true,
            act: Act::Rollback,
        }),
        (1, ID_BACK) => {
            self.page = 0;
            self.hover = None;
            repaint();
        }
        (1, ID_GEAR) => {
            self.settings = PLUGINS.iter().position(|p| p.settings);
            self.hover = None;
            repaint();
        }
        (1, ID_ALL) => {
            let on = chosen().filter(|&i| PLUGINS[i].bulk).count() < N_READY;
            ready().for_each(|i| SELECTED[i].store(on, Relaxed));
            repaint();
        }
        (1, i) if i >= ID_CHECK => {
            let i = i - ID_CHECK;
            if !locked(i) {
                let on = !SELECTED[i].fetch_xor(true, Relaxed);
                if let Some((other, v)) = linked(PLUGINS[i].name, on) {
                    PLUGINS.iter().position(|p| p.name == other).inspect(|&o| SELECTED[o].store(v, Relaxed));
                }
            }
            repaint();
        }
        (1, ID_MAIN) if diff() == (vec![], vec![]) => self.ask(hwnd, Dialog {
            title: tr("Update WinRust?"),
            text: tr("The installed components will be reinstalled from this version of the installer. Settings are kept."),
            ok: tr("Update"),
            danger: false,
            act: Act::InstallAll,
        }),
        (1, ID_MAIN) => {
            let (rm, add) = diff();
            let mut text = String::new();
            if !add.is_empty() {
                text.push_str(&tr_fmt("To be installed: {0}.", &[("0", &(names(&add)).to_string())]));
            }
            if !rm.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&tr_fmt("To be removed: {0} (the stock Windows parts come back).", &[("0", &(names(&rm)).to_string())]));
            }
            // what the big ones change gets its own warning
            for &i in add.iter().filter(|&&i| PLUGINS[i].name == RUST_EXPLORER || !PLUGINS[i].bulk) {
                text.push_str(&format!("\n\n{}: {}", PLUGINS[i].name, PLUGINS[i].warn.get()));
            }
            if !add.is_empty() {
                text.push_str(&tr("\n\nA restore point is made if System Protection is on."));
            }
            let purge = add.iter().any(|&i| PLUGINS[i].name == "purge");
            let (title, ok, danger) = if purge {
                (tr("Remove apps for good?"), tr("Remove for good"), true)
            } else if add.is_empty() {
                (tr("Remove the selected?"), tr("Remove"), true)
            } else if rm.is_empty() {
                (tr("Install the selected?"), tr("Install"), false)
            } else {
                (tr("Apply the changes?"), tr("Apply"), false)
            };
            self.ask(hwnd, Dialog { title, text, ok, danger, act: Act::InstallAll });
        }
        (3, ID_BACK) => {
            reset_selection();
            MSG.lock().unwrap().0.clear();
            self.page = 0;
            self.hover = None;
            repaint();
        }
        (3, ID_MAIN) => unsafe {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
    }
}

thread_local! { static LANG_OPEN: Cell<Option<HWND>> = const { Cell::new(None) }; } // the open language list
thread_local! { static LANG_PARENT: Cell<Option<HWND>> = const { Cell::new(None) }; } // the window it belongs to
thread_local! { static LANG_HOVER: Cell<usize> = const { Cell::new(usize::MAX) }; }
thread_local! { static LANG_ANIM: Cell<Option<(std::time::Instant, i32, i32)>> = const { Cell::new(None) }; } // opened at, final x, y
const LANG_ANIM_MS: f32 = 160.0;
pub(crate) const WM_LANG_DONE: u32 = WM_APP + 9; // a language was picked in the list: say that a restart is needed
const LANGS: [i18n::Lang; 12] = [
    i18n::Lang::En,
    i18n::Lang::Ru,
    i18n::Lang::Ja,
    i18n::Lang::Pt,
    i18n::Lang::Zh,
    i18n::Lang::Cs,
    i18n::Lang::Es,
    i18n::Lang::De,
    i18n::Lang::Fr,
    i18n::Lang::Tr,
    i18n::Lang::ZhTw,
    i18n::Lang::Ko,
];

fn lang_scale() -> f32 {
    scale()
}

/// The item of the open list under `y` (device px), if any.
fn lang_item_at(y: i32, s: f32) -> Option<usize> {
    let pad = (4.0 * s) as i32;
    let h = (LANG_ITEM_H * s) as i32;
    let i = (y - pad) / h.max(1);
    (y >= pad && (i as usize) < LANGS.len()).then_some(i as usize)
}

/// The floating language panel: layered popup, fades in on a 10 ms timer.
fn paint_lang_list(_h: HWND, dc: HDC) {
    let s = lang_scale();
    let b = lang_box(WIN_W);
    let w = (b[2] * s) as i32;
    let hh = ((LANG_ITEM_H * LANGS.len() as f32 + 8.0) * s) as i32;
    fill_solid(
        dc,
        RectP {
            left: 0,
            top: 0,
            right: w,
            bottom: hh,
        },
        HEAD,
    );
    for (i, l) in LANGS.iter().enumerate() {
        let y0 = ((4.0 + i as f32 * LANG_ITEM_H) * s) as i32;
        let ih = (LANG_ITEM_H * s) as i32;
        let sel = i18n::lang() == *l;
        if LANG_HOVER.get() == i {
            fill_solid(
                dc,
                RectP {
                    left: (6.0 * s) as i32,
                    top: y0,
                    right: w - (6.0 * s) as i32,
                    bottom: y0 + ih,
                },
                rgb(52, 52, 52),
            );
        }
        let f = font_for(winrust_common::style::sans_face(), (13.0 * s) as i32, 400);
        let _g = select_font(dc, f.handle());
        draw_text(
            dc,
            RectP {
                left: (16.0 * s) as i32,
                top: y0,
                right: w - (30.0 * s) as i32,
                bottom: y0 + ih,
            },
            l.name(),
            if sel { ACCENT } else { TEXT },
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        let fi = font_for(winrust_common::style::icon_face(), (9.0 * s) as i32, 400);
        let _gi = select_font(dc, fi.handle());
        draw_text(
            dc,
            RectP {
                left: w - (28.0 * s) as i32,
                top: y0,
                right: w - (12.0 * s) as i32,
                bottom: y0 + ih,
            },
            if sel { "\u{E73E}" } else { "" },
            DIM,
            DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
        );
        if i == 0 {
            frame_solid(
                dc,
                RectP {
                    left: 0,
                    top: y0 + ih,
                    right: w,
                    bottom: y0 + ih + 1,
                },
                rgb(60, 60, 60),
            );
        }
    }
}

/// The list popup as a winrust-ui window: its state lives in `GWLP_USERDATA` like any other.
struct LangList;

impl WindowHandler for LangList {
    fn handle(&mut self, event: WindowEvent<'_>, hwnd: HWND) -> Option<LRESULT> {
        match event {
            WindowEvent::Paint { dc, .. } => {
                paint_lang_list(hwnd, dc);
                Some(0)
            }
            WindowEvent::Mouse { ev, info, .. } => match ev {
                MouseEv::Move => {
                    let i = lang_item_at(info.pos.y, lang_scale()).unwrap_or(usize::MAX);
                    if i != LANG_HOVER.get() {
                        LANG_HOVER.set(i);
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    }
                    winrust_ui::window::track_mouse_leave(hwnd);
                    Some(0)
                }
                MouseEv::LeftUp => {
                    if let Some(i) = lang_item_at(info.pos.y, lang_scale()) {
                        let written = i18n::set_lang(LANGS[i]);
                        winrust_i18n::set_language(LANGS[i].code()); // keep the tr() catalog in step
                        if let Some(parent) = LANG_PARENT.get() {
                            unsafe {
                                PostMessageW(parent as HWND, WM_LANG_DONE, written as usize, 0)
                            };
                        }
                    }
                    unsafe { DestroyWindow(hwnd) };
                    Some(0)
                }
                MouseEv::Leave => {
                    LANG_HOVER.set(usize::MAX);
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    Some(0)
                }
                _ => None,
            },
            WindowEvent::KeyDown { vk, .. } if vk == VK_ESCAPE => {
                unsafe { DestroyWindow(hwnd) };
                Some(0)
            }
            WindowEvent::Other {
                msg: WM_KILLFOCUS, ..
            } => {
                unsafe { DestroyWindow(hwnd) };
                Some(0)
            }
            WindowEvent::Timer { id: 1 } => {
                if let Some((t0, x, y)) = LANG_ANIM.get() {
                    let t = (t0.elapsed().as_secs_f32() * 1000.0 / LANG_ANIM_MS).min(1.0);
                    let e = 1.0 - (1.0 - t).powi(3);
                    unsafe {
                        SetLayeredWindowAttributes(hwnd, 0, (255.0 * e) as u8, LWA_ALPHA);
                        SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            x,
                            y - ((8.0 * lang_scale()) * (1.0 - e)) as i32,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    if t >= 1.0 {
                        unsafe { KillTimer(hwnd, 1) };
                        LANG_ANIM.set(None);
                    }
                }
                Some(0)
            }
            WindowEvent::Destroy => {
                LANG_OPEN.set(None);
                LANG_ANIM.set(None);
                if let Some(p) = LANG_PARENT.get() {
                    unsafe { InvalidateRect(p as HWND, std::ptr::null(), 0) };
                }
                None
            }
            _ => None,
        }
    }
}

/// Opens (or refocuses) the language panel under the header button.
pub(crate) fn open_lang_list(hwnd: HWND) {
    if LANG_OPEN.get().is_some() {
        return;
    }
    let s = lang_scale();
    let b = lang_box(WIN_W);
    let mut pt = POINT {
        x: (b[0] * s) as i32,
        y: (b[3] * s) as i32 + 2,
    };
    unsafe { ClientToScreen(hwnd, &mut pt) };
    let cfg = WindowConfig {
        class: LANG_LIST,
        title: "",
        width: ((b[2] - b[0]) * s) as i32,
        height: ((LANG_ITEM_H * LANGS.len() as f32 + 8.0) * s) as i32,
        x: pt.x,
        y: pt.y,
        ex_style: WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
        style: WS_POPUP,
        main: false,
        dark_titlebar: false,
        caption_color: None,
    };
    if let Ok(list) = create_window(cfg, LangList) {
        LANG_HOVER.set(usize::MAX);
        LANG_PARENT.set(Some(hwnd));
        LANG_OPEN.set(Some(list));
        unsafe {
            SetLayeredWindowAttributes(list, 0, 0, LWA_ALPHA);
            LANG_ANIM.set(Some((std::time::Instant::now(), pt.x, pt.y)));
            SetTimer(list, 1, 10, None);
            ShowWindow(list, SW_SHOW);
            SetForegroundWindow(list);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

/// The status line after a language switch: the other programs follow lang.txt at once. `written` is false
/// when lang.txt could not be written (the installer runs without administrator rights), which is said instead.
pub(crate) fn lang_changed(hwnd: HWND, written: bool) {
    let (text, ok) = if written {
        (tr("Language changed in every WinRust program."), true)
    } else {
        (
            tr(
                "Only this window switched: %ProgramData%\\WinRust\\lang.txt could not be written. Run the installer as administrator to apply the language everywhere.",
            ),
            false,
        )
    };
    *MSG.lock().unwrap() = (text, ok);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

// ---------- async install progress: worker -> mpsc -> WM_APP_PROGRESS -> UI thread ----------
pub(crate) const WM_APP_PROGRESS: u32 = WM_APP + 2;

pub(crate) enum Prog {
    Step,
    Done,
}

pub(crate) static PROG_TX: std::sync::Mutex<Option<std::sync::mpsc::Sender<Prog>>> =
    std::sync::Mutex::new(None);
static PROG_RX: std::sync::Mutex<Option<std::sync::mpsc::Receiver<Prog>>> =
    std::sync::Mutex::new(None);

/// The worker marks a step boundary through the channel and nudges the UI thread with a message.
fn progress_step(h: isize) {
    if let Ok(tx) = PROG_TX.lock()
        && let Some(tx) = tx.as_ref()
    {
        let _ = tx.send(Prog::Step);
    }
    unsafe { PostMessageW(h as HWND, WM_APP_PROGRESS, 0, 0) };
}

/// A fresh channel per job, so stale step events never leak between installs.
fn arm_progress_channel() {
    let (tx, rx) = std::sync::mpsc::channel();
    if let Ok(mut t) = PROG_TX.lock() {
        *t = Some(tx);
    }
    if let Ok(mut r) = PROG_RX.lock() {
        *r = Some(rx);
    }
}

// ---------- window state: lives in `GWLP_USERDATA` via winrust-ui (RefCell-protected) ----------
pub(crate) struct InstallerUi {
    fonts: DpiFontCache,
    list: VirtualList, // O(1) window over the custom page's rows
    page: u8,
    mode: usize,
    removing_all: bool,
    hover: Option<usize>,
    settings: Option<usize>,
    dialog: Option<Dialog>,
    focus: usize,
}

impl InstallerUi {
    pub(crate) fn new() -> InstallerUi {
        InstallerUi {
            fonts: DpiFontCache::new(),
            list: VirtualList::new(rows().count(), ROW_H),
            page: 0,
            mode: ID_EXPRESS,
            removing_all: false,
            hover: None,
            settings: None,
            dialog: None,
            focus: ID_MAIN,
        }
    }

    /// Controls that participate in Tab navigation on the current page.
    fn focus_ids(&self) -> Vec<usize> {
        if self.dialog.is_some() {
            return vec![ID_OK, ID_CANCEL];
        }
        if self.settings.is_some() {
            return vec![ID_SHELL, ID_SWITCH, ID_GEAR];
        }
        match self.page {
            0 => {
                let mut v = vec![ID_LANG];
                v.extend(MODE_CARDS);
                if self.mode == ID_CUSTOM {
                    v.push(ID_BACK);
                }
                v.push(ID_MAIN);
                if self.mode == ID_EXPRESS {
                    v.push(ID_TRY);
                }
                v
            }
            1 => vec![ID_ALL, ID_GEAR, ID_LANG, ID_MAIN, ID_BACK],
            3 => vec![ID_BACK, ID_MAIN],
            _ => vec![],
        }
    }

    fn cycle_focus(&mut self, back: bool) {
        let ids = self.focus_ids();
        if ids.is_empty() {
            return;
        }
        self.focus = match ids.iter().position(|&i| i == self.focus) {
            Some(p) => ids[(p + if back { ids.len() - 1 } else { 1 }) % ids.len()],
            None => ids[0],
        };
    }

    /// `Space`/`Enter` activate the focused control; destructive confirmations stay click-only.
    fn activate_focused(&mut self, hwnd: HWND) {
        let id = self.focus;
        if self
            .dialog
            .as_ref()
            .is_some_and(|d| d.danger && id == ID_OK)
        {
            return;
        }
        if self.focus_ids().contains(&id) {
            self.click(hwnd, id);
        }
    }

    fn mouse(&mut self, hwnd: HWND, ev: MouseEv, info: MouseInfo) -> Option<LRESULT> {
        match ev {
            MouseEv::Move => {
                let h = self.hit(hwnd, info.pos.x, info.pos.y);
                if h != self.hover {
                    self.hover = h;
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                winrust_ui::window::track_mouse_leave(hwnd);
                Some(0)
            }
            MouseEv::LeftUp => {
                if let Some(i) = self.hit(hwnd, info.pos.x, info.pos.y) {
                    self.click(hwnd, i);
                }
                Some(0)
            }
            MouseEv::Wheel { delta } => {
                if self.page == 1 {
                    self.list.on_wheel(delta);
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    Some(0)
                } else {
                    None
                }
            }
            MouseEv::Leave => {
                self.hover = None;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                Some(0)
            }
            _ => None,
        }
    }

    /// `Tab`/`Shift+Tab` walk the page's controls; `Esc` closes panels; `Enter` confirms safe dialogs.
    fn key(&mut self, hwnd: HWND, vk: u16, shift: bool) -> Option<LRESULT> {
        if self.settings.is_some() && vk == VK_ESCAPE {
            self.settings = None;
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            return Some(0);
        }
        if self.dialog.is_some() {
            match vk {
                VK_ESCAPE => {
                    self.close_dialog(hwnd, false);
                    Some(0)
                }
                VK_RETURN if self.dialog.as_ref().is_some_and(|d| !d.danger) => {
                    self.close_dialog(hwnd, true);
                    Some(0)
                }
                VK_TAB => {
                    self.cycle_focus(shift);
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    Some(0)
                }
                _ => None,
            }
        } else {
            match vk {
                VK_TAB => {
                    self.cycle_focus(shift);
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                    Some(0)
                }
                VK_SPACE | VK_RETURN => {
                    self.activate_focused(hwnd);
                    Some(0)
                }
                _ => None,
            }
        }
    }

    fn drain_progress(&mut self) {
        loop {
            let next = PROG_RX
                .lock()
                .ok()
                .and_then(|r| r.as_ref().and_then(|r| r.try_recv().ok()));
            if next.is_none() {
                break;
            }
        }
    }

    fn other(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if msg == WM_ERASEBKGND {
            return Some(1);
        }
        if msg == WM_SETCURSOR && (lp & 0xFFFF) as u32 == HTCLIENT {
            unsafe {
                SetCursor(LoadCursorW(
                    std::ptr::null_mut(),
                    if self.hover.is_some() {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    },
                ));
            }
            return Some(1);
        }
        if msg == WM_APP_PROGRESS {
            self.drain_progress();
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            return Some(0);
        }
        if msg == WM_LANG_DONE {
            lang_changed(hwnd, wp != 0);
            return Some(0);
        }
        if msg == WM_DONE {
            self.finished(hwnd);
            return Some(0);
        }
        if msg == WM_SETTINGCHANGE || msg == WM_THEMECHANGED {
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            return Some(0);
        }
        if msg == WM_CLOSE && BUSY.load(Relaxed) {
            return Some(0); // quitting mid-install would leave the system half-changed
        }
        None
    }
}

impl WindowHandler for InstallerUi {
    fn handle(&mut self, event: WindowEvent<'_>, hwnd: HWND) -> Option<LRESULT> {
        // keep the VirtualList window in sync before any hit-testing or painting
        if self.page == 1 {
            let s = scale();
            self.list.set_count(rows().count());
            self.list.set_viewport(
                PhysicalPx(((NOTE_Y - LIST_TOP) * s).round() as i32),
                DpiScale::new((96.0 * s).round() as u32),
            );
        }
        match event {
            WindowEvent::Paint { dc, .. } => {
                self.paint(hwnd, dc);
                Some(0)
            }
            WindowEvent::Mouse { ev, info, .. } => self.mouse(hwnd, ev, info),
            WindowEvent::KeyDown { vk, shift, .. } => self.key(hwnd, vk, shift),
            WindowEvent::Timer { id: 1 } => {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                Some(0)
            }
            WindowEvent::Other {
                msg,
                wparam,
                lparam,
            } => self.other(hwnd, msg, wparam, lparam),
            WindowEvent::Destroy => {
                if let Some(h) = LANG_OPEN.get() {
                    LANG_OPEN.set(None);
                    unsafe { DestroyWindow(h as HWND) };
                }
                None // winrust-ui posts WM_QUIT for the main window at WM_NCDESTROY
            }
            _ => None,
        }
    }
}

/// The installer GUI: one DPI-aware window driven by winrust-ui's message loop.
/// Blocks until the window is closed; returns the process exit code.
pub(crate) fn run() -> i32 {
    winrust_ui::dpi::init_process_dpi_awareness();
    let s = scale();
    let mut r = RECT {
        left: 0,
        top: 0,
        right: (WIN_W * s) as i32,
        bottom: (WIN_H * s) as i32,
    };
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    unsafe { AdjustWindowRect(&mut r, style, 0) };
    let cfg = WindowConfig {
        class: "WinRust",
        title: "WinRust",
        width: r.right - r.left,
        height: r.bottom - r.top,
        x: CW_USEDEFAULT,
        y: 0,
        ex_style: 0,
        style,
        main: true,
        dark_titlebar: true,
        caption_color: Some(HEAD),
    };
    let hwnd = match create_window(cfg, InstallerUi::new()) {
        Ok(h) => h,
        Err(_) => return 1,
    };
    unsafe { ShowWindow(hwnd, SW_SHOW) };
    // non-blocking update check; the result repaints the "what's new" link on page 1
    thread::spawn(|| {
        update::look_for_update();
        unsafe { InvalidateRect(GetActiveWindow(), std::ptr::null(), 0) };
    });
    run_message_loop()
}
