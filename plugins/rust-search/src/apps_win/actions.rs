use super::*;

/// A downloaded project's manifest is untrusted text: fetch and validate it before asking, so the prompt can show the
/// declared permissions instead of installing straight from the click.
pub(super) unsafe fn start_prepare(h: HWND, entry: store::IndexEntry) {
    ss(|s| { s.busy = true; s.status = checking(); });
    InvalidateRect(h, null(), 0);
    let hw = h as isize;
    std::thread::spawn(move || {
        let manifest = store::fetch_manifest(&entry.repo, &entry.commit);
        unsafe { PostMessageW(hw as HWND, WM_APPS_MANIFEST, 0, Box::into_raw(Box::new((entry, manifest))) as isize) };
    });
}

pub(super) unsafe fn manifest_done(h: HWND, entry: store::IndexEntry, manifest: Option<store::Manifest>) {
    ss(|s| { s.busy = false; s.status.clear(); });
    let Some(m) = manifest else {
        ss(|s| s.status = install_error("could not fetch manifest"));
        return;
    };
    let title = wide(t!("Магазин приложений WinRust", "WinRust app store", ar: "متجر تطبيقات WinRust", ja: "WinRust アプリストア", pt: "Loja de apps da WinRust", zh: "WinRust 应用商店", cs: "Obchod s aplikacemi WinRust", es: "Tienda de apps de WinRust", de: "WinRust App-Store", fr: "Boutique d’applications WinRust", tr: "WinRust uygulama mağazası", tw: "WinRust 應用程式商店", ko: "WinRust 앱 스토어", uk: "Магазин застосунків WinRust", pl: "Sklep z aplikacjami WinRust"));
    let ask = prompt(&m);
    if MessageBoxW(h, wide(&ask).as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND) == IDYES {
        start_install(h, entry);
    }
}

/// The confirmation text: the app name and the permissions its manifest claims, with the usual reminder.
fn prompt(m: &store::Manifest) -> String {
    let perms = if m.permissions.is_empty() {
        t!("не заявлены", "none declared", ar: "غير معلنة", ja: "申告なし", pt: "nenhuma declarada", zh: "未声明", cs: "žádná deklarovaná", es: "ninguno declarado", de: "keine angegeben", fr: "aucune déclarée", tr: "bildirilmedi", tw: "未宣告", ko: "선언되지 않음", uk: "не заявлені", pl: "brak deklaracji").to_string()
    } else {
        m.permissions.join(", ")
    };
    tf!(
        "Установить {}?\n\nЗаявленные разрешения: {}\n\n«Проверено» — не гарантия безопасности; разрешения заявлены автором.",
        "Install {}?\n\nClaimed permissions: {}\n\n\"Reviewed\" is not a safety guarantee; permissions are claims by the author.",
        ar: "تثبيت {}؟\n\nالأذونات المعلنة: {}\n\n«تمت مراجعته» ليس ضمانًا للأمان؛ الأذونات ادعاءات من المؤلف.",
        ja: "{} をインストールしますか?\n\n申告された権限: {}\n\n「レビュー済み」は安全を保証するものではありません。権限は作者の申告です。",
        pt: "Instalar {}?\n\nPermissões declaradas: {}\n\n\"Revisado\" não é uma garantia de segurança; as permissões são declarações do autor.",
        zh: "安装 {}？\n\n声明的权限：{}\n\n“已审核”不是安全保证；权限由作者声明。",
        cs: "Nainstalovat {}?\n\nDeklarovaná oprávnění: {}\n\n„Zkontrolováno“ není zárukou bezpečnosti; oprávnění uvádí autor.",
        es: "¿Instalar {}?\n\nPermisos declarados: {}\n\n«Revisado» no es una garantía de seguridad; los permisos son afirmaciones del autor.",
        de: "{} installieren?\n\nAngegebene Berechtigungen: {}\n\n„Geprüft“ ist keine Sicherheitsgarantie; Berechtigungen sind Angaben des Autors.",
        fr: "Installer {} ?\n\nAutorisations déclarées : {}\n\n« Vérifié » n’est pas une garantie de sécurité ; les autorisations sont déclarées par l’auteur.",
        tr: "{} yüklensin mi?\n\nBildirilen izinler: {}\n\n\"İncelendi\" bir güvenlik garantisi değildir; izinler yazarın beyanıdır.",
        tw: "安裝 {}？\n\n宣告的權限：{}\n\n「已審核」不保證安全；權限由作者宣告。",
        ko: "{}을(를) 설치할까요?\n\n선언된 권한: {}\n\n\"검토됨\"은 안전을 보장하지 않습니다. 권한은 작성자의 주장입니다.",
        uk: "Установити {}?\n\nЗаявлені дозволи: {}\n\n«Перевірено» — не гарантія безпеки; дозволи заявлені автором.",
        pl: "Zainstalować {}?\n\nDeklarowane uprawnienia: {}\n\n„Sprawdzone” nie jest gwarancją bezpieczeństwa; uprawnienia to deklaracja autora.",
        m.name, perms)
}

