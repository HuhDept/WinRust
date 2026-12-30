//! What the menu of an app in Start offers, and doing it.
use super::*;

const STORE: &str = r"shell:AppsFolder\";

fn is_link(path: &str) -> bool { path.to_lowercase().ends_with(".lnk") }

/// The pin of the dock that stands for the app at `path`.
unsafe fn dock_pin(path: &str) -> Option<usize> {
    if let Some(id) = path.strip_prefix(STORE) {
        return crate::PINS.with_borrow(|p| p.iter().position(|p| p.aumid.eq_ignore_ascii_case(id)));
    }
    let (exe, args) = if is_link(path) { (crate::lnk_target(&wide(path)), crate::lnk_args(&wide(path))) } else { (path.to_lowercase(), String::new()) };
    crate::PINS.with_borrow(|p| p.iter().position(|p| !exe.is_empty() && p.target == exe && p.args == args))
}

/// The items for the app at `path`, in groups.
pub(super) unsafe fn of(path: &str) -> Vec<(MItem, Do)> {
    let file = !path.starts_with("shell:");
    let mut v = vec![(MItem::new(t!("Открыть", "Open", ar: "فتح", ja: "開く", pt: "Abrir", zh: "打开", es: "Abrir", de: "Öffnen", fr: "Ouvrir", tr: "Aç", tw: "開啟", ko: "열기", uk: "Відкрити", pl: "Otwórz")).sym("\u{E8A7}"), Do::Open)];
    if let Some(admin) = safe_admin_target(path).and_then(|(w, s)| admin::Launcher::for_app(w, &s)) {
        v.push((MItem::new(admin_label()).sym("\u{E7EF}"), Do::Admin(admin)));
    }
    // the app's own jump list: its recent files, then its tasks
    let exe = if is_link(path) { crate::lnk_target(&wide(path)) } else if file { path.to_lowercase() } else { String::new() };
    let (mut recent, mut tasks) = (JUMPS, JUMPS);
    for g in if exe.is_empty() { vec![] } else { jump::for_exe(&exe) } {
        let left = if g.name.is_some() { &mut recent } else { &mut tasks };
        let n = g.items.len().min(*left);
        if n == 0 {
            continue;
        }
        *left -= n;
        let caption = g.name.unwrap_or_else(|| jump::tasks_label().into());
        v.push((MItem::head(caption).sep(), Do::Caption));
        v.extend(g.items.into_iter().take(n).map(|it| (MItem { icon: it.icon.0 as HICON, ..MItem::new(it.title) }, Do::Jump(it.target, it.args, it.icon))));
    }
    let pinned = start_pinned(path);
    v.push((MItem::new(pin_label(pinned)).sym(if pinned { "\u{E77A}" } else { "\u{E718}" }).sep(), Do::Pin));
    let more = groups::of(path); // after what pins it
    let docked = dock_pin(path).is_some();
    let dock = if docked {
        t!("Убрать из дока", "Unpin from dock", ar: "إزالة من الشريط", ja: "Dock から外す", pt: "Remover do Dock", zh: "从程序坞移除", es: "Quitar del Dock", de: "Vom Dock lösen", fr: "Retirer du Dock", tr: "Dock'tan kaldır", tw: "從 Dock 移除", uk: "Прибрати з дока", pl: "Odepnij od Docka")
    } else {
        t!("Закрепить в доке", "Pin to dock", ar: "تثبيت في الشريط", ja: "Dock に固定", pt: "Fixar no Dock", zh: "固定到程序坞", es: "Anclar al Dock", de: "An Dock anheften", fr: "Épingler au Dock", tr: "Dock'a sabitle", tw: "固定到 Dock", uk: "Закріпити в доку", pl: "Przypnij do Docka")
    };
    v.push((MItem::new(dock).sym("\u{E90E}"), Do::Dock));
    v.push((MItem::new(t!("Создать значок на рабочем столе", "Create desktop icon", ar: "إنشاء أيقونة على سطح المكتب", ja: "デスクトップにアイコンを作成", pt: "Criar ícone na área de trabalho", zh: "创建桌面图标", es: "Crear icono en el escritorio", de: "Desktopsymbol erstellen", fr: "Créer une icône sur le Bureau", tr: "Masaüstü simgesi oluştur", tw: "建立桌面圖示", uk: "Створити значок на робочому столі", pl: "Utwórz ikonę na pulpicie")).sym("\u{E7F4}"), Do::Desktop));
    let mut line = !more.is_empty();
    v.extend(more.into_iter().map(|(it, d)| (if std::mem::take(&mut line) { it.sep() } else { it }, d)));
    if file {
        v.push((MItem::new(location_label()).sym("\u{E838}").sep(), Do::Location));
        v.push((MItem::new(t!("Копировать путь", "Copy path", ar: "نسخ المسار", ja: "パスをコピー", pt: "Copiar caminho", zh: "复制路径", es: "Copiar ruta", de: "Pfad kopieren", fr: "Copier le chemin", tr: "Yolu kopyala", tw: "複製路徑", uk: "Копіювати шлях", pl: "Kopiuj ścieżkę")).sym("\u{E8C8}"), Do::Copy));
        v.push((MItem::new(t!("Свойства", "Properties", ar: "خصائص", ja: "プロパティ", pt: "Propriedades", zh: "属性", es: "Propiedades", de: "Eigenschaften", fr: "Propriétés", tr: "Özellikler", tw: "內容", uk: "Властивості", pl: "Właściwości")).sym("\u{E946}"), Do::Properties));
    }
    if uninstall::removable(path) {
        v.push((MItem::new(uninstall::label()).sym("\u{E74D}").sep().danger(), Do::Uninstall));
    }
    v
}

