//! Optional symbols beside labels. Leave the shell's rectangles and hit tests untouched.
use super::*;
mod symbols;

/// A leading glyph must never introduce an ellipsis. Use the actual label width
/// in the current font, including localized labels and accelerator handling.
fn slots(area: RECT, width: i32, side: i32, center: bool) -> Option<(RECT, RECT)> {
    let side = side.min(area.bottom - area.top - 2);
    if side < 8 || width <= 0 { return None; }
    let gap = (side / 3).max(2);
    let spare = area.right - area.left - width - gap - side;
    if spare < 2 { return None; }
    let left = area.left + if center { spare / 2 } else { 0 };
    let top = area.top + (area.bottom - area.top - side) / 2;
    let icon = RECT { left, top, right: left + side, bottom: top + side };
    let caption = RECT { left: area.left + side + gap, ..area };
    Some((icon, caption))
}

pub(crate) unsafe fn prefix(dc: HDC, area: RECT, width: i32, side: i32, center: bool, icon: &str, color: u32) -> RECT {
    if !icon.is_empty() && let Some((mark, caption)) = slots(area, width, side, center) {
        if !symbols::draw(dc, mark, icon, color) { atmos::unified::glyph(dc, mark, icon, color); }
        return caption;
    }
    area
}

pub(crate) unsafe fn width(dc: HDC, label: &[u16], flags: u32) -> i32 {
    let len = label.iter().position(|&x| x == 0).unwrap_or(label.len());
    let mut bounds = RECT::default();
    DrawTextW(dc, label.as_ptr(), len as i32, &mut bounds, DT_CALCRECT | DT_SINGLELINE | flags);
    bounds.right
}

// Windows localizes these titles independently of WinRust. Never assume a page's
// identity from its index: shell extensions may add, remove or reorder pages.
fn tab_symbol(name: &str) -> &'static str {
    let name = name.split("(&").next().unwrap_or(name).replace('&', "");
    match name.trim().to_lowercase().as_str() {
        "общие" | "general" | "allgemein" | "général" | "geral" | "загальні" | "常规" | "一般" | "全般" | "일반" | "genel" | "ogólne" => "\u{E946}",
        "доступ" | "настройка доступа" | "общий доступ" | "sharing" | "freigabe" | "partage" | "compartir" | "compartilhamento" | "спільний доступ" | "共享" | "共有" | "공유" => "\u{E72D}",
        "безопасность" | "security" | "sicherheit" | "sécurité" | "seguridad" | "segurança" | "безпека" | "安全" | "セキュリティ" | "보안" => "\u{E72E}",
        "подробно" | "сведения" | "details" | "détails" | "detalles" | "detalhes" | "докладно" | "详细信息" | "詳細" | "자세히" => "\u{E8A1}",
        "предыдущие версии" | "previous versions" | "vorgängerversionen" | "versions précédentes" | "以前のバージョン" => "\u{E81C}",
        "настройка" | "customize" | "anpassen" | "personnaliser" | "personalizar" | "カスタマイズ" => "\u{E713}",
        "ярлык" | "shortcut" | "verknüpfung" | "raccourci" | "acceso directo" | "ショートカット" => "\u{E71B}",
        "совместимость" | "compatibility" | "kompatibilität" | "compatibilité" | "compatibilidad" | "互換性" => "\u{E7F4}",
        "расположение" | "location" | "pfad" | "emplacement" | "ubicación" | "場所" => "\u{E8B7}",
        "оборудование" | "hardware" | "matériel" | "ハードウェア" => "\u{EDA2}",
        "сервис" | "инструменты" | "tools" | "werkzeuge" | "outils" | "herramientas" | "ツール" => "\u{E90F}",
        "квота" | "квоты" | "quota" | "kontingent" | "cuota" | "クォータ" => "\u{E9D2}",
        "цифровые подписи" | "цифровая подпись" | "digital signatures" | "digitale signaturen" | "signatures numériques" | "デジタル署名" => "\u{E8D7}",
        "readyboost" => "\u{E945}",
        "веб-документ" | "web document" => "\u{E774}",
        "архив" | "archive" => "\u{E7B8}",
        _ => "",
    }
}

pub(super) fn known(title:&[u16])->bool {
    let n=title.iter().position(|&x| x==0).unwrap_or(title.len());
    !tab_symbol(&String::from_utf16_lossy(&title[..n])).is_empty()
}

pub(super) unsafe fn tab(dc: HDC, r: RECT, title: &[u16], dpi: i32, color: u32) -> RECT {
    let len = title.iter().position(|&x| x == 0).unwrap_or(title.len());
    let icon = tab_symbol(&String::from_utf16_lossy(&title[..len]));
    if icon.is_empty() { return r; }
    let width = width(dc, title, DT_HIDEPREFIX);
    // Narrow file sheets pack five tabs into a single row. Keep the
    // native text legible even when only a compact symbol fits.
    for dip in [13, 12, 10, 9, 8] {
        let side = ((dip*dpi + 48)/96).max(9);
        if let Some((mark, caption)) = slots(r, width, side, true) {
            if !symbols::draw(dc, mark, icon, color) { atmos::unified::glyph(dc, mark, icon, color); }
            return caption;
        }
    }
    r
}

pub(super) unsafe fn command(dc: HDC, area: RECT, id: usize, title: &[u16], flags: u32, color: u32) -> RECT {
    let glyph = match id {
        1 => "\u{E73E}", // OK
        2 => "\u{E711}", // Cancel
        0x3021 => "\u{E74E}", // Apply
        _ => return area,
    };
    let mut r = area;
    InflateRect(&mut r, -((area.bottom-area.top)/7).max(2), 0);
    let text = prefix(dc, r, width(dc, title, flags), (area.bottom-area.top)/2, true, glyph, color);
    if text.left == r.left { area } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn symbols_never_shrink_a_long_caption_or_move_the_label_group_off_center() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let px = |n: i32| (n*dpi + 48)/96;
            let area = RECT { left: px(3), top: px(2), right: px(80), bottom: px(26) };
            let (icon, label) = slots(area, px(43), px(14), true).unwrap();
            let text_x = label.left + (label.right - label.left - px(43))/2;
            assert!(icon.left >= area.left && icon.right < text_x);
            assert!((icon.left + text_x + px(43) - area.left - area.right).abs() <= 1);
            assert!(slots(area, px(66), px(14), true).is_none());
        }
    }

    #[test]
    fn tabs_keep_native_titles_and_no_unknown_extension_is_guessed() {
        assert_eq!(tab_symbol("Бе&зопасность"), tab_symbol("Security"));
        assert_ne!(tab_symbol("Общие"), tab_symbol("Безопасность"));
        assert_eq!(tab_symbol("全般(&G)"), tab_symbol("General"));
        for (en, ru) in [("Digital Signatures", "Цифровые подписи"), ("Tools","Сервис"), ("Quota","Квота")] {
            assert!(!tab_symbol(en).is_empty());
            assert_eq!(tab_symbol(en), tab_symbol(ru));
        }
        assert!(tab_symbol("Third-party page").is_empty());
    }
}
