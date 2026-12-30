//! What floats over the page: the bar at the bottom and the open drop-down list.

use super::*;

/// The floating bar at the bottom: a display change to confirm, a prompt, or a message.
pub(super) unsafe fn paint_bar(mem: HDC, a: &App, t: &Theme, cw: i32, ch: i32) {
    unsafe {
        let p = |v: i32| v * a.dpi / 96;
        let rd = |v: i32| if t.square { 0 } else { p(v) };
        let body = a.fonts[0];
        let (r, e) = bar(cw, ch, a.dpi);
        let rad = rd(14) * 2;
        if a.pending > 0 {
            shape(mem, r, winrust_common::style::pal().accent, rad);
            let msg = trf!("rust_settings.keep_this_mode_enter_keeps_it_esc_or_s_g", a.pending);
            text(mem, body, &msg, RECT { left: r.left + p(18), right: r.right - p(18), ..r }, t.on_accent, DT_LEFT);
        } else if let Some(pr) = &a.prompt {
            shape(mem, r, t.sep, rad);
            shape(mem, inset(r, 1), t.card, rad);
            shape(mem, inset(e, -p(2)), t.accent, rd(8) * 2);
            shape(mem, e, t.bg, rd(6) * 2);
            let ask = match pr {
                Prompt::HotName => tr!("rust_settings.hotspot_network_name_up_to_32_bytes").into(),
                Prompt::HotPass => tr!("rust_settings.new_hotspot_password_8_63_ascii_characte").into(),
                Prompt::NightSchedule => tr!("rust_settings.night_light_times_hh_mm_hh_mm_empty_off").into(),
                Prompt::Ssid => tr!("rust_settings.hidden_network_name").into(),
                Prompt::Proxy(false) => tr!("rust_settings.proxy_host_port_empty_remove").into(),
                Prompt::Proxy(true) => tr!("rust_settings.pac_script_address_empty_remove").into(),
                Prompt::Dns(_) => tr!("rust_settings.dns_primary_secondary_empty_dhcp").into(),
                Prompt::Ipv4(_) => tr!("rust_settings.ipv4_prefix_gateway_drops_connection_for").into(),
                Prompt::CtxCustom => tr!("rust_settings.ctx_custom_prompt").into(),
                Prompt::EapUser(n) => trf!("rust_settings.user_name_for_domain_name", n.ssid),
                Prompt::EapPass(n, _) => trf!("rust_settings.password_for", n.ssid),
                Prompt::Key(n, true) => trf!("rust_settings.password_for_empty_open", n.ssid),
                Prompt::Key(n, false) => trf!("rust_settings.password_for", n.ssid),
                Prompt::ThemeName(_) => t!("Название темы для сохранения", "Theme name to save", ar: "اسم السمة للحفظ", ja: "保存するテーマ名", pt: "Nome do tema para salvar", zh: "要保存的主题名称", cs: "Název motivu k uložení", es: "Nombre del tema para guardar", de: "Designname zum Speichern", fr: "Nom du thème à enregistrer", tr: "Kaydedilecek tema adı", tw: "要儲存的佈景主題名稱", ko: "저장할 테마 이름", uk: "Назва теми для збереження", pl: "Nazwa motywu do zapisania").into(),
                Prompt::ThemeImport => t!("Вставьте код WINRUST-LOOK-1", "Paste WINRUST-LOOK-1 code", ar: "الصق رمز WINRUST-LOOK-1", ja: "WINRUST-LOOK-1 コードを貼り付け", pt: "Cole o código WINRUST-LOOK-1", zh: "粘贴 WINRUST-LOOK-1 代码", cs: "Vložte kód WINRUST-LOOK-1", es: "Pega el código WINRUST-LOOK-1", de: "WINRUST-LOOK-1-Code einfügen", fr: "Collez le code WINRUST-LOOK-1", tr: "WINRUST-LOOK-1 kodunu yapıştırın", tw: "貼上 WINRUST-LOOK-1 代碼", ko: "WINRUST-LOOK-1 코드 붙여넣기", uk: "Вставте код WINRUST-LOOK-1", pl: "Wklej kod WINRUST-LOOK-1").into(),
            };
            let mut label = RECT { left: r.left + p(18), right: e.left - p(14), ..r };
            if matches!(pr, Prompt::Ipv4(_) | Prompt::CtxCustom) || matches!((pr, &a.msg), (Prompt::Dns(_), Some(_))) {
                use winrust_common::dwrite::{draw_text, measure_text};
                label.top += p(4);
                label.bottom -= p(4);
                let shown = a.msg.as_deref().unwrap_or(&ask);
                let color = if a.msg.is_some() { winrust_common::style::BAD } else { t.fg };
                let flags = DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS;
                SetBkMode(mem, TRANSPARENT as _);
                // A narrow window may need the smaller hint font to fit wrapped prompt text or errors beside the edit.
                for font in [body, a.fonts[3]] {
                    SelectObject(mem, font as _);
                    let h = measure_text(mem, shown, label.right - label.left, flags).1;
                    if h <= label.bottom - label.top {
                        label.top += (label.bottom - label.top - h) / 2;
                        break;
                    }
                }
                draw_text(mem, shown, label, color, flags);
            } else {
                text(mem, body, a.msg.as_deref().unwrap_or(&ask), label, if a.msg.is_some() { winrust_common::style::BAD } else { t.fg }, DT_LEFT);
            }
        } else if let Some(m) = &a.msg {
            shape(mem, r, t.sep, rad);
            shape(mem, inset(r, 1), t.card, rad);
            let dot = p(8);
            let cy = (r.top + r.bottom) / 2;
            shape(mem, RECT { left: r.left + p(18), top: cy - dot / 2, right: r.left + p(18) + dot, bottom: cy + dot / 2 }, if a.connecting.is_some() { t.accent } else { t.dim }, rd(dot));
            text(mem, body, m, RECT { left: r.left + p(36), right: r.right - p(18), ..r }, t.fg, DT_LEFT);
        }
    }
}

