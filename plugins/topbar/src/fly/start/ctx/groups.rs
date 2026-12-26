//! What the menu of an app in the Launchpad offers for groups: into one, a new one, out of one; and a group's own menu.
use super::*;
use crate::start_pins::StartItem;

const MOST: usize = 11; // groups or apps to choose from

fn open_label() -> &'static str {
    t!("Открыть", "Open", ar: "فتح", ja: "開く", pt: "Abrir", zh: "打开", es: "Abrir", de: "Öffnen", fr: "Ouvrir", tr: "Aç", tw: "開啟", ko: "열기", uk: "Відкрити", pl: "Otwórz")
}

fn rename_label() -> &'static str {
    t!("Переименовать", "Rename", ar: "إعادة تسمية", ja: "名前の変更", pt: "Renomear", zh: "重命名", cs: "Přejmenovat", es: "Cambiar nombre", de: "Umbenennen", fr: "Renommer", tr: "Yeniden adlandır", tw: "重新命名", ko: "이름 바꾸기", uk: "Перейменувати", pl: "Zmień nazwę")
}

fn ungroup_label() -> &'static str {
    t!("Разгруппировать", "Ungroup", ar: "فك التجميع", ja: "グループ解除", pt: "Desagrupar", zh: "取消分组", cs: "Zrušit skupinu", es: "Desagrupar", de: "Gruppierung aufheben", fr: "Dissocier", tr: "Grubu çöz", tw: "取消群組", ko: "그룹 해제", uk: "Розгрупувати", pl: "Rozgrupuj")
}

pub(crate) fn take_out_label() -> &'static str {
    t!("Убрать из группы", "Take out of group", ar: "إخراج من المجموعة", ja: "グループから出す", pt: "Retirar do grupo", zh: "移出分组", cs: "Odebrat ze skupiny", es: "Sacar del grupo", de: "Aus Gruppe entfernen", fr: "Retirer du groupe", tr: "Gruptan çıkar", tw: "移出群組", ko: "그룹에서 빼기", uk: "Прибрати з групи", pl: "Usuń z grupy")
}

/// Open, Rename, Ungroup: a group's menu, here and in the dock.
pub(crate) fn folder_labels() -> [&'static str; 3] { [open_label(), rename_label(), ungroup_label()] }

/// The groups and the apps on their own among the pins, without the app at `path` and its group.
fn others(path: &str) -> (Vec<(String, String)>, Vec<String>) {
    let layout = lock_pins();
    let own = layout.find(path).map(|f| f.0);
    let (mut groups, mut apps) = (vec![], vec![]);
    for (_, it) in layout.items.iter().enumerate().filter(|(i, _)| Some(*i) != own) {
        match it {
            StartItem::Group { name, apps } => groups.push((name.clone(), apps[0].clone())),
            StartItem::App(p) => apps.push(p.clone()),
        }
    }
    (groups, apps)
}

/// The items about groups in the menu of the app at `path`.
pub(super) fn of(path: &str) -> Vec<(MItem, Do)> {
    if !launchpad::on() {
        return vec![];
    }
    let (groups, apps) = others(path);
    let mut v = vec![];
    if !groups.is_empty() {
        v.push((MItem::new(t!("Переместить в группу", "Move to group", ar: "نقل إلى مجموعة", ja: "グループに移動", pt: "Mover para o grupo", zh: "移动到分组", cs: "Přesunout do skupiny", es: "Mover al grupo", de: "In Gruppe verschieben", fr: "Déplacer vers un groupe", tr: "Gruba taşı", tw: "移至群組", ko: "그룹으로 이동", uk: "Перемістити до групи", pl: "Przenieś do grupy")).sym("\u{E8DE}"), Do::Pick(false)));
    }
    if !apps.is_empty() {
        v.push((MItem::new(t!("Новая группа с…", "New group with…", ar: "مجموعة جديدة مع…", ja: "新しいグループを作る相手…", pt: "Novo grupo com…", zh: "新建分组，包含…", cs: "Nová skupina s…", es: "Nuevo grupo con…", de: "Neue Gruppe mit …", fr: "Nouveau groupe avec…", tr: "Şununla yeni grup…", tw: "新群組，包含…", ko: "새 그룹 만들기…", uk: "Нова група з…", pl: "Nowa grupa z…")).sym("\u{E8F4}"), Do::Pick(true)));
    }
    if lock_pins().find(path).is_some_and(|f| f.1.is_some()) {
        v.push((MItem::new(take_out_label()).sym("\u{E89B}"), Do::Out));
    }
    v
}

/// The second page: the groups to go to, or the apps to make a new one with.
pub(super) fn pick(path: &str, new: bool) -> Vec<(MItem, Do)> {
    let (groups, apps) = others(path);
    let list = if new {
        let known = lock_apps();
        apps.into_iter().map(|p| (app_name_for_path(&known, &p), p)).collect()
    } else {
        groups
    };
    let head = if new { default_group_name() } else { t!("Группы", "Groups", ar: "المجموعات", ja: "グループ", pt: "Grupos", zh: "分组", cs: "Skupiny", es: "Grupos", de: "Gruppen", fr: "Groupes", tr: "Gruplar", tw: "群組", ko: "그룹", uk: "Групи", pl: "Grupy") };
    std::iter::once((MItem::head(head), Do::Caption))
        .chain(list.into_iter().take(MOST).map(|(name, with)| (MItem::new(name).sym(if new { "\u{E710}" } else { "\u{E8B7}" }), Do::Join(with))))
        .collect()
}

/// The menu of the pinned group `i`.
pub(super) fn own(i: usize) -> Vec<(MItem, Do)> {
    vec![
        (MItem::new(open_label()).sym("\u{E8A7}"), Do::Folder(i, false)),
        (MItem::new(rename_label()).sym("\u{E8AC}"), Do::Folder(i, true)),
        (MItem::new(ungroup_label()).sym("\u{E8E6}").sep(), Do::Ungroup(i)),
    ]
}

/// Opens the pinned group `i`; `rename`: with its whole name chosen, ready to be typed over.
pub(super) unsafe fn open(i: usize, rename: bool) {
    let at = filtered().iter().position(|&a| lock_apps().get(a).is_some_and(|a| launch_drag::folder(&a.path_str) == Some(i)));
    launch_drag::open_folder(at.unwrap_or(usize::MAX), i);
    if let Some((_, name, _)) = open_group_snapshot().filter(|_| rename) {
        begin_group_rename(FH.get(), name);
    }
}

/// Changes the pins and saves them. An open group closes when it is one no more.
pub(super) fn change(f: impl FnOnce(&mut crate::start_pins::PinLayout) -> bool) {
    {
        let mut layout = lock_pins();
        if f(&mut layout) {
            save_pins(&layout);
        }
    }
    unsafe { close_pin_group(FH.get(), true) };
}
