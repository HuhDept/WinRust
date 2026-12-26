//! Win+. / Win+; without Explorer (#581): borderless Windows 11 Fluent emoji & symbol picker.
//! Captures the foreground window, anchors near the caret (falling back to cursor), and injects the picked
//! UTF-16 code units via `SendInput(KEYEVENTF_UNICODE)` without touching the clipboard.
use super::*;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, FillRect, HBITMAP, SelectObject,
};

#[path = "emoji_data.rs"]
mod emoji_data;
use emoji_data::EMOJIS;
#[path = "emoji_tw.rs"]
mod emoji_tw;
use emoji_tw::{EMOJIS_TW, SYMBOLS_TW};

mod font;
mod input;
mod kaomoji;
mod keys;
mod open;
mod recent;
mod state;
mod symbols;
pub(crate) mod tabs;
use state::*;
use symbols::SYMBOLS;
use kaomoji::{KAOMOJI, KAOMOJI_CATS, cat_name};
use tabs::Tab;
pub(crate) use open::show_tab;
pub use keys::{forward_key, is_open, wants_key};
pub use open::show;
pub use state::close_picker as close;

fn labels_tw(mode: Tab) -> &'static [(&'static str, &'static str, &'static str)] {
    match mode { Tab::Symbols => SYMBOLS_TW, Tab::Emoji => EMOJIS_TW, _ => &[] }
}

const W_DP: i32 = 356; // as wide as the clipboard, which is another tab
const H_DP: i32 = 428;
const COLS: usize = 7;
const MRU_CAP: usize = 14;

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub ch: &'static str,
    pub name: &'static str,
    pub kw: &'static str,
    pub cat: u8,
}

const CATS: [(&str, &str); 10] = [
    ("🕘", "Most recently used"),
    ("😀", "Smileys & emotion"),
    ("👍", "People & body"),
    ("🦊", "Animals & nature"),
    ("🍕", "Food & drink"),
    ("🚀", "Travel & places"),
    ("⚽", "Activities"),
    ("💻", "Objects"),
    ("✨", "Symbols"),
    ("🏁", "Flags"),
];


