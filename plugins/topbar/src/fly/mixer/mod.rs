//! topbar flyouts: built-in Volume Mixer window (master output + per-app sliders).

mod audio;
mod layout;
mod meta;
mod writer;

pub(in crate::fly) use audio::MixerApp;
pub(in crate::fly) use layout::{
    APPS_CARD_TOP, APPS_LABEL_TOP, MASTER_CARD_H, MASTER_OUT_H, MASTER_TOP,
    app_row_y, app_slide_rect, clamp_scroll, current_metrics, mixer_rects, mixer_size,
    scrollbar_thumb,
};

use super::*;

pub(in crate::fly) struct MixerSnapshot {
    pub master: ((i32, bool), String),
    pub master_turn: u32,
    pub apps: Vec<MixerApp>,
    pub new_icons: Vec<(String, isize)>,
}

impl Drop for MixerSnapshot {
    fn drop(&mut self) {
        for (_, ic) in self.new_icons.drain(..) {
            if ic != 0 {
                unsafe { DestroyIcon(ic as HICON); }
            }
        }
    }
}

thread_local! {
    pub(in crate::fly) static MIXER_APPS: RefCell<Vec<MixerApp>> = const { RefCell::new(Vec::new()) };
    pub(in crate::fly) static MIXER_READY: Cell<bool> = const { Cell::new(false) };
    pub(in crate::fly) static MIXER_BACK: Cell<bool> = const { Cell::new(false) };
    static MIXER_BACK_NEXT: Cell<bool> = const { Cell::new(false) };
    pub(in crate::fly) static MIXER_SCROLL: Cell<i32> = const { Cell::new(0) };
    pub(in crate::fly) static MIXER_DRAG_ID: Cell<Option<u64>> = const { Cell::new(None) };
    static MIXER_READ: RefCell<ReadSlot<MixerSnapshot>> = const { RefCell::new(ReadSlot::new()) };
    static MIXER_ICONS: RefCell<HashMap<String, HICON>> = RefCell::new(HashMap::new());
}

pub(in crate::fly) fn title() -> &'static str {
    t!(
        "Микшер громкости", "Volume mixer",
        ar: "خالط مستوى الصوت", ja: "音量ミキサー", pt: "Mixer de volume", zh: "音量合成器", cs: "Směšovač hlasitosti",
        es: "Mezclador de volumen", de: "Lautstärkemixer", fr: "Mélangeur de volume",
        tr: "Ses düzeyi karıştırıcısı", tw: "音量混音器", ko: "볼륨 믹서", uk: "Мікшер гучності"
    )
}

pub(in crate::fly) fn sound_settings_label() -> &'static str {
    t!(
        "Параметры звука", "Sound settings",
        ar: "إعدادات الصوت", ja: "サウンド設定", pt: "Configurações de som", zh: "声音设置", cs: "Nastavení zvuku",
        es: "Configuración de sonido", de: "Soundeinstellungen", fr: "Paramètres audio",
        tr: "Ses ayarları", tw: "音效設定", ko: "소리 설정", uk: "Параметри звуку"
    )
}

/// Opens the Volume Mixer flyout (`back`: show the back arrow returning to Quick Settings).
pub(in crate::fly) unsafe fn open(back: bool, bar: Option<HWND>) {
    MIXER_BACK_NEXT.set(back);
    toggle_on(Kind::Mixer, bar);
}

/// Initializes mixer state when `Kind::Mixer` opens.
pub(in crate::fly) unsafe fn on_open() {
    MIXER_BACK.set(MIXER_BACK_NEXT.replace(false));
    MIXER_APPS.set(Vec::new());
    MIXER_READY.set(false);
    MIXER_SCROLL.set(0);
    MIXER_DRAG_ID.set(None);
    clear_icons();
    read_volume();
}

/// Releases cached app icons and clears drag/navigation state when the flyout closes.
pub(in crate::fly) unsafe fn on_close() {
    MIXER_DRAG_ID.set(None);
    MIXER_BACK_NEXT.set(false);
    writer::release_cache();
    clear_icons();
}

unsafe fn clear_icons() {
    MIXER_ICONS.with_borrow_mut(|m| {
        for (_, ic) in m.drain() {
            if !ic.is_null() {
                DestroyIcon(ic);
            }
        }
    });
}

/// Cached icon loaded off-thread for an app's executable path (or null when unavailable).
pub(in crate::fly) fn icon_for(exe: &str) -> HICON {
    if exe.is_empty() {
        return null_mut();
    }
    let key = exe.to_lowercase();
    MIXER_ICONS.with_borrow(|m| m.get(&key).copied().unwrap_or(null_mut()))
}

pub(in crate::fly) fn set_requested(want: bool) {
    MIXER_READ.with_borrow_mut(|slot| slot.set_requested(want));
}

pub(in crate::fly) fn request_read() {
    MIXER_READ.with_borrow_mut(ReadSlot::request);
}

pub(in crate::fly) fn cancel_drag() {
    if MIXER_DRAG_ID.take().is_some() {
        writer::release_cache();
    }
}

