//! Painting helpers for the Media widget: pill panels, idle/active art slots, album-art wash, seek bar and transport.

use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::widgets::Size;
use winrust_common::{style, t};
use super::media;
use super::media_art;
use super::media_view::fmt_ms;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{to_argb, Ui, MUT, PRI, SEC, TEXT};

fn idle_texts() -> (&'static str, &'static str) {
    let title = t!(
        "Ничего не играет",
        "Nothing playing",
        ja: "再生中のメディアなし", pt: "Nada em reprodução", zh: "未在播放", es: "Nada en reproducción",
        de: "Nichts wird abgespielt", fr: "Aucune lecture en cours", tr: "Şu an bir şey çalmıyor", tw: "目前沒有播放內容", ko: "재생 중인 미디어 없음", uk: "Нічого не відтворюється"
    );
    let sub = t!(
        "Запустите воспроизведение",
        "Play something to see it here",
        ja: "再生するとここに表示されます", pt: "Reproduza algo para ver aqui", zh: "播放媒体后将在此显示", es: "Reproduce algo para verlo aquí",
        de: "Starte etwas, um es hier zu sehen", fr: "Lancez une lecture pour la voir ici", tr: "Görmek için bir şey oynatın", tw: "播放媒體後會顯示於此", ko: "재생하면 여기에 표시됩니다", uk: "Запустіть відтворення"
    );
    (title, sub)
}

fn unknown_track() -> &'static str {
    t!(
        "Неизвестный трек",
        "Unknown track",
        ja: "不明なトラック", pt: "Faixa desconhecida", zh: "未知曲目", es: "Pista desconocida",
        de: "Unbekannter Titel", fr: "Piste inconnue", tr: "Bilinmeyen parça", tw: "未知曲目", ko: "알 수 없는 트랙", uk: "Невідомий трек"
    )
}

/// Averages a sparse sample of the album art into a theme-friendly colour wash.
fn art_tone(art: &media_art::Art) -> Option<u32> {
    let (w, h) = (art.w.max(1) as usize, art.h.max(1) as usize);
    let (sx, sy) = ((w / 12).max(1), (h / 12).max(1));
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for y in (0..h).step_by(sy) {
        for x in (0..w).step_by(sx) {
            let i = (y * w + x) * 4;
            if i + 3 >= art.bits.len() {
                continue;
            }
            let a = art.bits[i + 3] as u64;
            if a < 32 {
                continue;
            }
            b += art.bits[i] as u64 * a;
            g += art.bits[i + 1] as u64 * a;
            r += art.bits[i + 2] as u64 * a;
            n += a;
        }
    }
    if n == 0 {
        return None;
    }
    let (rr, gg, bb) = ((r / n).min(255) as u32, (g / n).min(255) as u32, (b / n).min(255) as u32);
    Some(rr | gg << 8 | bb << 16)
}

fn draw_panel(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, r: f32, wash: Option<u32>) {
    let rr = if ui.theme.square { r.min(3.0) } else { r };
    unsafe {
        chrome::tonal_panel(g, ui, x, y, w, h, rr);
        if let Some(tone) = wash {
            chrome::color_wash(g, x, y, w, h, rr, tone);
        }
    }
}

fn idle_art(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, size: f32) {
    let th = &ui.theme;
    let r = (size * 0.25).clamp(9.0, 24.0);
    unsafe {
        gfx::fill_round(g, x, y + 1.6, size, size, r, gfx::argb(0x000000, 0.14));
        gfx::fill_round(g, x, y, size, size, r, to_argb(th.accent, 0.08));
        gfx::stroke_round(g, x + 0.5, y + 0.5, size - 1.0, size - 1.0, r, to_argb(th.accent, 0.22), 1.0);
        icons::note(g, x + size * 0.5, y + size * 0.5, size * 0.27, to_argb(th.accent, 0.72));
    }
}

