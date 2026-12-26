//! The menu that picks which tray icons stand on the bar.

use super::*;

/// Deduplicates tray menu entries by process key (`toggle_shown` acts on the exe key), keeping first-seen order and
/// preferring a non-empty tooltip if a later icon for the same process provides one (#615).
pub(crate) fn dedup_tray_entries<I>(entries: I) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, tip) in entries {
        if let Some(existing) = out.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&key)) {
            if existing.1.is_empty() && !tip.is_empty() {
                existing.1 = tip;
            }
        } else {
            out.push((key, tip));
        }
    }
    out
}

/// Right-click on the chevron: checked list of which tray icons stay on the bar (touchpad-friendly: two-finger tap).
pub(crate) unsafe fn choose_shown() {
    let shown = SHOWN.with_borrow(|s| s.clone()).unwrap_or_default();
    let all: Vec<(String, String)> = TAPPS.with_borrow(|t| {
        dedup_tray_entries(t.iter().filter(|x| !x.hidden).map(|x| (x.key.clone(), x.tip.lines().next().unwrap_or("").trim().to_string())))
    });
    let items = all.iter().map(|(key, tip)| fly::MItem::new(if tip.is_empty() { key.clone() } else { tip.clone() }).on(shown.contains(key))).collect();
    let head = (
        null_mut(),
        "\u{E7F4}",
        t!("Значки на панели", "Icons on the bar", ja: "バー上のアイコン", pt: "Ícones na barra", zh: "任务栏上的图标", es: "Iconos en la barra", fr: "Icônes de la barre", tw: "工作列上的圖示", uk: "Значки на панелі", ar: "الأيقونات على الشريط", pl: "Ikony na pasku").to_string(),
        t!("Нажмите, чтобы показать или убрать", "Click to show or hide", ja: "クリックで表示 / 非表示", pt: "Clique para mostrar ou ocultar", zh: "点击显示或隐藏", es: "Haz clic para mostrar u ocultar", de: "Klicken zum Ein- oder Ausblenden", fr: "Cliquez pour afficher ou masquer", tr: "Göstermek veya gizlemek için tıklayın", tw: "按一下以顯示或隱藏", uk: "Натисніть, щоб показати або сховати", ar: "انقر للإظهار أو الإخفاء", pl: "Kliknij, aby pokazać lub ukryć").to_string(),
    );
    let bar = BAR.load(Relaxed) as HWND;
    fly::menu(tip_cx(&bar_layout(bar), TAPP), Some(head), items, move |i| {
        if let Some((key, _)) = all.get(i) {
            toggle_shown(key);
            unsafe { fly_refresh() };
        }
    });
}
