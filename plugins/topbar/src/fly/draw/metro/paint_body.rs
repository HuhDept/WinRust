#![allow(unsafe_op_in_unsafe_fn)]
//! Tiles grid and All Apps / Search body painting for the Windows 8.1 Metro Start menu.

use super::*;
use super::hit::metro_pin_count;
use super::layout::{AllAppsNode, fallback_tile_cap, layout_all_apps, layout_tiles, side_margin};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn paint_tiles_body(
    dc: HDC,
    w: i32,
    vp_top: i32,
    vp_bot: i32,
    sy: i32,
    pin_items: &[crate::start_pins::StartItem],
    f: &[usize],
    apps: &[AppEntry],
    chosen: bool,
    sel: usize,
    over: Option<Act>,
    mp: &MetroPalette,
    f_small: HFONT,
    f_txt: HFONT,
) {
    let pins = metro_pin_count().min(pin_items.len());
    let (count, is_pin) = if pins > 0 { (pins, true) } else { (f.len().min(fallback_tile_cap(w)), false) };
    if count == 0 {
        let m = side_margin(w);
        SelectObject(dc, f_txt);
        text(dc, t!("Здесь пока пусто", "Nothing here yet", ar: "لا شيء هنا بعد", ja: "まだ何もありません", pt: "Nada aqui ainda", zh: "这里还什么都没有", cs: "Zatím tu nic není", es: "Todavía no hay nada aquí", de: "Hier ist noch nichts", fr: "Rien ici pour l’instant", tr: "Burada henüz bir şey yok", tw: "這裡目前沒有任何項目", ko: "아직 아무것도 없습니다", uk: "Тут поки порожньо", pl: "Na razie nic tu nie ma"), r(m, vp_top + 12, w - m, vp_top + 48), mp.dim, DT_LEFT);
        return;
    }
    let (tiles, _) = layout_tiles(w, count, is_pin);
    let px = sc(36);
    let white = METRO_TEXT;
    for t in tiles {
        let shifted = t.rc.shifted_y(vp_top - sy);
        if shifted.clip_y(vp_top, vp_bot).is_none() {
            continue;
        }
        let rc = shifted.to_phys();
        let act = if t.is_pin { Act::PinItem(t.index) } else { Act::App(t.index) };
        let is_hot = over == Some(act);
        let is_sel = chosen && sel == t.slot;
        if t.is_pin {
            let Some(item) = pin_items.get(t.index) else { continue };
            let seed = match item {
                crate::start_pins::StartItem::App(path) => path.as_str(),
                crate::start_pins::StartItem::Group { name, .. } => name.as_str(),
            };
            let grad = tile_gradient(seed, mp.accent);
            draw_metro_tile_frame(dc, rc, grad, is_hot, is_sel);
            match item {
                crate::start_pins::StartItem::App(path) => {
                    let ic = cached_icon(&wide(path), px);
                    draw_tile_icon_centered(dc, rc, ic, px);
                    draw_metro_tile_label(dc, rc, &app_name_for_path(apps, path), white, f_small);
                }
                crate::start_pins::StartItem::Group { name, apps: members } => {
                    draw_group_mini_icons(dc, rc, members, px);
                    let title = if name.trim().is_empty() {
                        t!("Группа", "Group", ar: "مجموعة", ja: "グループ", pt: "Grupo", zh: "组", cs: "Skupina", es: "Grupo", de: "Gruppe", fr: "Groupe", tr: "Grup", tw: "群組", ko: "그룹", uk: "Група", pl: "Grupa")
                    } else {
                        name.as_str()
                    };
                    draw_metro_tile_label(dc, rc, title, white, f_small);
                }
            }
        } else {
            let Some(app) = f.get(t.index).and_then(|&ai| apps.get(ai)) else { continue };
            let grad = tile_gradient(&app.path_str, mp.accent);
            draw_metro_tile_frame(dc, rc, grad, is_hot, is_sel);
            let ic = cached_icon(&app.path, px);
            draw_tile_icon_centered(dc, rc, ic, px);
            draw_metro_tile_label(dc, rc, &app.name, white, f_small);
        }
    }
    SelectObject(dc, f_txt);
}

unsafe fn fill_h_gradient(dc: HDC, rc: RECT, left: u32, right: u32) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        fill(dc, rc, left, 0);
        return;
    }
    let argb = |c: u32| 0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | ((c >> 16) & 0xFF);
    let mut br: *mut GpLineGradient = null_mut();
    let p0 = Point { X: rc.left, Y: rc.top };
    let p1 = Point { X: rc.right, Y: rc.top };
    if GdipCreateLineBrushI(&p0, &p1, argb(left), argb(right), WrapModeTileFlipX, &mut br) == 0 && !br.is_null() {
        GdipFillRectangleI(g, br as *mut GpBrush, rc.left, rc.top, w, h);
        GdipDeleteBrush(br as *mut GpBrush);
    } else {
        fill(dc, rc, left, 0);
    }
    GdipDeleteGraphics(g);
}

