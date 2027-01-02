//! Win+Shift+S: interactive snipping overlay (Region / Window / Full) with inline annotations
//! (Pen, Box, Arrow, Blur, conditional Undo), resizable floating Pin preview, external Edit, Save, Upload, and Copy.
//! Switched to Video (or opened so by Win+Shift+R) the selection is recorded instead: `rec.rs` takes over from there.
//! Runs on its own thread and message loop so a busy bar cannot stall it.
mod ocr_input; mod ocr_ui; mod ocr_view; mod text;
mod text_tool;
pub(crate) mod toolbar;
mod ui;
pub(crate) mod pin;
mod lens;
mod frame;
mod modes;
pub(crate) mod hint;
mod actions;
mod capture;
mod draw;
mod drag;
mod input;
mod redact;
mod scroll;
mod stitch;
mod ink;
mod menu;
mod paint_view;
mod wnd;

static OVERLAY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const PIN_SELECTION: u32 = WM_APP + 31;

/// Claim the global pin binding at key-down, before the bar can paste stale clipboard data.
pub(crate) unsafe fn route_pin() -> bool {
    if !running() { return false; }
    let hw = OVERLAY.load(Relaxed) as HWND;
    if !hw.is_null() { PostMessageW(hw, PIN_SELECTION, 0, 0); }
    true
}

fn can_pin(selected: bool, video: bool, busy: bool) -> bool {
    selected && !video && !busy
}

