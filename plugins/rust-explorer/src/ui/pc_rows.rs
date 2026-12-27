//! This PC in the icon views with Explorer's sections (#3604): the user's folders, the drives of this computer, the network
//! drives. A switch in the View menu, off by default.
use super::*;
use std::collections::{BTreeSet, HashMap};

thread_local! {
    static FOLDERS: RefCell<Vec<(String, &'static str)>> = const { RefCell::new(Vec::new()) }; // the folder tiles: path, label
    static NET_CAPS: RefCell<HashMap<String, (u64, u64)>> = RefCell::new(HashMap::new()); // apart from Drive.cap, which the UI thread reads again
}

fn marker() -> PathBuf { crate::compact_marker().with_file_name("this-pc-sections") }

pub(crate) fn on() -> bool { marker().exists() }

pub(crate) fn label() -> &'static str { t!("Этот компьютер: папки, диски и сеть по разделам", "This PC: folders, drives and network in sections", ar: "هذا الكمبيوتر: المجلدات ومحركات الأقراص والشبكة في أقسام", ja: "PC: フォルダー、ドライブ、ネットワークを分けて表示", pt: "Este Computador: pastas, unidades e rede em seções", zh: "此电脑：按文件夹、磁盘和网络分区显示", cs: "Tento počítač: složky, disky a síť v oddílech", es: "Este equipo: carpetas, unidades y red en secciones", de: "Dieser PC: Ordner, Laufwerke und Netzwerk in Abschnitten", fr: "Ce PC : dossiers, lecteurs et réseau en sections", tr: "Bu Bilgisayar: klasörler, sürücüler ve ağ bölümler halinde", tw: "本機：依資料夾、磁碟和網路分區顯示", ko: "내 PC: 폴더, 드라이브, 네트워크를 구역별로 표시", uk: "Цей ПК: папки, диски й мережа за розділами", pl: "Ten komputer: foldery, dyski i sieć w sekcjach") }

/// Remembers the choice and shows it in `h`, when it is at This PC.
pub(crate) fn toggle(h: HWND) {
    crate::flip_marker(&marker());
    if crate::showing_drives() { crate::reload_kept(h); }
}

/// The headings, by group number.
pub(crate) fn place_groups() -> Vec<String> {
    let folders = t!("Папки", "Folders", ar: "المجلدات", ja: "フォルダー", pt: "Pastas", zh: "文件夹", es: "Carpetas", de: "Ordner", fr: "Dossiers", tr: "Klasörler", tw: "資料夾", ko: "폴더", uk: "Папки", pl: "Foldery");
    [folders, drives_label(), network_label()].map(String::from).into()
}

/// The rows of This PC with the folders added, each with its group. Asks for the network drives' free space on the way.
pub(crate) fn place_rows(h: HWND, drives: Vec<Row>) -> Vec<Row> {
    const ORDER: &str = "\u{E8A5}\u{E896}\u{E8D6}\u{E91B}\u{E714}\u{E7F4}"; // Documents, Downloads, Music, Pictures, Videos, Desktop
    let mut known = crate::pins::known_folders();
    known.sort_by_key(|f| ORDER.find(f.glyph));
    let known: Vec<_> = known.into_iter().map(|f| (f.path.to_string_lossy().into_owned(), f.label)).collect();
    let folders = known.iter().map(|(path, _)| {
        let icon = own_icon(&w(path));
        Row { display_date: None, name: path.clone(), dir: true, size: 0, time: 0, icon: if icon >= 0 { icon } else { stock_icon(SIID_FOLDER) }, thumb: -1, hdr: false, grp: 0 }
    }).collect();
    FOLDERS.set(known);
    let rows = arrange(folders, drives, |root| !known_local_drive(root.as_bytes()[0]));
    for r in rows.iter().filter(|r| r.grp == 2) { ask_capacity(h as isize, r.name.clone()); }
    rows
}

fn arrange(mut rows: Vec<Row>, drives: Vec<Row>, network: impl Fn(&str) -> bool) -> Vec<Row> {
    rows.extend(drives.into_iter().map(|d| Row { grp: if network(&d.name) { 2 } else { 1 }, ..d }));
    rows.sort_by_key(|r| r.grp);
    rows
}

/// The label of a folder tile.
pub(crate) fn folder_label(path: &str) -> Option<String> {
    FOLDERS.with_borrow(|f| f.iter().find(|f| f.0 == path).map(|f| f.1.to_string()))
}

/// What a row of This PC is called.
pub(crate) fn place_title(name: &str) -> String {
    drive_info(name).map(|d| d.0).or_else(|| folder_label(name)).unwrap_or_else(|| name.into())
}

/// Reads a share's free space on a thread of its own: a dead server answers after many seconds. One question per drive at a time.
fn ask_capacity(h: isize, root: String) {
    static ASKED: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
    if !ASKED.lock().is_ok_and(|mut a| a.insert(root.clone())) { return; }
    let asked = root.clone();
    let started = std::thread::Builder::new().name("share-space".into()).spawn(move || {
        let cap = capacity(&root);
        if let Ok(mut a) = ASKED.lock() { a.remove(&root); }
        let _ = crate::wm::NET_CAP.post(h, (root, cap));
    });
    if started.is_err() && let Ok(mut a) = ASKED.lock() { a.remove(&asked); }
}

pub(crate) fn net_cap(root: &str) -> Option<(u64, u64)> { NET_CAPS.with_borrow(|c| c.get(root).copied()) }

/// The answer to `ask_capacity`; None = the share cannot be reached.
pub(crate) fn net_cap_arrived((root, cap): (String, Option<(u64, u64)>)) {
    NET_CAPS.with_borrow_mut(|c| match cap { Some(cap) => c.insert(root, cap), None => c.remove(&root) });
    if crate::showing_drives() { unsafe { InvalidateRect(ST.with_borrow(|s| s.list), ptr::null(), 0) }; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_first_then_local_then_network_drives() {
        let row = |name: &str, grp| Row { display_date: None, name: name.into(), dir: true, size: 0, time: 0, icon: -1, thumb: -1, hdr: false, grp };
        let drives = ["A:\\", "C:\\", "F:\\", "L:\\"].map(|d| row(d, -1)).into();
        let rows = arrange(vec![row(r"C:\Users\me\Documents", 0)], drives, |r| r == "A:\\" || r == "L:\\");
        let got: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.grp)).collect();
        assert_eq!(got, [(r"C:\Users\me\Documents", 0), ("C:\\", 1), ("F:\\", 1), ("A:\\", 2), ("L:\\", 2)]);
    }
}
