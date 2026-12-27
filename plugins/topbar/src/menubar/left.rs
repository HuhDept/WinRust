//! The top bar's left end: the logo, its menu, and the name of the app in use.

use super::*;

/// The logo's cell: its left and right edges.
pub(super) fn logo() -> (i32, i32) {
    (sc(8), sc(42))
}

/// What the app in front is called; over the desktop, the desktop's own name.
pub(super) unsafe fn app_in_front() -> String {
    thread_local! { static LAST: RefCell<(isize, String)> = const { RefCell::new((0, String::new())) }; }
    if let Some(name) = title::sampled() { return name; }
    let w = APP_FG.get(); // not our own panels: the app they were opened over stays
    let mut class = [0u16; 32];
    let n = GetClassNameW(w, class.as_mut_ptr(), 32).max(0) as usize;
    if w.is_null() || IsWindowVisible(w) == 0 || IsIconic(w) != 0 || mac::is_desktop_class(&String::from_utf16_lossy(&class[..n])) {
        return t!("Рабочий стол", "Desktop", ar: "سطح المكتب", ja: "デスクトップ", pt: "Área de Trabalho", zh: "桌面", es: "Escritorio", tw: "桌面", uk: "Робочий стіл", fr: "Bureau", de: "Desktop", tr: "Masaüstü", pl: "Pulpit").into();
    }
    if LAST.with_borrow(|l| l.0 == w as isize) {
        return LAST.with_borrow(|l| l.1.clone());
    }
    let name = mac::real_name(&exe_of(w), w, "");
    if name.is_empty() {
        return win_title(w); // a title changes: not kept
    }
    LAST.set((w as isize, name.clone()));
    name
}

/// An item of the logo's menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pick {
    About,
    Settings,
    Oxid,
    Tasks,
    Power(u8, &'static str), // as `power_face` counts them, and what `power_target` calls it
}

/// The logo's menu in groups: the PC, the settings and tools, the ways to leave.
pub(super) fn picks(oxid: bool) -> Vec<Vec<Pick>> {
    use Pick::*;
    let tools = [Settings, Oxid, Tasks].into_iter().filter(|p| oxid || *p != Oxid).collect();
    let power = [(0, "!lock"), (1, "!sleep"), (2, "!restart"), (3, "!shutdown"), (5, "!signout")].map(|(p, to)| Power(p, to));
    vec![vec![About], tools, power.to_vec()]
}

unsafe fn item(p: Pick) -> fly::MItem {
    use barmenu::Item as B;
    let (sym, name) = match p {
        Pick::About => ("\u{E977}", t!("Об этом компьютере", "About this PC", ar: "حول هذا الكمبيوتر", ja: "この PC について", pt: "Sobre este PC", zh: "关于这台电脑", es: "Acerca de este PC", de: "Info über diesen PC", fr: "À propos de ce PC", tr: "Bu PC hakkında", tw: "關於這部電腦", uk: "Про цей комп’ютер", pl: "Informacje o tym komputerze").to_string()),
        Pick::Settings => ("\u{E713}", tip_text(GEAR)),
        Pick::Oxid => ("\u{E790}", fly::bar_menu_label(B::Oxid, 0)),
        Pick::Tasks => ("\u{E9D9}", fly::bar_menu_label(B::TaskMgr, 0)),
        Pick::Power(p, _) => (fly::power_face(p).0, fly::power_face(p).1.to_string()),
    };
    fly::MItem::new(name).sym(sym)
}

/// The logo's menu at screen x `cx`.
pub(super) unsafe fn menu(cx: i32) {
    let groups = picks(fly::available(barmenu::Item::Oxid));
    let items = groups.iter().enumerate().flat_map(|(g, v)| v.iter().enumerate().map(move |(i, &p)| (g > 0 && i == 0, p)));
    let items = items.map(|(first, p)| if first { item(p).sep() } else { item(p) }).collect();
    let picks = groups.concat();
    fly::menu(cx, None, items, move |i| match picks.get(i) {
        Some(Pick::About) => open(&wide("ms-settings:about")),
        Some(Pick::Settings) => click(GEAR, true, false),
        Some(Pick::Oxid) => fly::open_oxid(),
        Some(Pick::Tasks) => fly::open_task_manager(),
        Some(Pick::Power(_, to)) => power_target(to),
        None => {}
    });
}