fn art_active(g: *mut GpGraphics, ui: &Ui, snap: &media::Snap, x: f32, y: f32, size: f32) {
    let th = &ui.theme;
    let r = (size * 0.24).clamp(10.0, 24.0);
    unsafe {
        gfx::fill_round(g, x, y + 2.0, size, size, r, gfx::argb(0x000000, 0.24));
        gfx::fill_round(g, x, y, size, size, r, to_argb(th.accent, 0.14));
    }
    if let Some(art) = &snap.art {
        unsafe {
            let path = gfx::rr_path(x, y, size, size, r);
            if !path.is_null() && GdipSetClipPath(g, path, CombineModeReplace) == 0 {
                gfx::draw_bits(g, art.w, art.h, &art.bits, x, y, size, size);
                GdipResetClip(g);
            } else {
                gfx::draw_bits(g, art.w, art.h, &art.bits, x, y, size, size);
            }
            if !path.is_null() {
                GdipDeletePath(path);
            }
            gfx::stroke_round(g, x + 0.5, y + 0.5, size - 1.0, size - 1.0, r, to_argb(th.line, 0.55), 1.0);
        }
    } else {
        unsafe { icons::note(g, x + size * 0.5, y + size * 0.5, size * 0.27, to_argb(th.accent, 0.92)) };
    }
}

fn seek(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, frac: f32, active: bool) {
    let th = &ui.theme;
    let h = 4.0;
    let r = h * 0.5;
    unsafe {
        gfx::fill_round(g, x, y, w, h, r, th.track);
        if active {
            let fw = w * frac.clamp(0.0, 1.0);
            if fw > 0.5 {
                chrome::hgrad_round(g, x, y, fw.max(h).min(w), h, r, to_argb(th.accent, 0.72), to_argb(th.accent, 0.98));
            }
            let kx = (x + fw).clamp(x + 4.0, x + w - 4.0);
            gfx::fill_circle(g, kx, y + h * 0.5, 5.0, to_argb(th.accent, 0.98));
            gfx::fill_circle(g, kx, y + h * 0.5, 2.3, to_argb(style::on_accent(), 1.0));
        }
    }
}

fn controls(g: *mut GpGraphics, ui: &Ui, playing: bool, enabled: bool) {
    let th = &ui.theme;
    let fg = if enabled { to_argb(th.text, PRI) } else { to_argb(th.text, MUT) };
    let on = to_argb(style::on_accent(), 1.0);
    let dim_on = to_argb(th.text, MUT);
    match ui.size {
        Size::One => {}
        Size::Wide => unsafe {
            chrome::circle_button_bg(g, ui, 194.0, 106.0, 10.0, false, enabled);
            chrome::circle_button_bg(g, ui, 246.0, 106.0, 10.0, false, enabled);
            chrome::circle_button_bg(g, ui, 220.0, 106.0, 12.5, true, enabled);
            icons::prev(g, 194.0, 106.0, 5.6, fg);
            icons::next(g, 246.0, 106.0, 5.6, fg);
            if !enabled {
                icons::play(g, 221.0, 106.0, 7.0, dim_on);
            } else if playing {
                icons::pause(g, 220.0, 106.0, 7.4, on);
            } else {
                icons::play(g, 221.0, 106.0, 7.8, on);
            }
        },
        Size::Tall => unsafe {
            chrome::circle_button_bg(g, ui, 90.0, 238.0, 17.0, false, enabled);
            chrome::circle_button_bg(g, ui, 186.0, 238.0, 17.0, false, enabled);
            chrome::circle_button_bg(g, ui, 138.0, 238.0, 21.0, true, enabled);
            icons::prev(g, 90.0, 238.0, 9.6, fg);
            icons::next(g, 186.0, 238.0, 9.6, fg);
            if !enabled {
                icons::play(g, 139.0, 238.0, 12.0, dim_on);
            } else if playing {
                icons::pause(g, 138.0, 238.0, 12.4, on);
            } else {
                icons::play(g, 139.5, 238.0, 13.2, on);
            }
        },
    }
}

