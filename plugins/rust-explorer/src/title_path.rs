//! Folder-window title preference. The address bar always keeps the full path.
use super::*;
use std::sync::OnceLock;

static SHORT: AtomicBool = AtomicBool::new(false);

fn file() -> std::io::Result<PathBuf> {
    env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
        .map(|p| p.join("rust-explorer").join("title-path.txt"))
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
}

fn parse(text: &str) -> bool { text.trim() == "folder" }

pub(super) fn reload() {
    SHORT.store(file().and_then(fs::read_to_string).is_ok_and(|s| parse(&s)), Relaxed);
}

pub(super) fn short() -> bool { SHORT.load(Relaxed) }

fn message() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustExplorerTitlePath").as_ptr()) })
}

pub(super) fn changed(m: u32) -> bool {
    if m < 0xc000 || m != message() { return false; }
    reload();
    true
}

pub(super) fn text(path: &Path, short: bool) -> String {
    if short { navigate::label(path) } else { navigate::address_text(path) }
}

pub(super) fn refresh(h: HWND) {
    if !desk() { unsafe { SetWindowTextW(h, w(&text(&cur_dir(), short())).as_ptr()); } }
}

pub(super) fn toggle(h: HWND) {
    let next = !short();
    let contents = if next { b"folder\n".as_slice() } else { b"full\n".as_slice() };
    if let Err(e) = file().and_then(|p| winrust_common::style::write_atomic_bytes(&p, contents)) {
        warn(h, &e.to_string());
        return;
    }
    SHORT.store(next, Relaxed);
    refresh(h);
    let m = message();
    if m != 0 { unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0); } }
}

pub(super) fn label() -> &'static str {
    winrust_common::t!("Только имя папки в заголовке", "Folder name only in title bar",
        ja: "タイトルバーにフォルダー名のみ表示", pt: "Mostrar apenas o nome da pasta no título",
        zh: "标题栏仅显示文件夹名称", cs: "V titulku zobrazit pouze název složky",
        es: "Mostrar solo el nombre de la carpeta en el título", de: "Nur Ordnernamen in der Titelleiste anzeigen",
        fr: "Afficher seulement le nom du dossier dans le titre", tr: "Başlık çubuğunda yalnızca klasör adını göster",
        tw: "標題列僅顯示資料夾名稱", ko: "제목 표시줄에 폴더 이름만 표시", uk: "Лише назва папки в заголовку",
        ar: "إظهار اسم المجلد فقط في شريط العنوان", pl: "Tylko nazwa folderu na pasku tytułu")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_choice_keeps_roots_and_special_folders_readable() {
        assert_eq!(text(Path::new(r"C:\Users\Test\Pictures"), true), "Pictures");
        assert_eq!(text(Path::new(r"C:\Users\Test\Pictures"), false), r"C:\Users\Test\Pictures");
        assert_eq!(text(Path::new(r"C:\"), true), r"C:\");
        assert_eq!(text(Path::new(THIS_PC), true), navigate::pc_label());
        assert!(parse("folder\n"));
        assert!(!parse("full\n") && !parse("broken"));
    }
}