/// The open drop-down list: unfolds away from its row, items fade in, the current value has a check mark.
pub(super) unsafe fn paint_pick(mem: HDC, a: &App, t: &Theme, cw: i32, ch: i32) {
    unsafe {
        let p = |v: i32| v * a.dpi / 96;
        let rd = |v: i32| if t.square { 0 } else { p(v) };
        if let (Some((pr, n, down)), Some(pk)) = (pick_geom(a, cw, ch), a.pick.as_ref()) {
            let k = if winrust_common::motion::enabled() {
                let k = (pk.t0.elapsed().as_secs_f32() / 0.18).min(1.0);
                k * k * (3.0 - 2.0 * k)
            } else {
                1.0 // animation effects off: the list is open whole from its first frame
            };
            let hh = ((pr.bottom - pr.top) as f32 * (0.35 + 0.65 * k)) as i32;
            let r = if down { RECT { bottom: pr.top + hh, ..pr } } else { RECT { top: pr.bottom - hh, ..pr } };
            let rad = rd(12) * 2;
            glass::with_canvas(mem, |g| {
                for n in [5, 3, 1] {
                    // a soft shadow, a little lower than the list
                    let s = inset(r, -p(n));
                    glass::fill_rounded_on(g, RECT { top: s.top + p(3), bottom: s.bottom + p(3), ..s }, 0, if t.light { 0.05 } else { 0.13 }, if t.square { 0 } else { rad + 2 * p(n) });
                }
            });
            shape(mem, r, t.sep, rad);
            shape(mem, inset(r, 1), t.card, rad);
            let saved = SaveDC(mem);
            IntersectClipRect(mem, r.left, r.top + p(2), r.right, r.bottom - p(2));
            let off = if down { 0 } else { r.top - pr.top }; // unfolding upward: the items ride with the top edge
            let mut ink = Ink::new(RECT { top: r.top + p(2), bottom: r.bottom - p(2), ..r }, 1.0);
            for j in 0..n {
                let idx = pk.top + j;
                let ir = RECT { left: pr.left + p(6), top: pr.top + off + p(6 + PICK_ROW * j as i32), right: pr.right - p(6), bottom: pr.top + off + p(6 + PICK_ROW * (j as i32 + 1)) };
                let tone = |c: u32| mix(t.card, c, k);
                if pk.hover == Some(idx) {
                    shape(mem, ir, tone(t.hover), rd(8) * 2);
                }
                let sel = pk.cur == Some(idx);
                ink.body(14.5, &pk.items[idx], RECT { left: ir.left + p(12), right: ir.right - p(36), ..ir }, tone(if sel { t.accent } else { t.fg }), DT_LEFT);
                if sel {
                    ink.icon(13.0, "\u{E73E}", RECT { right: ir.right - p(12), ..ir }, tone(t.accent), DT_RIGHT);
                }
            }
            // a thin scroll thumb when not everything fits
            let total = pk.items.len();
            if total > n {
                let (th, tt) = (r.bottom - r.top - p(16), r.top + p(8));
                let (a0, a1) = (tt + th * pk.top as i32 / total as i32, tt + th * (pk.top + n) as i32 / total as i32);
                shape(mem, RECT { left: r.right - p(6), top: a0, right: r.right - p(3), bottom: a1 }, mix(t.card, t.dim, 0.6 * k), rd(3) * 2);
            }
            RestoreDC(mem, saved);
            ink.flush(mem, r, a);
        }
    }
}
