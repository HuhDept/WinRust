use crate::{
    APP, DECODING, GEN, SCALE_GEN, TIMER_HQ, WM_IMG, WM_SCALED, start_decode,
    ahead, anim, buttons, cache, decode, frame, full, go, menu, open, prefs, settings_ui, slides, title, titlebar, view, wide, zoom_by,
};
use crate::render::{cancel_hq, paint, spawn_hq_scale, wanted_scale, wheel_zoom_factor};
use std::{path::Path, ptr::null, sync::{Arc, atomic::Ordering::Relaxed}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForSystem, GetDpiForWindow},
        Input::KeyboardAndMouse::*,
        Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
        WindowsAndMessaging::*,
    },
};

/// Does what a key or an on-screen button asks for.
pub(crate) fn run(hwnd: HWND, act: KeyAction) {
    match act {
        KeyAction::Close if settings_ui::is_open() => settings_ui::close(hwnd),
        KeyAction::Close if full::on() => run(hwnd, KeyAction::FullScreen), // the first Esc only leaves full screen
        KeyAction::Close => unsafe { DestroyWindow(hwnd); },
        KeyAction::FullScreen => {
            settings_ui::close(hwnd);
            full::toggle(hwnd);
            run(hwnd, KeyAction::Fit); // a zoom chosen for the other size would leave it small or cut
        }
        KeyAction::Settings => settings_ui::toggle(hwnd),
        KeyAction::ToggleFreeZoom => {
            APP.with_borrow_mut(|a| {
                a.prefs.free_zoom = !a.prefs.free_zoom;
                if !a.prefs.free_zoom { (a.zoom, a.off) = (None, (0.0, 0.0)); }
                a.prefs.save();
            });
            unsafe { InvalidateRect(hwnd, null(), 0) };
            title(hwnd);
        }
        KeyAction::Next => go(hwnd, |i, n| (i + 1).min(n.saturating_sub(1))),
        KeyAction::Prev => go(hwnd, |i, _| i.saturating_sub(1)),
        KeyAction::First => go(hwnd, |_, _| 0),
        KeyAction::Last => go(hwnd, |_, n| n.saturating_sub(1)),
        KeyAction::Delete => menu::delete_current(hwnd),
        KeyAction::Rename => crate::rename::rename_current(hwnd),
        KeyAction::ToggleSingleInstance => { crate::prefs::toggle_single_instance(); }
        KeyAction::ToggleDblClickFullscreen => { crate::prefs::toggle_dblclick_fullscreen(); }
        KeyAction::Copy => menu::copy(hwnd),
        KeyAction::Print => crate::print::print(hwnd),
        KeyAction::Reveal | KeyAction::Background => menu::file(hwnd, act),
        KeyAction::Slides => slides::toggle(hwnd),
        KeyAction::Crop => crate::crop::toggle(hwnd),
        KeyAction::Zoom(closer) => {
            let (top, cw, ch) = crate::canvas_dims(hwnd);
            zoom_by(hwnd, (cw / 2.0, top + ch / 2.0), wheel_zoom_factor(if closer { 120 } else { -120 }));
        }
        KeyAction::ActualSize | KeyAction::Fit | KeyAction::Zoom200 => {
            let target = match act {
                KeyAction::ActualSize => Some(1.0),
                KeyAction::Zoom200 => Some(2.0),
                _ => None,
            };
            cancel_hq(hwnd);
            APP.with_borrow_mut(|a| {
                a.immediate_hq = target.is_none();
                (a.zoom, a.off) = (target, (0.0, 0.0));
            });
            unsafe { InvalidateRect(hwnd, null(), 0) };
            title(hwnd);
        }
        KeyAction::Rotate(cw) => {
            // R: a quarter turn right (Shift: left); the view fits again
            crate::crop::cancel(hwnd);
            cancel_hq(hwnd);
            APP.with_borrow_mut(|a| {
                if let Some(i) = a.img.as_ref() {
                    a.img = Some(Arc::new(decode::turned(i, cw)));
                    a.turns = (a.turns + if cw { 1 } else { 3 }) % 4;
                    a.img_gen = a.img_gen.wrapping_add(1);
                    (a.zoom, a.off) = (None, (0.0, 0.0));
                    a.small.clear();
                    a.immediate_hq = true;
                }
            });
            unsafe { InvalidateRect(hwnd, null(), 0) };
            title(hwnd);
        }
    }
}

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == winrust_common::style::msg() || winrust_common::style::is_theme_change_msg(msg, wp, lp) {
            frame::refresh(hwnd);
            winrust_common::icons::apply(hwnd, 1);
            return 0;
        }
        if let Some(r) = titlebar::message(hwnd, msg, wp, lp)
            .or_else(|| settings_ui::message(hwnd, msg, wp, lp))
            .or_else(|| slides::message(hwnd, msg, wp))
            .or_else(|| crate::crop::message(hwnd, msg, wp, lp))
            .or_else(|| buttons::message(hwnd, msg, wp, lp))
            .or_else(|| anim::message(hwnd, msg, lp))
        {
            return r;
        }
        let canvas = || {
            let (_, cw, ch) = crate::canvas_dims(hwnd);
            (cw, ch)
        };
        match msg {
            WM_CREATE => {
                winrust_common::style::allow_theme_reload_uipi(hwnd);
                let dpi = (GetDpiForWindow(hwnd) as i32).max(GetDpiForSystem() as i32).max(96);
                let f = CreateFontW(-(18 * dpi / 96), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::sans_face()).as_ptr());
                let loaded_prefs = prefs::Prefs::load();
                APP.with_borrow_mut(|a| { (a.dpi, a.font, a.prefs) = (dpi, f as isize, loaded_prefs); });
                DragAcceptFiles(hwnd, 1);
                0
            }
            WM_DPICHANGED => {
                let dpi = ((wp & 0xFFFF) as i32).max(96);
                let f = CreateFontW(-(18 * dpi / 96), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::sans_face()).as_ptr());
                let old_f = APP.with_borrow_mut(|a| {
                    a.dpi = dpi;
                    std::mem::replace(&mut a.font, f as isize)
                });
                if old_f != 0 { DeleteObject(old_f as _); }
                if lp != 0 {
                    let r = &*(lp as *const RECT);
                    SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top), SWP_NOZORDER | SWP_NOACTIVATE);
                }
                frame::apply(hwnd);
                InvalidateRect(hwnd, null(), 0);
                title(hwnd);
                0
            }
            WM_THEMECHANGED | WM_SETTINGCHANGE => {
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                frame::refresh(hwnd);
                result
            }
            WM_PAINT => {
                paint(hwnd);
                0
            }
            WM_COPYDATA => crate::single::handle_copydata(hwnd, lp),
            WM_CONTEXTMENU => {
                let suppress = lp as i32 != -1 && APP.with_borrow_mut(|a| std::mem::take(&mut a.rbutton_wheeled));
                if !suppress {
                    menu::open(hwnd, lp);
                }
                0
            }
            WM_ERASEBKGND => 1,
            WM_SIZE => {
                InvalidateRect(hwnd, null(), 0);
                title(hwnd); // a fitted picture changes its zoom with the window
                0
            }
            WM_DROPFILES => {
                let d = wp as HDROP;
                let mut buf = [0u16; 1024];
                let n = DragQueryFileW(d, 0, buf.as_mut_ptr(), buf.len() as u32) as usize;
                DragFinish(d);
                open(hwnd, Path::new(&String::from_utf16_lossy(&buf[..n])));
                0
            }
            WM_IMG => {
                let (g, stamp, r) = *Box::from_raw(lp as *mut ahead::Loaded);
                DECODING.fetch_sub(1, Relaxed);
                if g != GEN.load(Relaxed) {
                    start_decode(hwnd); // skipped while the decoders were busy
                } else {
                    anim::reset();
                    cancel_hq(hwnd);
                    APP.with_borrow_mut(|a| match r {
                        Ok((i, alpha)) => {
                            a.shown_stamp = stamp;
                            a.img_gen = a.img_gen.wrapping_add(1); // new pixels: the scaled copy is stale even at the same size (#510)
                            a.small.clear();
                            a.immediate_hq = true;
                            (a.img, a.has_alpha, a.note) = (Some(Arc::new(i)), alpha, String::new())
                        }
                        Err(e) => (a.img, a.has_alpha, a.note) = (None, false, winrust_common::trf!("photoview.open_failed", e)),
                    });
                    InvalidateRect(hwnd, null(), 0);
                    title(hwnd);
                    ahead::start();
                }
                0
            }
            WM_SCALED => {
                let (g, key, px) = *Box::from_raw(lp as *mut (u32, cache::ScaleKey, Vec<u8>));
                if g == SCALE_GEN.load(Relaxed) {
                    let applied = APP.with_borrow_mut(|a| {
                        if a.img_gen == key.shot {
                            a.small.set(key, px);
                            a.pending_scale = None;
                            true
                        } else {
                            false
                        }
                    });
                    if applied {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_TIMER => {
                if wp == TIMER_HQ {
                    KillTimer(hwnd, TIMER_HQ);
                    let (cw, ch) = canvas();
                    let job = APP.with_borrow_mut(|a| {
                        let (key, _, _) = wanted_scale(a, cw as i32, ch as i32)?;
                        if a.small.get(key).is_some() || a.pending_scale == Some(key) {
                            return None;
                        }
                        let img = a.img.clone()?;
                        a.pending_scale = Some(key);
                        Some((img, key))
                    });
                    if let Some((img, key)) = job {
                        spawn_hq_scale(hwnd, img, key);
                    }
                }
                0
            }
            WM_MOUSEWHEEL => {
                let delta = (wp >> 16) as i16;
                const MK_RBUTTON: u32 = 0x0002;
                if (wp as u32 & MK_RBUTTON) != 0 {
                    let steps = APP.with_borrow_mut(|a| {
                        a.rbutton_wheeled = true;
                        a.rwheel_acc += delta as i32;
                        let s = a.rwheel_acc / 120;
                        a.rwheel_acc %= 120;
                        s
                    });
                    if steps != 0 {
                        let count = steps.unsigned_abs() as usize;
                        if steps > 0 {
                            go(hwnd, |i, _| i.saturating_sub(count));
                        } else {
                            go(hwnd, |i, n| (i + count).min(n.saturating_sub(1)));
                        }
                    }
                    return 0;
                }
                let wheel_nav = APP.with_borrow(|a| a.prefs.wheel_nav);
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                if wheel_nav && !ctrl {
                    if delta < 0 { run(hwnd, KeyAction::Next); } else if delta > 0 { run(hwnd, KeyAction::Prev); }
                    return 0;
                }
                let mut p = POINT { x: (lp & 0xFFFF) as i16 as i32, y: (lp >> 16) as i16 as i32 };
                ScreenToClient(hwnd, &mut p);
                zoom_by(hwnd, (p.x as f64, p.y as f64), wheel_zoom_factor(delta));
                0
            }
            WM_MBUTTONDOWN => {
                let arm = APP.with_borrow_mut(|a| {
                    a.mbutton_down = a.drag.is_none();
                    a.mbutton_down
                });
                if arm {
                    SetCapture(hwnd);
                }
                0
            }
            WM_MBUTTONUP => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                let close = APP.with_borrow_mut(|a| std::mem::take(&mut a.mbutton_down));
                let (x, y) = ((lp & 0xFFFF) as i16 as f64, (lp >> 16) as i16 as f64);
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                if close && x >= 0.0 && y >= 0.0 && x < rc.right as f64 && y < rc.bottom as f64 {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_RBUTTONDOWN => {
                APP.with_borrow_mut(|a| { a.rbutton_wheeled = false; a.rwheel_acc = 0; });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_RBUTTONUP => {
                APP.with_borrow_mut(|a| a.rwheel_acc = 0);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                APP.with_borrow_mut(|a| a.drag = Some(((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32)));
                0
            }
            WM_MOUSEMOVE => {
                let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
                let (cw, ch) = canvas();
                let moved = APP.with_borrow_mut(|a| {
                    let Some((px, py)) = a.drag else { return false };
                    a.immediate_hq = false;
                    if let (Some(i), Some((z, vx, vy))) = (&a.img, view(a, cw, ch)) {
                        let (w, h) = (i.w as f64 * z, i.h as f64 * z);
                        a.off = (crate::kept(vx - (cw - w) / 2.0 + (x - px) as f64, w, cw), crate::kept(vy - (ch - h) / 2.0 + (y - py) as f64, h, ch));
                    }
                    a.drag = Some((x, y));
                    true
                });
                if moved {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            // the button, or the mouse going to another window in the middle of a drag (Alt+Tab, a message)
            WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => {
                if msg == WM_LBUTTONUP && GetCapture() == hwnd {
                    ReleaseCapture();
                }
                APP.with_borrow_mut(|a| { a.drag = None; a.mbutton_down = false; });
                0
            }
            WM_LBUTTONDBLCLK => {
                if crate::prefs::dblclick_fullscreen() {
                    run(hwnd, KeyAction::FullScreen);
                    return 0;
                }
                cancel_hq(hwnd);
                let (top, cw, ch) = crate::canvas_dims(hwnd);
                let py = ((lp >> 16) as i16 as f64 - top).max(0.0);
                APP.with_borrow_mut(|a| {
                    a.immediate_hq = a.zoom.is_some();
                    if a.zoom.is_none() {
                        crate::zoom_at(a, ((lp & 0xFFFF) as i16 as f64, py), 1.0, cw, ch);
                    } else {
                        (a.zoom, a.off) = (None, (0.0, 0.0));
                    }
                });
                InvalidateRect(hwnd, null(), 0);
                title(hwnd);
                0
            }
            m if m == winrust_common::shortcuts::msg() => {
                winrust_common::shortcuts::reload();
                0
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                use winrust_common::shortcuts::{current_mods, snapshot};
                if let Some(act) = photo_key_action(&snapshot(), wp as u32, current_mods()) {
                    if allow_key_event(act, lp) {
                        run(hwnd, act);
                    }
                } else if msg == WM_SYSKEYDOWN {
                    return DefWindowProcW(hwnd, msg, wp, lp); // Alt+F4, Alt+Space
                }
                0
            }
            WM_DESTROY => {
                cancel_hq(hwnd); winrust_common::window_memory::save(hwnd, "photoview");
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum KeyAction { Close, Next, Prev, First, Last, Delete, Rename, Copy, Print, Reveal, Background, ActualSize, Fit, Zoom200, ToggleFreeZoom, Settings, Rotate(bool), Zoom(bool), FullScreen, Slides, Crop, ToggleSingleInstance, ToggleDblClickFullscreen }

/// Maps a key press in PhotoView to its action, keeping navigation alternatives free from other tools' shortcuts.
pub(crate) fn photo_key_action(table: &winrust_common::shortcuts::Table, vk: u32, mods: u32) -> Option<KeyAction> {
    use winrust_common::shortcuts::{ALL, Action, MOD_CONTROL, MOD_SHIFT, Tool};
    let is = |a: Action| table[a as usize].matches(mods, vk);
    if vk == VK_ESCAPE as u32 && mods == 0 { return Some(KeyAction::Close); }
    const BINDINGS: [(Action, KeyAction); 10] = [
        (Action::PhotoNext, KeyAction::Next), (Action::PhotoPrev, KeyAction::Prev), (Action::PhotoFirst, KeyAction::First),
        (Action::PhotoLast, KeyAction::Last), (Action::PhotoDelete, KeyAction::Delete), (Action::PhotoPrint, KeyAction::Print),
        (Action::PhotoActualSize, KeyAction::ActualSize), (Action::PhotoFit, KeyAction::Fit),
        (Action::PhotoRotateCw, KeyAction::Rotate(true)), (Action::PhotoRotateCcw, KeyAction::Rotate(false)),
    ];
    if let Some((_, act)) = BINDINGS.into_iter().find(|&(a, _)| is(a)) { return Some(act); }
    let taken = |m: u32, k: u32| ALL.iter().any(|&a| a.tool() == Tool::PhotoView && table[a as usize].matches(m, k));
    // "+" needs Shift on some keyboards; Ctrl as in a browser
    if [0, MOD_SHIFT, MOD_CONTROL, MOD_CONTROL | MOD_SHIFT].contains(&mods) && !taken(mods, vk) {
        match vk as u16 {
            VK_OEM_PLUS | VK_ADD => return Some(KeyAction::Zoom(true)),
            VK_OEM_MINUS | VK_SUBTRACT => return Some(KeyAction::Zoom(false)),
            _ => {}
        }
    }
    if mods == 0 {
        return match vk as u16 {
            VK_F11 if !taken(0, vk) => Some(KeyAction::FullScreen),
            VK_F2 if !taken(0, vk) => Some(KeyAction::Rename),
            VK_SPACE | VK_NEXT if !taken(0, vk) => Some(KeyAction::Next),
            VK_BACK | VK_PRIOR if !taken(0, vk) => Some(KeyAction::Prev),
            k if k == b'0' as u16 && !taken(0, vk) => Some(KeyAction::Fit),
            k if k == b'2' as u16 && !taken(0, vk) => Some(KeyAction::Zoom200),
            k if k == b'C' as u16 && !taken(0, vk) => Some(KeyAction::Crop),
            _ => None,
        };
    }
    if mods == MOD_CONTROL && vk == VK_OEM_COMMA as u32 && !taken(mods, vk) {
        return Some(KeyAction::Settings);
    }
    (mods == MOD_CONTROL && vk == b'C' as u32 && !taken(mods, vk)).then_some(KeyAction::Copy)
}

/// A held Delete must not recycle the replacement that the first key press just reloaded.
pub(crate) const fn allow_key_event(act: KeyAction, lp: LPARAM) -> bool {
    !((lp & (1 << 30)) != 0 && matches!(act, KeyAction::Rotate(_) | KeyAction::Print | KeyAction::Delete | KeyAction::Rename | KeyAction::Crop))
}

#[cfg(test)]
mod tests {
    use super::{APP, DECODING, KeyAction, Relaxed, WM_IMG, allow_key_event, anim, proc};

    #[test]
    fn stale_decode_leaves_the_current_animation_rotated() {
        APP.with_borrow_mut(|a| a.turns = 1);
        anim::MOVING.store(true, Relaxed);
        DECODING.fetch_add(1, Relaxed);
        let stale: crate::ahead::Loaded = (u32::MAX, None, Err(String::new()));
        // The album is empty in this test, so the stale result cannot start another decode.
        unsafe { proc(std::ptr::null_mut(), WM_IMG, 0, Box::into_raw(Box::new(stale)) as isize) };
        let moving = anim::MOVING.swap(false, Relaxed);
        assert_eq!(APP.with_borrow(|a| a.turns), 1);
        assert!(moving);
    }

    #[test]
    fn rotate_print_and_delete_skip_key_auto_repeat() {
        const FIRST: isize = 0x0013_0001; // scan code + repeat count 1, previous state up
        const REPEAT: isize = (1 << 30) | 0x0013_0001;

        assert!(allow_key_event(KeyAction::Rotate(true), 0));
        assert!(allow_key_event(KeyAction::Rotate(false), 0));
        assert!(allow_key_event(KeyAction::Print, 0));
        assert!(allow_key_event(KeyAction::Rotate(true), FIRST));
        assert!(allow_key_event(KeyAction::Rotate(false), FIRST));
        assert!(allow_key_event(KeyAction::Print, FIRST));
        assert!(!allow_key_event(KeyAction::Rotate(true), 1 << 30));
        assert!(!allow_key_event(KeyAction::Rotate(false), 1 << 30));
        assert!(!allow_key_event(KeyAction::Print, 1 << 30));
        assert!(!allow_key_event(KeyAction::Rotate(true), REPEAT));
        assert!(!allow_key_event(KeyAction::Rotate(false), REPEAT));
        assert!(!allow_key_event(KeyAction::Print, REPEAT));
        assert!(allow_key_event(KeyAction::Delete, FIRST));
        assert!(!allow_key_event(KeyAction::Delete, REPEAT));
        assert!(allow_key_event(KeyAction::Rename, FIRST));
        assert!(!allow_key_event(KeyAction::Rename, REPEAT));
        assert!(allow_key_event(KeyAction::Crop, FIRST));
        assert!(!allow_key_event(KeyAction::Crop, REPEAT));

        for act in [
            KeyAction::Close,
            KeyAction::Next,
            KeyAction::Prev,
            KeyAction::First,
            KeyAction::Last,
            KeyAction::Copy,
            KeyAction::Reveal,
            KeyAction::Background,
            KeyAction::ActualSize,
            KeyAction::Fit,
            KeyAction::Zoom(true),
            KeyAction::Zoom(false),
            KeyAction::FullScreen,
            KeyAction::Slides,
        ] {
            assert!(allow_key_event(act, FIRST), "{act:?} should fire on initial press");
            assert!(allow_key_event(act, REPEAT), "{act:?} should keep working on key auto-repeat");
        }
    }
}