pub(crate) use actions::text_notice;
pub(crate) use lens::color_notice;
pub(crate) use capture::run;
use draw::{current_sel_bar, current_top_bar, draw_rrect};
use drag::DragKind;
use self::ui::{Handle, Mode, Rect, RectF, SelAction, SelBarLayout, Stroke, Tool, ToolGroup, TopAction, TopBarLayout};
use super::shotup::Expiry;
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::{DwmFlush, DwmGetWindowAttribute},
        Gdi::*,
        GdiPlus::{
            FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
            GdipDeletePen, GdipDrawLine, GdipDrawPath, GdipFillEllipse, GdipFillPath, GdipFillRectangle, GdipSetPenEndCap, GdipSetPenStartCap, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBrush, GpGraphics,
            GpPath, GpPen, GpSolidFill, LineCapRound, PixelOffsetModeHalf, SmoothingModeAntiAlias, UnitPixel,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::style::{icon_face, on_accent, pal, rgb, ui_face};

/// The file of the last saved region ("": clipboard only), for the bar's notice (taken by `clip_notice`).
pub static DONE: Mutex<Option<String>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub(in crate::clip) const STROKE_COLOR: u32 = rgb(255, 69, 58);
pub(in crate::clip) const ANIM_TIMER: usize = 1;
pub(in crate::clip) const ANIM_TICK_MS: u32 = 8;
pub(in crate::clip) const TOP_ANIM_MS: f32 = 160.0;
pub(in crate::clip) const SEL_ANIM_MS: f32 = 140.0;
pub(in crate::clip) const MODE_ANIM_MS: f32 = 180.0;
pub(in crate::clip) const PRESS_ANIM_MS: f32 = 110.0;

pub(in crate::clip) struct St {
    toolbar: Vec<(SelAction, bool)>,
    pub(in crate::clip) orig: HBITMAP,
    pub(in crate::clip) dim: HBITMAP,
    pub(in crate::clip) dim_sel: HBITMAP,
    pub(in crate::clip) vx: i32,
    pub(in crate::clip) vy: i32,
    pub(in crate::clip) w: i32,
    pub(in crate::clip) h: i32,
    pub(in crate::clip) scale: f32, // of the monitor in use, with f_ui, f_ico and f_dim: `capture::follow_monitor`
    pub(in crate::clip) top_scale: f32, // the top bar's: it stays on the primary monitor
    pub(in crate::clip) top_fonts: [HFONT; 3],
    pub(in crate::clip) mode: Mode,
    pub(in crate::clip) video: bool, // record the selection instead of taking a picture of it
    pub(in crate::clip) mon: Rect,   // the monitor the pointer was on: what Full records (all of them at once would be too much for a video)
    pub(in crate::clip) film: Option<(Rect, isize)>, // record this once the overlay is gone, with this window (0: none) brought forward
    pub(in crate::clip) scroll_hint: Option<&'static str>,
    pub(in crate::clip) sel: Option<Rect>,
    pub(in crate::clip) ocr: Option<ocr_ui::OcrState>,
    pub(in crate::clip) drag: Option<DragKind>,
    pub(in crate::clip) tool: Option<Tool>,
    ink: ink::Ink,
    strokes: Vec<ink::Mark>,
    undone: Vec<ink::Mark>,
    active_stroke: Option<ink::Mark>,
    pub(in crate::clip) windows: Vec<Rect>,
    pub(in crate::clip) handles: Vec<isize>, // of `windows`, in the same order
    pub(in crate::clip) hover_win: Option<Rect>,
    pub(in crate::clip) hover_top: Option<TopAction>,
    pub(in crate::clip) hover_sel: Option<SelAction>,
    pub(in crate::clip) hover_ink: Option<usize>,
    pub(in crate::clip) open_menu: Option<ToolGroup>,
    pub(in crate::clip) hover_menu: Option<Tool>,
    pub(in crate::clip) shape_tool: Tool,
    pub(in crate::clip) privacy_tool: Tool,
    pub(in crate::clip) hover_expiry: Option<Expiry>,
    pub(in crate::clip) upload_menu: bool,
    pub(in crate::clip) top_bar: TopBarLayout,
    pub(in crate::clip) open_at: Instant,
    pub(in crate::clip) sel_bar_at: Option<Instant>,
    pub(in crate::clip) mode_anim: Option<(Mode, Instant)>,
    pub(in crate::clip) video_anim: Option<Instant>, // Photo | Video was switched
    pub(in crate::clip) tool_anim: Option<(Option<Tool>, Instant)>,
    pub(in crate::clip) top_pressed: bool,
    pub(in crate::clip) top_press_anim: Option<(f32, f32, Instant)>,
    pub(in crate::clip) sel_pressed: bool,
    pub(in crate::clip) sel_press_anim: Option<(f32, f32, Instant)>,
    pub(in crate::clip) cursor: *const u16,
    crosshair: HCURSOR,
    pub(in crate::clip) app: String, // foreground program when the overlay opened, for %window
    pub(in crate::clip) f_ui: HFONT,
    pub(in crate::clip) f_ico: HFONT,
    pub(in crate::clip) f_dim: HFONT,
}

thread_local! {
    pub(in crate::clip) static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

/// The dimmed screen is up and a region is being picked.
pub fn running() -> bool {
    BUSY.load(Relaxed)
}

/// `video`: opened to record (Win+Shift+R).
pub fn start(video: bool, key: u32) {
    if running() {
        if !video && key != 0 { modes::request(key); }
        return;
    }
    crate::shared::spawn_one(&BUSY, move || unsafe { capture::run_with_key(video, key) });
}

pub(in crate::clip) fn sound_on() -> bool {
    super::opt(super::Opt::RecNoSound) == 0
}

pub(in crate::clip) fn mic_on() -> bool {
    super::opt(super::Opt::RecMic) != 0
}

pub(in crate::clip) fn to_win_rect(r: Rect) -> RECT {
    RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

pub(in crate::clip) fn argb(c: u32, alpha: u8) -> u32 {
    ((alpha as u32) << 24) | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

pub(in crate::clip) fn top_item_meta(act: TopAction) -> (&'static str, &'static str) {
    match act {
        TopAction::Video(false) => ("\u{E722}", tr!("topbar.photo")),
        TopAction::Video(true) if crate::rec::running() => ("\u{E71A}", crate::rec::stop_text()),
        TopAction::Video(true) => ("\u{E714}", tr!("topbar.video")),
        TopAction::Mode(Mode::Region) => ("\u{E7A8}", tr!("topbar.region")),
        TopAction::Mode(Mode::Window) => ("\u{E737}", tr!("topbar.window")),
        TopAction::Mode(Mode::Full) => ("\u{E740}", tr!("topbar.full")),
        TopAction::Close => ("\u{E8BB}", ""),
    }
}

pub(in crate::clip) fn group_tool(s: &St, group: ToolGroup) -> Tool {
    let pref = match group { ToolGroup::Shapes => s.shape_tool, ToolGroup::Privacy => s.privacy_tool };
    let visible = ui::group_tools(group, &s.toolbar);
    if visible.contains(&pref) { pref } else { visible.first().copied().unwrap_or(pref) }
}

pub(in crate::clip) fn sel_item_meta(act: SelAction) -> (&'static str, &'static str) {
    match act {
        SelAction::Group(ToolGroup::Shapes) => sel_item_meta(SelAction::Tool(Tool::Rect)),
        SelAction::Group(ToolGroup::Privacy) => sel_item_meta(SelAction::Tool(Tool::Blur)),
        SelAction::Tool(Tool::Pen) => ("\u{E76D}", tr!("topbar.pen")),
        SelAction::Tool(Tool::Rect) => ("\u{E739}", tr!("topbar.box")),
        SelAction::Tool(Tool::Ellipse) => ("\u{EA3A}", tr!("topbar.ellipse")),
        SelAction::Tool(Tool::Arrow) => ("\u{E72A}", tr!("topbar.arrow")),
        SelAction::Tool(Tool::Line) => ("\u{E921}", tr!("topbar.line")),
        SelAction::Tool(Tool::Text) => ("\u{E8D2}", tr!("topbar.text")),
        SelAction::Tool(Tool::Blur) => ("\u{E80A}", tr!("topbar.blur")),
        SelAction::Tool(Tool::Redact) => ("\u{E72E}", tr!("topbar.redact")),
        SelAction::Undo => ("\u{E7A7}", ""),
        SelAction::Scroll => ("\u{E74B}", scroll::label()),
        SelAction::Pin => ("\u{E718}", tr!("topbar.pin")),
        SelAction::Edit => ("\u{E790}", tr!("topbar.edit")),
        SelAction::Save => ("\u{E74E}", tr!("topbar.save")),
        SelAction::SaveAs => ("\u{E792}", tr!("topbar.save_as")),
        SelAction::Upload => ("\u{E898}", tr!("topbar.upload")),
        SelAction::Ocr => ("\u{E8FE}", "OCR"),
        SelAction::Copy => ("\u{E8C8}", tr!("topbar.copy")),
        SelAction::Clear => ("\u{E8BB}", ""),
        SelAction::Sound if sound_on() => ("\u{E767}", tr!("topbar.sound_on")),
        SelAction::Sound => ("\u{E74F}", tr!("topbar.sound_off")),
        SelAction::Mic if mic_on() => ("\u{E720}", tr!("topbar.mic_on")),
        SelAction::Mic => ("\u{EC54}", tr!("topbar.mic_off")),
        SelAction::Record => ("\u{E7C8}", tr!("topbar.record")),
    }
}

// Monochrome AND/XOR masks give a solid white stroke and black outline on
// every background, including during capture when the overlay isn't repainted.
unsafe fn crosshair() -> HCURSOR {
    let (w,h) = (GetSystemMetrics(SM_CXCURSOR), GetSystemMetrics(SM_CYCURSOR));
    let stride = ((w+15)/16*2) as usize;
    let mut and = vec![0xffu8; stride*h as usize];
    let mut xor = vec![0u8; and.len()];
    let edge = (w.min(h)/32).max(1);
    for y in 0..h {
        for x in 0..w {
            let (dx,dy) = ((x-w/2).abs(),(y-h/2).abs());
            let (a,b) = (dx.min(dy),dx.max(dy));
            if a > 2*edge-1 || b < 2*edge || b >= w.min(h)/2-1 { continue; }
            let i = y as usize*stride+x as usize/8;
            let bit = 0x80 >> (x%8);
            and[i] &= !bit;
            if a < edge && b > 2*edge && b < w.min(h)/2-2 { xor[i] |= bit; }
        }
    }
    CreateCursor(GetModuleHandleW(null()), w/2,h/2,w,h,and.as_ptr().cast(),xor.as_ptr().cast())
}

unsafe fn set_pointer(id: *const u16) {
    let cross = ST.with_borrow(|s| s.as_ref().map_or(null_mut(), |s| s.crosshair));
    SetCursor(if id == IDC_CROSS && !cross.is_null() { cross } else { LoadCursorW(null_mut(),id) });
}

fn capture_key(key: u16, ctrl: bool, shift: bool, alt: bool, selected: bool) -> Option<SelAction> {
    if alt || !selected { return None; }
    if shift { return (ctrl && key == 0x53).then_some(SelAction::SaveAs); }
    match (ctrl, key) {
        (true, 0x43) | (false, VK_RETURN) => Some(SelAction::Copy),
        (true, 0x53) => Some(SelAction::Save),
        (true, VK_T) => Some(SelAction::Pin),
        (true, 0x5A) => Some(SelAction::Undo),
        _ => None,
    }
}

#[test]
fn capture_shortcuts_require_a_selection_and_exact_modifiers() {
    for (vk, ctrl) in [(0x43, true), (0x53, true), (VK_T, true), (VK_RETURN, false)] {
        assert!(capture_key(vk, ctrl, false, false, false).is_none());
        if vk != 0x53 { assert!(capture_key(vk, ctrl, true, false, true).is_none()); }
        assert!(capture_key(vk, ctrl, false, true, true).is_none());
        assert!(capture_key(vk, ctrl, false, false, true).is_some());
    }
    assert!(capture_key(0x43, false, false, false, true).is_none());
    assert_eq!(capture_key(0x53, true, true, false, true), Some(SelAction::SaveAs));
    assert!(capture_key(0x53, false, true, false, true).is_none());
    assert!(capture_key(0x53, true, true, true, true).is_none());
    assert!(capture_key(0x53, true, true, false, false).is_none());
}
/// The label of an upload expiry choice.
impl St { pub(in crate::clip) fn close_upload(&mut self) { self.upload_menu = false; self.hover_expiry = None; } }

pub(in crate::clip) fn expiry_label(e: Expiry) -> &'static str {
    match e {
        Expiry::H1 => tr!("topbar.k_1_hour"),
        Expiry::H12 => tr!("topbar.k_12_hours"),
        Expiry::H24 => tr!("topbar.k_24_hours"),
        Expiry::H72 => tr!("topbar.k_72_hours"),
    }
}

pub(in crate::clip) fn handle_cursor(h: Handle) -> *const u16 {
    match h {
        Handle::NW | Handle::SE => IDC_SIZENWSE,
        Handle::NE | Handle::SW => IDC_SIZENESW,
        Handle::N | Handle::S => IDC_SIZENS,
        Handle::E | Handle::W => IDC_SIZEWE,
    }
}

#[test]
fn pin_only_accepts_a_finished_photo_selection() {
    assert_eq!(capture_key(VK_T, true, false, false, true), Some(SelAction::Pin));
    assert!(!can_pin(false, false, false));
    assert!(!can_pin(true, true, false));
    assert!(!can_pin(true, false, true));
    assert!(can_pin(true, false, false));
}