fn draw_idle(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let th = &ui.theme;
    let (title, sub) = idle_texts();
    match ui.size {
        Size::One => {
            draw_panel(g, ui, 10.0, 10.0, 112.0, 112.0, 22.0, None);
            idle_art(g, ui, 44.0, 24.0, 44.0);
            t.add(ui, title, TEXT, 600, 11.5, (6.0, 74.0, 120.0, 17.0), th.text, CENTER, PRI);
            t.add(ui, sub, TEXT, 500, 11.0, (6.0, 92.0, 120.0, 15.0), th.text, CENTER, SEC);
            seek(g, ui, 22.0, 111.0, 88.0, 0.0, false);
        }
        Size::Wide => {
            draw_panel(g, ui, 12.0, 12.0, 252.0, 108.0, 26.0, None);
            idle_art(g, ui, 24.0, 28.0, 44.0);
            t.add(ui, title, TEXT, 600, 13.0, (78.0, 28.0, 170.0, 22.0), th.text, LEFT, PRI);
            t.add(ui, sub, TEXT, 500, 11.0, (78.0, 50.0, 170.0, 18.0), th.text, LEFT, SEC);
            seek(g, ui, 16.0, 82.0, 244.0, 0.0, false);
            controls(g, ui, false, false);
        }
        Size::Tall => {
            draw_panel(g, ui, 14.0, 14.0, 248.0, 248.0, 28.0, None);
            idle_art(g, ui, 88.0, 40.0, 100.0);
            t.add(ui, title, TEXT, 600, 15.5, (24.0, 154.0, 228.0, 24.0), th.text, CENTER, PRI);
            t.add(ui, sub, TEXT, 500, 11.0, (24.0, 180.0, 228.0, 18.0), th.text, CENTER, SEC);
            seek(g, ui, 28.0, 204.0, 220.0, 0.0, false);
            controls(g, ui, false, false);
        }
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = media::snapshot();
    if !snap.active {
        draw_idle(g, ui, t);
        return;
    }
    let th = &ui.theme;
    let wash = snap.art.as_deref().and_then(art_tone).map_or(th.accent, |c| style::mix(th.accent, c, 0.72));
    let title = if snap.title.is_empty() { unknown_track().to_string() } else { snap.title.clone() };
    let artist = snap.artist.clone();
    let pos = media::position(&snap);
    let frac = if snap.len > 0 { (pos as f32 / snap.len as f32).clamp(0.0, 1.0) } else { 0.0 };
    let seekable = snap.seekable && snap.len > 0;
    match ui.size {
        Size::One => {
            draw_panel(g, ui, 10.0, 10.0, 112.0, 112.0, 22.0, Some(wash));
            art_active(g, ui, &snap, 44.0, 26.0, 44.0);
            t.add(ui, title, TEXT, 600, 11.5, (8.0, 74.0, 116.0, 17.0), th.text, CENTER, PRI);
            t.add(ui, artist, TEXT, 500, 11.0, (8.0, 92.0, 116.0, 15.0), th.text, CENTER, SEC);
            seek(g, ui, 22.0, 108.0, 88.0, frac, true);
        }
        Size::Wide => {
            draw_panel(g, ui, 12.0, 12.0, 252.0, 108.0, 26.0, Some(wash));
            art_active(g, ui, &snap, 24.0, 28.0, 44.0);
            t.add(ui, title, TEXT, 600, 13.0, (78.0, 26.0, 170.0, 20.0), th.text, LEFT, PRI);
            t.add(ui, artist, TEXT, 500, 11.0, (78.0, 46.0, 170.0, 17.0), th.text, LEFT, SEC);
            seek(g, ui, 16.0, 82.0, 244.0, frac, seekable);
            t.add(ui, fmt_ms(pos), TEXT, 500, 12.0, (24.0, 87.0, 44.0, 16.0), th.text, LEFT | TAB, SEC);
            t.add(ui, fmt_ms(snap.len), TEXT, 500, 12.0, (70.0, 87.0, 54.0, 16.0), th.text, LEFT | TAB, MUT);
            controls(g, ui, snap.playing, true);
        }
        Size::Tall => {
            draw_panel(g, ui, 14.0, 14.0, 248.0, 248.0, 28.0, Some(wash));
            art_active(g, ui, &snap, 88.0, 34.0, 100.0);
            t.add(ui, title, TEXT, 600, 15.0, (24.0, 144.0, 228.0, 24.0), th.text, CENTER, PRI);
            t.add(ui, artist, TEXT, 500, 11.5, (24.0, 168.0, 228.0, 18.0), th.text, CENTER, SEC);
            seek(g, ui, 28.0, 194.0, 220.0, frac, seekable);
            t.add(ui, fmt_ms(pos), TEXT, 500, 12.0, (32.0, 199.0, 76.0, 17.0), th.text, LEFT | TAB, SEC);
            t.add(ui, fmt_ms(snap.len), TEXT, 500, 12.0, (168.0, 199.0, 76.0, 17.0), th.text, RIGHT | TAB, MUT);
            controls(g, ui, snap.playing, true);
        }
    }
}
