use super::*;
use std::io;

pub(super) const HISTORY: i32 = 21;
const LIMIT: usize = 12;
const CLEAR: usize = LIMIT + 1;
const REMEMBER: usize = CLEAR + 1;

// Separate from Hist: revisiting a folder moves it to the front, and clearing
// the dropdown never interferes with Back/Forward or the current selection.
thread_local! {
    static SESSION: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

fn push(list: &mut Vec<PathBuf>, path: &Path) {
    if !path.is_absolute() { return; }
    list.retain(|p| !p.as_os_str().eq_ignore_ascii_case(path.as_os_str()));
    list.insert(0, path.to_owned());
    list.truncate(LIMIT + 1); // the current folder is omitted from the menu
}

fn file() -> PathBuf { place_file().with_file_name("address-history.txt") }

fn decode(text: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in text.lines().take(LIMIT + 1).collect::<Vec<_>>().into_iter().rev() {
        if !line.contains('\0') { push(&mut paths, Path::new(line)); }
    }
    paths
}

fn saved() -> io::Result<Option<Vec<PathBuf>>> {
    let path = file();
    if !path.is_absolute() { return Ok(None); }
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(decode(&text))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn save(paths: &[PathBuf]) -> io::Result<()> {
    let path = file();
    if !path.is_absolute() { return Err(io::ErrorKind::NotFound.into()); }
    let lines: Vec<_> = paths.iter().filter_map(|p| p.to_str()).filter(|s| !s.contains(['\r','\n'])).collect();
    winrust_common::style::write_atomic_bytes(&path, lines.join("\n").as_bytes())
}

pub(crate) fn visit(dir: &Path) {
    if !dir.is_absolute() { return; }
    // File presence is the opt-in. Do not create a history file on first use.
    if let Ok(Some(mut paths)) = saved() {
        SESSION.with_borrow_mut(Vec::clear);
        if recent_allowed() {
            push(&mut paths, dir);
            let _ = save(&paths);
        }
    } else {
        SESSION.with_borrow_mut(|paths| push(paths, dir));
    }
}

pub(super) fn button(p: RECT) -> RECT {
    rc(p.right - sc(36), p.top + sc(3), p.right - sc(4), p.bottom - sc(3))
}

fn clear_label() -> &'static str {
    t!("Очистить историю", "Clear history", ar: "مسح السجل", ja: "履歴の消去", pt: "Limpar histórico", zh: "清除历史记录", es: "Borrar historial", de: "Verlauf löschen", fr: "Effacer l’historique", tr: "Geçmişi temizle", tw: "清除歷程記錄", ko: "기록 지우기", uk: "Очистити історію")
}

fn remember_label() -> &'static str {
    t!("Сохранять историю после закрытия", "Remember history across restarts", ar: "تذكّر السجل بعد إعادة التشغيل", ja: "再起動後も履歴を保持", pt: "Manter histórico após reiniciar", zh: "重启后保留历史记录", es: "Conservar el historial al reiniciar", de: "Verlauf nach Neustart behalten", fr: "Conserver l’historique au redémarrage", tr: "Yeniden başlatınca geçmişi koru", tw: "重新啟動後保留歷程記錄", ko: "다시 시작해도 기록 유지", uk: "Зберігати історію після закриття")
}

pub(crate) unsafe fn show(h: HWND, keyboard: bool) {
    let (chrome, dir) = ST.with_borrow(|s| (s.tab, s.dir.clone()));
    let stored = match saved() {
        Ok(v) => v,
        Err(e) => return crate::actions::warn(h, &e.to_string()),
    };
    let remember = stored.is_some();
    let allowed = recent_allowed();
    let mut paths = stored.unwrap_or_else(|| SESSION.with_borrow(Clone::clone));
    if remember && !allowed { paths.clear(); }
    paths.retain(|p| !p.as_os_str().eq_ignore_ascii_case(dir.as_os_str()));
    paths.truncate(LIMIT);
    let pick = unsafe {
        let mut cr = RECT::default();
        GetClientRect(chrome, &mut cr);
        let pill = layout(cr.right, 1).pill;
        let mut at = POINT { x: pill.left, y: pill.bottom + sc(4) };
        ClientToScreen(chrome, &mut at);
        let m = CreatePopupMenu();
        if m.is_null() { return; }
        for (i, path) in paths.iter().enumerate() {
            menu::item(m, i + 1, "\u{E8B7}", &path.to_string_lossy(), false);
        }
        if paths.is_empty() {
            menu::item_off(m, 0, "\u{E81C}", t!("Нет недавних папок", "No recent folders", ar: "لا مجلدات حديثة", ja: "最近のフォルダーはありません", pt: "Nenhuma pasta recente", zh: "没有最近的文件夹", es: "No hay carpetas recientes", de: "Keine zuletzt geöffneten Ordner", fr: "Aucun dossier récent", tr: "Son klasör yok", tw: "沒有最近的資料夾", ko: "최근 폴더 없음", uk: "Немає нещодавніх папок"));
        }
        menu::sep(m);
        if !paths.is_empty() || remember { menu::item(m, CLEAR, "\u{E74D}", clear_label(), false); }
        if allowed || remember { menu::item(m, REMEMBER, "", remember_label(), remember); }
        else { menu::item_off(m, REMEMBER, "", remember_label()); }
        menu::track_dropdown(h, m, at, keyboard && !paths.is_empty())
    };
    // TrackPopupMenu pumps messages. Use the paths as displayed, without a live state borrow.
    let result = match pick as usize {
        CLEAR if remember => save(&[]),
        CLEAR => Ok(()),
        REMEMBER if remember => std::fs::remove_file(file()),
        REMEMBER if allowed => save(&[]), // never persist earlier, private visits
        i if (1..=paths.len()).contains(&i) => return go(h, paths[i - 1].clone()),
        _ => return,
    };
    match result {
        Ok(()) => SESSION.with_borrow_mut(Vec::clear),
        Err(e) => crate::actions::warn(h, &e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_folders_are_distinct_bounded_and_newest_first() {
        let mut paths = Vec::new();
        for i in 0..20 { push(&mut paths, &PathBuf::from(format!(r"C:\Folder {i}"))); }
        push(&mut paths, Path::new(r"c:\folder 8"));
        push(&mut paths, Path::new("relative"));
        assert_eq!(paths.len(), LIMIT + 1);
        assert_eq!(paths[0], Path::new(r"c:\folder 8"));
        assert_eq!(paths[1], Path::new(r"C:\Folder 19"));
        assert_eq!(paths.last().unwrap(), Path::new(r"C:\Folder 7"));
    }

    #[test]
    fn saved_folders_keep_order_and_skip_invalid_entries() {
        let paths = decode("C:\\A & B\r\nrelative\nC:\\bad\0name\n\\\\server\\共享\nC:\\a & b");
        assert_eq!(paths, [PathBuf::from(r"C:\A & B"), PathBuf::from(r"\\server\共享")]);
        assert!(decode("").is_empty());
    }
}
