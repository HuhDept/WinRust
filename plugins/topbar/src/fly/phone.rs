//! Phone Link integration for the Start menu: the connected CrossDevice phone, Send files and Phone photos.

use super::*;
use std::{fs, path::PathBuf, sync::Mutex, time::Instant};

pub(super) const PANEL_W: i32 = 224;
const PHONE_TTL_MS: u64 = 5_000;
static STATUS: Mutex<String> = Mutex::new(String::new());
static PHONE_CACHE: Mutex<Option<(Option<Phone>, Instant)>> = Mutex::new(None);

#[derive(Clone)]
pub(super) struct Phone {
    pub(super) name: String,
}

fn cache_fresh(age_ms: u64) -> bool {
    age_ms < PHONE_TTL_MS
}

/// The connected phone's CrossDevice folder, if Phone Link exposes one.
fn scan() -> Option<Phone> {
    let base = PathBuf::from(std::env::var_os("USERPROFILE")?).join("CrossDevice");
    let mut names: Vec<String> = fs::read_dir(&base).ok()?.filter_map(|e| {
        let e = e.ok()?;
        let name = e.file_name().to_str()?.to_string();
        (!name.starts_with('.') && e.path().is_dir()).then_some(name)
    }).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.into_iter().next().map(|name| Phone { name })
}

/// Recently detected phone; avoids filesystem scans on every paint, layout and mouse move.
pub(super) fn find() -> Option<Phone> {
    let mut cached = PHONE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((phone, at)) = cached.as_ref()
        && cache_fresh(at.elapsed().as_millis() as u64)
    {
        return phone.clone();
    }
    let phone = scan();
    *cached = Some((phone.clone(), Instant::now()));
    phone
}

/// Forces the next `find()` to rescan; called when Start opens.
pub(super) fn refresh() {
    *PHONE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The right-side phone column is part of the default (Windows 11 style) Start.
#[cfg(test)]
pub(super) fn panel_on() -> bool { false }
#[cfg(not(test))]
pub(super) fn panel_on() -> bool { !crate::start_win7() && !crate::mac() && find().is_some() }

pub(super) fn panel_w() -> i32 { if panel_on() { PANEL_W } else { 0 } }
pub(super) fn content_w(w: i32) -> i32 { (w - panel_w()).max(0) }

pub(super) fn panel_rect(w: i32, h: i32) -> RECT { r(w - PANEL_W + 8, 12, w - 8, h - 12) }
pub(super) fn send_rect(w: i32, _h: i32) -> RECT { r(w - PANEL_W + 16, 124, w - 16, 168) }
pub(super) fn photos_rect(w: i32, _h: i32) -> RECT { r(w - PANEL_W + 16, 178, w - 16, 222) }

pub(super) fn status() -> String { STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone() }

fn set_status(text: String) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = text;
    let h = crate::fly::active_hwnd();
    if !h.is_null() {
        unsafe { PostMessageW(h, PHONE_STATUS_CHANGED, 0, 0); }
    }
}