unsafe fn draw_metro_tile_frame(dc: HDC, rc: RECT, (c0, c1): (u32, u32), hot: bool, sel: bool) {
    let (left, right) = if hot {
        (mix(c0, METRO_TEXT, 0.12), mix(c1, METRO_TEXT, 0.12))
    } else {
        (c0, c1)
    };
    fill_h_gradient(dc, rc, left, right);
    if sel || hot {
        let bw = sc(2).max(1);
        let rim = if sel { METRO_TEXT } else { mix(right, METRO_TEXT, 0.55) };
        fill(dc, RECT { bottom: rc.top + bw, ..rc }, rim, 0);
        fill(dc, RECT { top: rc.bottom - bw, ..rc }, rim, 0);
        fill(dc, RECT { right: rc.left + bw, ..rc }, rim, 0);
        fill(dc, RECT { left: rc.right - bw, ..rc }, rim, 0);
    }
}

unsafe fn draw_tile_icon_centered(dc: HDC, rc: RECT, ic: HICON, px: i32) {
    if ic.is_null() {
        return;
    }
    let ix = (rc.left + rc.right - px) / 2;
    let iy = rc.top + (rc.bottom - rc.top - sc(22) - px) / 2;
    draw_icon(dc, ic, ix as f32, iy as f32, px as f32, 0.0);
}

unsafe fn draw_group_mini_icons(dc: HDC, rc: RECT, members: &[String], px: i32) {
    let mini = sc(18);
    let gap = sc(4);
    let total = mini * 2 + gap;
    let bx = (rc.left + rc.right - total) / 2;
    let by = rc.top + (rc.bottom - rc.top - sc(22) - total) / 2;
    for (m, path) in members.iter().take(4).enumerate() {
        let ic = cached_icon(&wide(path), px);
        if !ic.is_null() {
            let (mc, mr) = ((m % 2) as i32, (m / 2) as i32);
            draw_icon(dc, ic, (bx + mc * (mini + gap)) as f32, (by + mr * (mini + gap)) as f32, mini as f32, 0.0);
        }
    }
}

unsafe fn draw_metro_tile_label(dc: HDC, rc: RECT, label: &str, col: u32, f_small: HFONT) {
    SelectObject(dc, f_small);
    let tr = RECT { left: rc.left + sc(10), top: rc.bottom - sc(26), right: rc.right - sc(8), bottom: rc.bottom - sc(6) };
    text(dc, label, tr, col, DT_LEFT | DT_BOTTOM | DT_END_ELLIPSIS);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn paint_all_apps_body(
    dc: HDC,
    w: i32,
    vp_top: i32,
    vp_bot: i32,
    sy: i32,
    entries: &[(usize, String)],
    f: &[usize],
    apps: &[AppEntry],
    search_mode: bool,
    chosen: bool,
    sel: usize,
    over: Option<Act>,
    mp: &MetroPalette,
    f_txt: HFONT,
    f_semi: HFONT,
) {
    if entries.is_empty() {
        let m = side_margin(w);
        SelectObject(dc, f_txt);
        text(dc, t!("Приложения не найдены", "No apps found", ar: "لم يتم العثور على تطبيقات", ja: "アプリが見つかりません", pt: "Nenhum app encontrado", zh: "未找到应用", cs: "Nebyly nalezeny žádné aplikace", es: "No se encontraron aplicaciones", de: "Keine Apps gefunden", fr: "Aucune application trouvée", tr: "Uygulama bulunamadı", tw: "找不到應用程式", ko: "앱을 찾을 수 없습니다", uk: "Програми не знайдено", pl: "Nie znaleziono aplikacji"), r(m, vp_top + 12, w - m, vp_top + 48), mp.dim, DT_LEFT);
        return;
    }
    let (nodes, _) = layout_all_apps(w, entries, search_mode);
    let icon_px = sc(24);
    for node in nodes {
        match node {
            AllAppsNode::Letter { label, rc } => {
                let shifted = rc.shifted_y(vp_top - sy);
                if shifted.clip_y(vp_top, vp_bot).is_none() {
                    continue;
                }
                let prc = shifted.to_phys();
                fill(dc, prc, mp.accent, 0);
                SelectObject(dc, f_semi);
                text(dc, &label, prc, mp.on_accent, DT_CENTER | DT_VCENTER);
            }
            AllAppsNode::App { filtered_idx, slot, rc } => {
                let shifted = rc.shifted_y(vp_top - sy);
                if shifted.clip_y(vp_top, vp_bot).is_none() {
                    continue;
                }
                let Some(app) = f.get(filtered_idx).and_then(|&ai| apps.get(ai)) else { continue };
                let prc = shifted.to_phys();
                let is_sel = (chosen || search_mode) && sel == slot;
                let is_hot = over == Some(Act::App(filtered_idx));
                if is_sel {
                    fill(dc, prc, mp.accent, 0);
                } else if is_hot {
                    fill(dc, prc, mix(mp.bg, mp.text, 0.12), 0);
                }
                let ic = cached_icon(&app.path, icon_px);
                if !ic.is_null() {
                    let iy = prc.top + (prc.bottom - prc.top - icon_px) / 2;
                    draw_icon(dc, ic, (prc.left + sc(8)) as f32, iy as f32, icon_px as f32, 0.0);
                }
                SelectObject(dc, f_txt);
                let fg = if is_sel { mp.on_accent } else { mp.text };
                text(dc, &app.name, RECT { left: prc.left + sc(42), top: prc.top, right: prc.right - sc(8), bottom: prc.bottom }, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            }
        }
    }
}