/// Does `act` for the app at `path`. Start stays open for what only changes a list.
pub(super) unsafe fn run(act: Do, path: &str) {
    match act {
        Do::Caption | Do::Pick(_) => {}
        Do::Join(with) => groups::change(|l| l.join(path, &with, default_group_name())),
        Do::Out => groups::change(|l| l.find(path).is_some_and(|(i, m)| m.is_some_and(|m| l.ungroup_item(i, m, None)))),
        Do::Folder(i, rename) => groups::open(i, rename),
        Do::Ungroup(i) => groups::change(|l| l.ungroup(i)),
        Do::Open => {
            launch_path(path);
            close();
        }
        Do::Admin(admin) => admin.launch(),
        Do::Jump(target, args, _icon) => {
            close();
            jump::run(&target, &args);
        }
        Do::Pin => start_toggle(path),
        Do::Dock => {
            match dock_pin(path) {
                Some(i) => crate::unpin(i),
                None => match path.strip_prefix(STORE) {
                    Some(id) => crate::pin_store_app(id),
                    None => crate::pin_exe(path, ""),
                },
            }
            crate::refresh_buttons(); // the buttons hold indices into the pins
            InvalidateRect(crate::BAR.load(Relaxed) as HWND, null(), 0);
            crate::second::invalidate();
        }
        Do::Desktop => {
            let name = lock_apps().iter().find(|a| a.path_str == path).map(|a| a.name.clone()).unwrap_or_default();
            if crate::put_on_desktop(path, &name) {
                note(t!("Значок на рабочем столе создан", "Desktop icon created", ar: "تم إنشاء أيقونة سطح المكتب", ja: "デスクトップにアイコンを作成しました", pt: "Ícone criado na área de trabalho", zh: "已创建桌面图标", es: "Icono creado en el escritorio", de: "Desktopsymbol erstellt", fr: "Icône créée sur le Bureau", tr: "Masaüstü simgesi oluşturuldu", tw: "已建立桌面圖示", uk: "Значок на робочому столі створено", pl: "Utworzono ikonę na pulpicie"));
            }
        }
        Do::Location => {
            winrust_common::reveal(path);
            close();
        }
        Do::Copy => {
            let target = if is_link(path) { crate::lnk_path(&wide(path)) } else { path.to_string() };
            let text = if target.is_empty() { path } else { &target };
            // another app may hold the clipboard for a moment
            for _ in 0..5 {
                if crate::hist::set_text(FH.get(), text) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        Do::Properties => {
            close();
            crate::properties(path);
        }
        Do::Uninstall => {
            close();
            uninstall::ask(path);
        }
    }
}