/// Phone Link's device id from the Mobility registry (the key `AccountDeviceInfo` lists).
fn device_id() -> Option<String> {
    let info = winrust_common::reg::get_text(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Mobility", "AccountDeviceInfo")?;
    let rest = info.split_once("\"Devices\":{")?.1.strip_prefix('"')?;
    let end = rest.find('"')?;
    let id = &rest[..end];
    (!id.is_empty()).then(|| id.to_string())
}

fn uri_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Opens the native Windows/Phone Link "Send files" window for the connected phone.
pub(super) unsafe fn open_send_window() {
    let Some(phone) = find() else {
        set_status(t!("Телефон не подключён", "Phone not connected", id: "Telepon tidak terhubung", ar: "الهاتف غير متصل", ja: "スマートフォンが接続されていません", pt: "Telefone não conectado", zh: "手机未连接", cs: "Telefon není připojen", es: "Teléfono no conectado", de: "Smartphone nicht verbunden", fr: "Téléphone non connecté", tr: "Telefon bağlı değil", tw: "手機未連線", ko: "휴대폰이 연결되지 않음", uk: "Телефон не підключено", pl: "Telefon nie jest połączony").into());
        return;
    };
    let Some(id) = device_id() else {
        set_status(t!("Телефон не найден в Phone Link", "Phone not found in Phone Link", id: "Telepon tidak ditemukan di Phone Link", ar: "الهاتف غير موجود في Phone Link", ja: "Phone Link にスマートフォンが見つかりません", pt: "Telefone não encontrado no Phone Link", zh: "在 Phone Link 中找不到手机", cs: "Telefon nenalezen v Phone Link", es: "Teléfono no encontrado en Phone Link", de: "Smartphone nicht in Phone Link gefunden", fr: "Téléphone introuvable dans Phone Link", tr: "Telefon Phone Link'te bulunamadı", tw: "在 Phone Link 中找不到手機", ko: "Phone Link에서 휴대폰을 찾을 수 없음", uk: "Телефон не знайдено в Phone Link", pl: "Nie znaleziono telefonu w Phone Link").into());
        return;
    };
    let uri = format!("ms-crossdevice-share:?scenarioId=WinShareSendFiles&deviceId={}&deviceName={}", uri_encode(&id), uri_encode(&phone.name));
    if !open_uri(&uri) {
        set_status(t!("Не удалось открыть отправку файлов", "Could not open Send files", id: "Tidak dapat membuka Kirim file", ar: "تعذر فتح إرسال الملفات", ja: "ファイル送信を開けませんでした", pt: "Não foi possível abrir Enviar arquivos", zh: "无法打开发送文件", cs: "Nepodařilo se otevřít odesílání souborů", es: "No se pudo abrir Enviar archivos", de: "Dateien senden konnte nicht geöffnet werden", fr: "Impossible d'ouvrir l'envoi de fichiers", tr: "Dosya gönderme açılamadı", tw: "無法開啟傳送檔案", ko: "파일 보내기를 열 수 없음", uk: "Не вдалося відкрити надсилання файлів", pl: "Nie można otworzyć wysyłania plików").into());
    }
}

/// Opens Phone Link's native Photos page (phone pictures and videos).
pub(super) unsafe fn open_photos_window() {
    if !open_uri("ms-phone:photos") {
        set_status(t!("Не удалось открыть фото телефона", "Could not open Phone photos", id: "Tidak dapat membuka Foto telepon", ar: "تعذر فتح صور الهاتف", ja: "スマートフォンの写真を開けませんでした", pt: "Não foi possível abrir Fotos do telefone", zh: "无法打开手机照片", cs: "Nepodařilo se otevřít Fotky telefonu", es: "No se pudo abrir Fotos del teléfono", de: "Smartphone-Fotos konnten nicht geöffnet werden", fr: "Impossible d'ouvrir les photos du téléphone", tr: "Telefon fotoğrafları açılamadı", tw: "無法開啟手機照片", ko: "휴대폰 사진을 열 수 없음", uk: "Не вдалося відкрити фото телефону", pl: "Nie można otworzyć zdjęć z telefonu").into());
    }
}

#[cfg(test)]
mod tests {
    use super::{cache_fresh, uri_encode, PHONE_TTL_MS};

    #[test]
    fn uri_encodes_spaces_and_keeps_unreserved() {
        assert_eq!(uri_encode("OnePlus Nord 3 5G"), "OnePlus%20Nord%203%205G");
        assert_eq!(uri_encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn phone_cache_expires_at_the_ttl() {
        assert!(cache_fresh(0));
        assert!(cache_fresh(PHONE_TTL_MS - 1));
        assert!(!cache_fresh(PHONE_TTL_MS));
        assert!(!cache_fresh(PHONE_TTL_MS + 1));
    }
}