unsafe fn paint(hw: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hw, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(hw, &mut rc);
    let (w, h) = (rc.right, rc.bottom);

    let mem = CreateCompatibleDC(hdc);
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bmp: HBITMAP = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let ob = SelectObject(mem, bmp as _);
    SetBkMode(mem, TRANSPARENT as i32);

    let p = pal();
    let bg_br = CreateSolidBrush(p.bg);
    FillRect(mem, &rc, bg_br);
    DeleteObject(bg_br as _);

    let f_ui = make_font(sc(12), ui_face(), 400);
    let f_sec = make_font(sc(11), ui_face(), 600);
    let f_sym = make_font(sc(16), ui_face(), 500);
    let f_emoji = make_font(sc(20), "Segoe UI Emoji", 400);
    let f_tab = make_font(sc(14), "Segoe UI Emoji", 400);

    HITS.with_borrow_mut(|v| v.clear());
    let push_hit = |r: RECT, hit: Hit| {
        HITS.with_borrow_mut(|v| v.push((r, hit)));
    };

    let hov = HOVER.get();
    let mode = MODE.get();
    let (sym_mode, kaomoji, cat, cols) = (mode == Tab::Symbols, mode == Tab::Kaomoji, cat(), cols(mode));
    let sel = SEL.get();
    let scroll = SCROLL.get();

    // Drag grip pill + Close button
    let grip = RECT { left: (w - sc(36)) / 2, top: sc(8), right: (w + sc(36)) / 2, bottom: sc(12) };
    fill(mem, grip, mix(p.bg, p.dim, 0.55), sc(4));
    push_hit(RECT { left: 0, top: 0, right: w - sc(36), bottom: sc(20) }, Hit::Grip);

    let close_r = RECT { left: w - sc(32), top: sc(6), right: w - sc(8), bottom: sc(28) };
    if hov == Some(Hit::Close) {
        fill(mem, close_r, p.hover, sc(6));
    }
    SelectObject(mem, f_ui as _);
    text(mem, "✕", close_r, p.dim, DT_CENTER);
    push_hit(close_r, Hit::Close);

    let mut color_draws: Vec<(&str, RECT, bool, u32)> = Vec::new();

    tabs::paint_tabs(mem, w, mode, match hov { Some(Hit::Tab(t)) => Some(t), _ => None });
    for (r, t) in tabs::rects(w) { push_hit(r, Hit::Tab(t)); }

    // WinUI 3 Search Box (subtle hairline + 2px accent bottom stroke + caret/selection)
    let sr = RECT { left: sc(12), top: sc(58), right: w - sc(12), bottom: sc(88) };
    fill(mem, sr, mix(p.bg, p.text, 0.06), sc(6));
    let accent_line = RECT { left: sr.left + sc(2), top: sr.bottom - sc(2), right: sr.right - sc(2), bottom: sr.bottom };
    fill(mem, accent_line, p.accent, sc(2));
    push_hit(sr, Hit::Search);
    SelectObject(mem, f_ui as _);
    let sel_all = SEL_ALL.get();
    QUERY.with_borrow(|q| {
        let txt_r = RECT { left: sr.left + sc(10), top: sr.top, right: sr.right - sc(28), bottom: sr.bottom - sc(2) };
        let caret_top = sr.top + sc(6);
        let caret_bot = sr.bottom - sc(7);
        if q.is_empty() {
            let ph = if kaomoji { t!("Поиск каомодзи", "Search kaomoji", uk: "Пошук каомоджі", tw: "搜尋顏文字", de: "Kaomoji suchen", fr: "Rechercher un kaomoji", es: "Buscar kaomoji", pl: "Szukaj kaomoji") } else if sym_mode { t!("Поиск символов", "Search symbols", ar: "البحث في الرموز", zh: "搜索符号", es: "Buscar símbolos", tw: "搜尋符號", uk: "Пошук символів", fr: "Rechercher un symbole", de: "Symbole suchen", tr: "Simge ara", pl: "Szukaj symboli") } else { t!("Поиск эмодзи", "Search emoji", ar: "البحث في الرموز التعبيرية", zh: "搜索表情", es: "Buscar emoji", tw: "搜尋表情符號", uk: "Пошук емодзі", fr: "Rechercher un emoji", de: "Emoji suchen", tr: "Emoji ara", pl: "Szukaj emoji") };
            text(mem, ph, txt_r, p.dim, DT_LEFT);
            fill(mem, RECT { left: txt_r.left, top: caret_top, right: txt_r.left + sc(1).max(1), bottom: caret_bot }, p.text, 0);
        } else {
            let tw = text_size(mem, f_ui, q).0.min((txt_r.right - txt_r.left).max(0));
            if sel_all {
                fill(mem, RECT { left: txt_r.left - sc(1), top: caret_top - sc(1), right: txt_r.left + tw + sc(1), bottom: caret_bot + sc(1) }, mix(p.bg, p.accent, 0.45), sc(3));
            }
            text(mem, q, txt_r, p.text, DT_LEFT);
            if !sel_all {
                let cx = (txt_r.left + tw + sc(1)).min(txt_r.right - sc(1));
                fill(mem, RECT { left: cx, top: caret_top, right: cx + sc(1).max(1), bottom: caret_bot }, p.text, 0);
            }
        }
    });
    text(mem, "⌕", RECT { left: sr.right - sc(24), top: sr.top, right: sr.right - sc(6), bottom: sr.bottom }, p.dim, DT_CENTER);

    // Content area
    let mut y = sc(98);
    let status_h = sc(20);
    let strip_top = if sym_mode { h } else { h - sc(40) };
    let footer_top = strip_top - status_h;
    let pad_x = sc(12);
    let cell_w = (w - pad_x * 2) / COLS as i32; // of the emoji used last; the grid has its own
    let cell_h = sc(38);
    let query_empty = QUERY.with_borrow(|q| q.is_empty());

    if mode == Tab::Emoji && query_empty && cat != 0 {
        SelectObject(mem, f_sec as _);
        text(mem, t!("Недавно использованные", "Most recently used", ar: "الأحدث استخدامًا", zh: "最近使用", es: "Usados recientemente", tw: "最近使用", uk: "Нещодавно використані", fr: "Utilisés récemment", de: "Zuletzt verwendet", tr: "Son kullanılanlar", pl: "Ostatnio używane"), RECT { left: pad_x + sc(4), top: y, right: w - pad_x, bottom: y + sc(18) }, p.dim, DT_LEFT);
        y += sc(20);
        MRU.with_borrow(|mru| {
            for (i, ch) in mru.iter().take(COLS).enumerate() {
                let cx = pad_x + i as i32 * cell_w;
                let cr = RECT { left: cx, top: y, right: cx + cell_w, bottom: y + cell_h };
                if hov == Some(Hit::Quick(i)) {
                    fill(mem, cr, p.hover, sc(6));
                }
                color_draws.push((ch, cr, false, p.text));
                push_hit(cr, Hit::Quick(i));
            }
        });
        y += cell_h + sc(8);
    }

    let sec_title = if !query_empty {
        t!("Результаты поиска", "Search results", ar: "نتائج البحث", zh: "搜索结果", es: "Resultados de la búsqueda", tw: "搜尋結果", uk: "Результати пошуку", fr: "Résultats de la recherche", de: "Suchergebnisse", tr: "Arama sonuçları", pl: "Wyniki wyszukiwania")
    } else if sym_mode {
        t!("Общая пунктуация и символы", "General punctuation & symbols", ar: "علامات الترقيم والرموز العامة", zh: "常用标点与符号", es: "Puntuación y símbolos generales", tw: "常用標點與符號", uk: "Загальна пунктуація та символи", fr: "Ponctuation générale et symboles", de: "Allgemeine Satzzeichen und Symbole", tr: "Genel noktalama ve simgeler", pl: "Interpunkcja i symbole ogólne")
    } else if kaomoji {
        cat_name(cat)
    } else {
        let category = CATS[cat as usize].1;
        winrust_common::tables::extra(category, category)
    };
    SelectObject(mem, f_sec as _);
    text(mem, sec_title, RECT { left: pad_x + sc(4), top: y, right: w - pad_x, bottom: y + sc(18) }, p.dim, DT_LEFT);
    y += sc(20);

    let items = current_items();
    let max_rows = ((footer_top - y) / cell_h).max(1) as usize;
    VISIBLE_ROWS.set(max_rows);
    let (start_idx, cell_w) = (scroll * cols, (w - pad_x * 2) / cols as i32);
    SelectObject(mem, if kaomoji { f_ui } else if sym_mode { f_sym } else { f_emoji } as _);
    if items.is_empty() {
        SelectObject(mem, f_ui as _);
        text(mem, t!("Ничего не найдено", "No results", ar: "لا توجد نتائج", zh: "未找到匹配项", es: "Sin resultados", tw: "找不到符合的項目", uk: "Немає результатів", fr: "Aucun résultat", de: "Keine Ergebnisse", tr: "Sonuç yok", pl: "Brak wyników"), RECT { left: pad_x, top: y + sc(16), right: w - pad_x, bottom: y + sc(44) }, p.dim, DT_CENTER);
    } else {
        for (slot, ch) in items.iter().skip(start_idx).take(max_rows * cols).enumerate() {
            let idx = start_idx + slot;
            let row = slot / cols;
            let col = slot % cols;
            let cx = pad_x + col as i32 * cell_w;
            let cy = y + row as i32 * cell_h;
            let cr = RECT { left: cx, top: cy, right: cx + cell_w, bottom: cy + cell_h };
            if idx == sel || hov == Some(Hit::Pick(idx)) {
                fill(mem, cr, p.hover, sc(6));
            }
            if mode != Tab::Emoji {
                text(mem, ch, cr, p.text, DT_CENTER);
            } else {
                color_draws.push((ch, cr, false, p.text));
            }
            push_hit(cr, Hit::Pick(idx));
        }
    }

    // Subtle 1-line hovered/selected name readout (especially helpful for Windows 2-letter flag codes)
    let active_ch = match hov {
        Some(Hit::Quick(i)) => MRU.with_borrow(|m| m.get(i).copied()),
        Some(Hit::Pick(i)) => items.get(i).copied(),
        _ => items.get(sel).copied(),
    };
    if let Some(ch) = active_ch {
        let label = entry_name(mode, ch);
        if !label.is_empty() {
            SelectObject(mem, f_sec as _);
            text(mem, label, RECT { left: pad_x + sc(4), top: footer_top, right: w - pad_x, bottom: strip_top }, p.dim, DT_LEFT);
        }
    }

    // Bottom category strip (Emoji mode)
    if !sym_mode {
        let strip = RECT { left: 0, top: strip_top, right: w, bottom: h };
        fill(mem, strip, mix(p.bg, p.text, 0.03), 0);
        let icons: Vec<&str> = if kaomoji { KAOMOJI_CATS.to_vec() } else { CATS.iter().map(|c| c.0).collect() };
        let cw = (w - sc(16)) / icons.len() as i32;
        SelectObject(mem, if kaomoji { f_ui } else { f_tab } as _);
        for (i, icon) in icons.into_iter().enumerate() {
            let ci = i as u8;
            let r = RECT { left: sc(8) + i as i32 * cw, top: strip_top + sc(4), right: sc(8) + (i as i32 + 1) * cw, bottom: h - sc(4) };
            let active = query_empty && cat == ci;
            if hov == Some(Hit::Cat(ci)) {
                fill(mem, r, p.hover, sc(6));
            }
            let col = if active { p.text } else { p.dim };
            if kaomoji { text(mem, icon, r, col, DT_CENTER) } else { color_draws.push((icon, r, true, col)) }
            if active {
                let pill = RECT { left: (r.left + r.right) / 2 - sc(8), top: r.bottom - sc(3), right: (r.left + r.right) / 2 + sc(8), bottom: r.bottom };
                fill(mem, pill, p.accent, sc(3));
            }
            push_hit(r, Hit::Cat(ci));
        }
    }

    if !draw_color_emojis(mem, &rc, &color_draws) {
        for &(ch, r, is_tab, col) in &color_draws {
            SelectObject(mem, if is_tab { f_tab } else { f_emoji } as _);
            text(mem, ch, r, col, DT_CENTER);
        }
    }

    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, ob);
    DeleteObject(bmp as _);
    DeleteDC(mem);
    for f in [f_ui, f_sec, f_sym, f_emoji, f_tab] {
        DeleteObject(f as _);
    }
    EndPaint(hw, &ps);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_matches_keywords_and_names() {
        let mru = ["🔥", "👍"];
        let r = filter_items(Tab::Emoji, 1, "crab", &mru);
        assert_eq!(r, vec!["🦀"]);
        assert_eq!(filter_items(Tab::Emoji, 0, "", &mru), vec!["🔥", "👍"]);
        assert!(filter_items(Tab::Symbols, 0, "arrow", &mru).contains(&"→"));
    }

    #[test]
    fn kaomoji_and_ascii_are_grouped_and_searched() {
        assert!(filter_items(Tab::Kaomoji, 0, "", &[]).iter().all(|ch| ch.is_ascii()), "the first group is plain ASCII");
        for cat in 0..KAOMOJI_CATS.len() as u8 { assert!(!filter_items(Tab::Kaomoji, cat, "", &["🔥"]).is_empty(), "{cat}"); }
        assert_eq!(filter_items(Tab::Kaomoji, 0, "shrug", &[]), vec![r"¯\_(ツ)_/¯"]);
        assert_eq!(arrow(VK_DOWN, 1, 0, 5, 24, cols(Tab::Kaomoji)), (4, 0));
    }

    #[test]
    fn the_words_of_a_search_match_in_any_order() {
        for q in ["red heart", "heart red", "  Red   HEART "] {
            assert_eq!(filter_items(Tab::Emoji, 1, q, &[]), vec!["❤\u{FE0F}"], "{q}");
        }
        assert!(filter_items(Tab::Emoji, 1, "heart eyes", &[]).contains(&"😍"));
        assert!(filter_items(Tab::Emoji, 1, "heart pizza", &[]).is_empty());
    }

    #[test]
    fn traditional_chinese_labels_match_and_keep_english_search() {
        for (items, labels) in [(EMOJIS, EMOJIS_TW), (SYMBOLS, SYMBOLS_TW)] {
            assert_eq!(items.len(), labels.len());
            for (item, label) in items.iter().zip(labels) {
                assert_eq!(item.ch, label.0);
                assert!(!label.1.is_empty());
            }
        }
        assert!(filter_localized(Tab::Emoji, 0, "螃蟹", &[], true).contains(&"🦀"));
        assert!(filter_localized(Tab::Emoji, 0, "crab", &[], true).contains(&"🦀"));
        assert!(filter_localized(Tab::Emoji, 0, "螃蟹", &[], false).is_empty());
        assert!(filter_localized(Tab::Symbols, 0, "箭頭", &[], true).contains(&"→"));
    }

    #[test]
    fn mru_dedupes_and_caps() {
        let mut v = vec!["🔥", "👍", "😂"];
        push_mru(&mut v, "👍");
        assert_eq!(v, vec!["👍", "🔥", "😂"]);
        for i in 0..EMOJIS.len().min(20) {
            push_mru(&mut v, EMOJIS[i].ch);
        }
        assert_eq!(v.len(), MRU_CAP);
    }

    #[test]
    fn an_arrow_key_keeps_the_selected_emoji_in_view() {
        // seven to a row, five rows on screen: key, (selection, first row) before and after
        for (key, from, to) in [
            (VK_RIGHT, (34, 0), (35, 1)), // past the last visible row
            (VK_RIGHT, (33, 0), (34, 0)),
            (VK_LEFT, (7, 3), (6, 0)),    // the wheel had scrolled below the selection
            (VK_UP, (42, 0), (35, 1)),    // the wheel had scrolled above it
            (VK_DOWN, (14, 6), (21, 3)),
            (VK_DOWN, (28, 0), (35, 1)),
        ] {
            assert_eq!(arrow(key, from.0, from.1, 5, 200, COLS), to, "key {key:#x} from {from:?}");
        }
    }

    #[test]
    fn utf16_inputs_handles_surrogate_pairs() {
        let inputs = utf16_inputs("🦀"); // U+1F980 -> 2 UTF-16 code units -> 4 key events
        assert_eq!(inputs.len(), 4);
        assert_eq!(unsafe { inputs[0].Anonymous.ki.dwFlags }, KEYEVENTF_UNICODE);
        assert_eq!(unsafe { inputs[1].Anonymous.ki.dwFlags }, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }

    #[test]
    fn clamp_to_work_area_stays_on_screen() {
        let work = RECT { left: 0, top: 40, right: 1920, bottom: 1080 };
        assert_eq!(clamp_to_work(1850, 900, 340, 412, work), (1572, 660));
        assert_eq!(clamp_to_work(-20, 0, 340, 412, work), (8, 48));
    }
}