/// Delivers any completed background snapshot and absorbs newly loaded icons.
pub(in crate::fly) fn deliver(generation: u64) -> bool {
    let Some(mut snap) = MIXER_READ.with_borrow_mut(|slot| slot.take(generation)) else {
        return false;
    };
    MIXER_ICONS.with_borrow_mut(|m| {
        for (exe, raw) in snap.new_icons.drain(..) {
            let ic = raw as HICON;
            if let Some(old) = m.insert(exe, ic) {
                if !old.is_null() && old != ic {
                    unsafe { DestroyIcon(old); }
                }
            }
        }
    });
    if DRAG.get() != 1 && snap.master_turn == crate::status::volume_turn() {
        crate::status::apply_volume_reading(snap.master.0, std::mem::take(&mut snap.master.1));
    }
    let dragged = MIXER_DRAG_ID.get();
    MIXER_APPS.with_borrow_mut(|cur| {
        let mut next = std::mem::take(&mut snap.apps);
        if let Some(id) = dragged {
            if let Some(prev) = cur.iter().find(|a| a.id == id) {
                if let Some(dst) = next.iter_mut().find(|a| a.id == id) {
                    dst.vol = prev.vol;
                    dst.muted = prev.muted;
                }
            }
        }
        *cur = next;
    });
    MIXER_READY.set(true);
    let m = current_metrics();
    MIXER_SCROLL.set(clamp_scroll(MIXER_SCROLL.get(), m.max_scroll));
    true
}

pub(in crate::fly) fn start_read(generation: u64, wake: impl FnOnce() + Send + 'static) {
    // Wait until queued volume/mute writes finish so a timer poll cannot snap the UI back.
    if writer::busy() {
        return;
    }
    let known: HashSet<String> = MIXER_ICONS.with_borrow(|m| m.keys().cloned().collect());
    let master_turn = crate::status::volume_turn();
    MIXER_READ.with_borrow_mut(|slot| {
        slot.start(
            generation,
            move || {
                let (master, apps, new_icons) = audio::read_snapshot(&known);
                MixerSnapshot { master, master_turn, apps, new_icons }
            },
            wake,
        );
    });
}

fn slide_app(id: u64, x: i32, rect: RECT) -> bool {
    let (left, len) = (rect.left + sc(8), rect.right - rect.left - sc(16 + SL_PCT_W));
    let cur_vol = MIXER_APPS.with_borrow(|apps| apps.iter().find(|a| a.id == id).map_or(-1, |a| if a.muted { 0 } else { a.vol }));
    let (_, write) = crate::slider::volume_at(cur_vol, x, left, len);
    let Some(v) = write else { return false };
    let pids = MIXER_APPS.with_borrow_mut(|apps| {
        let a = apps.iter_mut().find(|a| a.id == id)?;
        a.vol = v;
        a.muted = v <= 0;
        Some(a.pids.clone())
    });
    if let Some(pids) = pids {
        MIXER_READ.with_borrow_mut(ReadSlot::invalidate);
        writer::set_volume(id, pids, v, v <= 0);
    }
    true
}

/// Handles mixer-specific actions from `run_act`.
pub(in crate::fly) unsafe fn handle_act(a: Act, rect: RECT, x: i32) -> bool {
    match a {
        Act::MixerBack => {
            toggle_on(Kind::Quick, second_bar());
            true
        }
        Act::MixerOutputs => {
            output_menu_returning(Some(Kind::Mixer));
            true
        }
        Act::AppMute(id) => {
            let next = MIXER_APPS.with_borrow_mut(|apps| {
                let a = apps.iter_mut().find(|a| a.id == id)?;
                a.muted = !a.muted;
                Some((a.pids.clone(), a.muted))
            });
            if let Some((pids, muted)) = next {
                MIXER_READ.with_borrow_mut(ReadSlot::invalidate);
                writer::set_mute(id, pids, muted);
            }
            true
        }
        Act::AppSlide(id) => {
            DRAG.set(3);
            MIXER_DRAG_ID.set(Some(id));
            SetCapture(FH.get());
            slide_app(id, x, rect);
            true
        }
        _ => false,
    }
}

/// Continues a per-app slider drag on `WM_MOUSEMOVE`, even if the row scrolls out of view.
pub(in crate::fly) fn drag_move(x: i32) -> bool {
    let Some(id) = MIXER_DRAG_ID.get() else { return false };
    let exists = MIXER_APPS.with_borrow(|apps| apps.iter().any(|a| a.id == id));
    exists && slide_app(id, x, app_slide_rect(current_metrics().max_scroll))
}

/// Finishes a per-app slider drag on `WM_LBUTTONUP`.
pub(in crate::fly) fn drag_end() {
    MIXER_DRAG_ID.set(None);
    MIXER_READ.with_borrow_mut(ReadSlot::invalidate);
    writer::release_cache();
}

pub(in crate::fly) unsafe fn wheel(hw: HWND, wp: WPARAM) {
    let steps = crate::bar_input::wheel_notches(i32::MIN, wp);
    if steps == 0 {
        return;
    }
    let m = current_metrics();
    if m.max_scroll <= 0 {
        return;
    }
    let cur = MIXER_SCROLL.get();
    let next = clamp_scroll(cur - steps * 36, m.max_scroll);
    if next != cur {
        MIXER_SCROLL.set(next);
        InvalidateRect(hw, null(), 0);
    }
}

pub(in crate::fly) unsafe fn touch_pan(hw: HWND, lp: LPARAM) -> bool {
    let Some(dy) = winrust_common::touch::vertical_pan_logical(hw, lp, crate::sc(96).max(96) as u32) else {
        return false;
    };
    let m = current_metrics();
    if dy != 0 && m.max_scroll > 0 {
        let next = clamp_scroll(MIXER_SCROLL.get().saturating_add(dy), m.max_scroll);
        MIXER_SCROLL.set(next);
        InvalidateRect(hw, null(), 0);
    }
    true
}

/// Esc returns to Quick Settings when opened from it; otherwise lets the caller close the flyout.
pub(in crate::fly) unsafe fn on_escape() -> bool {
    if MIXER_BACK.get() {
        toggle_on(Kind::Quick, second_bar());
        return true;
    }
    false
}