unsafe fn start_install(h: HWND, entry: store::IndexEntry) {
    ss(|s| { s.busy = true; s.status.clear(); });
    InvalidateRect(h, null(), 0);
    let hw = h as isize;
    std::thread::spawn(move || {
        let msg = match store::install_project(&entry) {
            Ok(_) => String::new(),
            Err(err) => install_error(&err),
        };
        unsafe { PostMessageW(hw as HWND, WM_APPS_INSTALL_DONE, 0, Box::into_raw(Box::new(msg)) as isize) };
    });
}

/// Remove the per-user folder, reporting why if Windows would not delete it (for example, the program is still running).
pub(super) fn remove(name: &str) -> String {
    match store::remove_project(name) {
        Ok(()) => String::new(),
        Err(err) => tf!("Не удалось удалить: {err}", "Remove failed: {err}", ar: "فشلت الإزالة: {err}", ja: "削除に失敗しました: {err}", pt: "Falha ao remover: {err}", zh: "移除失败：{err}", cs: "Odebrání se nezdařilo: {err}", es: "Error al quitar: {err}", de: "Entfernen fehlgeschlagen: {err}", fr: "Échec de la suppression : {err}", tr: "Kaldırma başarısız: {err}", tw: "移除失敗：{err}", ko: "제거 실패: {err}", uk: "Не вдалося видалити: {err}", pl: "Nie udało się usunąć: {err}"),
    }
}

fn checking() -> String {
    t!("Проверка…", "Checking…", ar: "جارٍ التحقق…", ja: "確認中…", pt: "Verificando…", zh: "正在检查…", cs: "Kontroluji…", es: "Comprobando…", de: "Wird geprüft…", fr: "Vérification…", tr: "Denetleniyor…", tw: "檢查中…", ko: "확인 중…", uk: "Перевірка…", pl: "Sprawdzanie…").to_string()
}

fn install_error(err: &str) -> String {
    tf!("Не удалось установить: {err}", "Install failed: {err}", ar: "فشل التثبيت: {err}", ja: "インストールに失敗しました: {err}", pt: "Falha na instalação: {err}", zh: "安装失败：{err}", cs: "Instalace selhala: {err}", es: "Error de instalación: {err}", de: "Installation fehlgeschlagen: {err}", fr: "Échec de l’installation : {err}", tr: "Yükleme başarısız: {err}", tw: "安裝失敗：{err}", ko: "설치 실패: {err}", uk: "Не вдалося встановити: {err}", pl: "Instalacja nie powiodła się: {err}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(permissions: &[&str]) -> store::Manifest {
        store::Manifest {
            name: "DeskGrid".into(),
            description: "widgets".into(),
            category: "Apps".into(),
            version: "1.0.0".into(),
            download: "https://example.invalid/deskgrid.zip".into(),
            sha256: "a".repeat(64),
            icon: "store/icon.png".into(),
            screenshots: Vec::new(),
            video: None,
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
        }
    }

    #[test]
    fn confirm_prompt_lists_the_claimed_permissions() {
        let some = prompt(&manifest(&["network", "registry-hkcu"]));
        assert!(some.contains("DeskGrid") && some.contains("network, registry-hkcu") && some.contains("не гарантия"));
        let none = prompt(&manifest(&[]));
        assert!(none.contains("не заявлены") && !none.contains("network"));
    }
}
