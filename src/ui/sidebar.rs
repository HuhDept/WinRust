//! Right-hand tabbed Fluent sidebar: Shell & Tools, Apps, Cleanup.
use super::*;

pub(crate) fn active_tab() -> Tab {
    Tab::from_index(ACTIVE_TAB.get())
}

pub(crate) fn tab_plugins(tab: Tab) -> Vec<usize> {
    let mut items: Vec<usize> = rows().filter(|&i| tab_of(PLUGINS[i].name) == tab).collect();
    items.sort_by_key(|&i| tab_order(PLUGINS[i].name));
    items
}

pub(crate) fn tab_at(inside: impl Fn(Box4) -> bool) -> Option<Tab> {
    ALL_TABS.into_iter().find(|&t| inside(tab_box(t)))
}

pub(crate) fn card_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    tab_plugins(active_tab()).into_iter().enumerate().find(|&(slot, _)| inside(card_box(slot))).map(|(_, i)| i)
}

pub(crate) fn gear_at(inside: impl Fn(Box4) -> bool) -> Option<usize> {
    tab_plugins(active_tab())
        .into_iter()
        .enumerate()
        .find(|&(slot, i)| PLUGINS[i].settings && inside(card_gear_box(slot)))
        .map(|(_, i)| i)
}

pub(crate) fn wt_pill_box_current() -> Option<Box4> {
    if active_tab() != Tab::Apps {
        return None;
    }
    let slot = tab_plugins(Tab::Apps).into_iter().position(|i| PLUGINS[i].name == "wintools")?;
    Some(card_wt_pill_box(slot))
}

fn tab_label(tab: Tab) -> &'static str {
    match tab {
        Tab::Shell => t!(
            "Оболочка", "Shell & Tools",
            ar: "الواجهة والأدوات", ja: "シェルとツール", pt: "Shell e ferramentas", zh: "外壳与工具",
            cs: "Shell a nástroje", es: "Shell y herramientas", de: "Shell & Tools", fr: "Shell et outils",
            tr: "Kabuk ve araçlar", tw: "殼層與工具", ko: "셸 및 도구", uk: "Оболонка", pl: "Powłoka i narzędzia"
        ),
        Tab::Apps => t!(
            "Программы", "Apps",
            ar: "التطبيقات", ja: "アプリ", pt: "Aplicativos", zh: "应用",
            cs: "Aplikace", es: "Aplicaciones", de: "Apps", fr: "Applications",
            tr: "Uygulamalar", tw: "應用程式", ko: "앱", uk: "Програми", pl: "Aplikacje"
        ),
        Tab::Cleanup => t!(
            "Очистка", "Cleanup",
            ar: "التنظيف", ja: "クリーンアップ", pt: "Limpeza", zh: "清理",
            cs: "Vyčištění", es: "Limpieza", de: "Bereinigung", fr: "Nettoyage",
            tr: "Temizlik", tw: "清理", ko: "정리", uk: "Очищення", pl: "Czyszczenie"
        ),
    }
}

pub(crate) unsafe fn paint(ui: &Ui, s: &State, hover: Option<usize>) {
    let cur = active_tab();
    // Unified segmented dark tab bar
    ui.round(TAB_BAR, 8.0, CARD, CARD_LINE);
    for tab in ALL_TABS {
        let b = tab_box(tab);
        let id = ID_TAB + tab as usize;
        let is_cur = tab == cur;
        let hot = hover == Some(id);
        if is_cur {
            ui.round(b, 6.0, CARD_HOT, CARD_HOT);
            ui.shape([b[0] + 10.0, b[3] - 2.5, b[2] - 10.0, b[3]], 1.2, argb(ACCENT, 255));
        } else if hot {
            ui.round(b, 6.0, rgb(40, 40, 44), rgb(40, 40, 44));
        }
        let fg = if is_cur || hot { TEXT } else { DIM };
        ui.text(tab_label(tab), [b[0] + 6.0, b[1], b[2] - 6.0, b[3] - 2.0], 12.5, 600, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let has_stale = s.upd && tab_plugins(tab).into_iter().any(|i| STALE[i].load(Relaxed));
        if has_stale {
            ui.shape([b[2] - 10.0, b[1] + 5.0, b[2] - 4.0, b[1] + 11.0], 3.0, argb(ACCENT, 255));
        }
    }

    // Stacked Fluent cards (calm dark borders; only the toggle switch carries the coral accent)
    let icons = winrust_common::style::icon_face();
    for (slot, i) in tab_plugins(cur).into_iter().enumerate() {
        let p = &PLUGINS[i];
        let l = s.look(i);
        let b = card_box(slot);
        let hot = hover == Some(ID_CHECK + i) || (p.name == "wintools" && hover == Some(ID_WT_PILL));
        let bad = l.word.is_some_and(|w| w.1);
        let fill = if hot && !l.faded { CARD_HOT } else { CARD };
        let line = if l.now {
            lerp(ACCENT, rgb(255, 255, 255), 0.3 + 0.5 * pulse())
        } else if bad {
            rgb(235, 118, 108)
        } else if hot && !l.faded {
            rgb(76, 76, 82)
        } else {
            CARD_LINE
        };
        ui.round(b, 8.0, fill, line);

        // Clean monochrome left icon (smoothly transitions with switch progress)
        let t = anim::progress(i);
        let icon_y = if p.name == "wintools" && s.page == 0 && !s.upd { b[1] + 28.0 } else { (b[1] + b[3]) / 2.0 };
        let icon_fg = lerp(DIM, TEXT, t);
        ui.text_in(p.glyph, [b[0] + 14.0, icon_y - 14.0, b[0] + 42.0, icon_y + 14.0], 17.0, 400, icon_fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);

        // Right controls: animated Fluent switch + optional gear
        let sw = card_switch_box(slot);
        let right_lim = if p.settings && s.page == 0 && !s.upd {
            let gb = card_gear_box(slot);
            let g_hot = hover == Some(ID_GEAR + i);
            if g_hot {
                ui.round(gb, 5.0, rgb(58, 58, 62), rgb(58, 58, 62));
            }
            ui.text_in("\u{E713}", gb, 13.0, 400, if g_hot { TEXT } else { DIM }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
            gb[0] - 6.0
        } else {
            sw[0] - 10.0
        };
        switch_anim(ui, sw, t, l.faded || s.page != 0 || locked(i));

        // Title + concise subtitle/status line
        let wt_pill = p.name == "wintools" && s.page == 0 && !s.upd;
        let title_top = if wt_pill { b[1] + 12.0 } else { b[1] + 18.0 };
        ui.text(p.title.get(), [b[0] + 48.0, title_top, right_lim, title_top + 22.0], 13.5, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let (sub_text, sub_fg) = if let Some((word, is_bad)) = l.word {
            (word, if is_bad { rgb(255, 138, 128) } else if l.on { LIT } else { DIM })
        } else {
            (p.desc.get(), DIM)
        };
        let sub_bot = if wt_pill { title_top + 42.0 } else { b[3] - 14.0 };
        let sub_flags = if wt_pill {
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS
        } else {
            DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS
        };
        ui.text(sub_text, [b[0] + 48.0, title_top + 24.0, right_lim, sub_bot], 11.5, 400, sub_fg, sub_flags);

        if wt_pill {
            paint_wt_pill(ui, l.on, hover == Some(ID_WT_PILL));
        }
        if l.faded {
            ui.shape(b, 8.0, argb(SURFACE, 150));
        }
    }
}
