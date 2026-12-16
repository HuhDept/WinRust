//! Desktop background extras on the Personalization page: a solid colour, two free wallpaper collections, and a picture
//! from a link copied in the browser. Documented Win32 calls only; the browser is started (through explorer.exe, so not
//! with this window's admin rights) only for the fixed addresses in `SITES`. Downloads keep only real JPEG, PNG, BMP or
//! GIF data (checked by content, not by the link's name).
use crate::sys::{self, wide};
use std::{
    path::PathBuf,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Networking::WinInet::*,
    System::{DataExchange::*, Memory::*},
    UI::Shell::*,
};

/// Free-licence wallpaper collections, opened in the browser.
pub const SITES: [(&str, &str); 2] = [("Unsplash", "https://unsplash.com/wallpapers"), ("Pexels", "https://www.pexels.com/search/wallpaper/")];

const MAX_BYTES: usize = 64 << 20;
const CF_UNICODETEXT: u32 = 13;

/// Opens one of `SITES` in the default browser. Through explorer.exe, as the bar does: it hands the address to the shell
/// with the desktop user's normal token, while ShellExecuteW from here would start the browser with this window's admin
/// rights (Settings is started by the elevated bar).
pub fn open_site(i: usize) -> bool {
    let Some((_, url)) = SITES.get(i) else { return false };
    std::process::Command::new("explorer.exe").arg(url).spawn().is_ok()
}

/// Pictures\Wallpapers (made when missing): where chosen colours and downloaded pictures are kept.
fn folder() -> Option<PathBuf> {
    unsafe {
        let mut p = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut p) != 0 || p.is_null() {
            return None;
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        let base = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        windows_sys::Win32::System::Com::CoTaskMemFree(p as _);
        let d = PathBuf::from(base).join("Wallpapers");
        std::fs::create_dir_all(&d).ok()?;
        Some(d)
    }
}

// ---- solid colour ----

/// An 8 x 8 BMP of one colour (24-bit; 8 * 3 bytes per row needs no padding). The desktop stretches it over every monitor.
pub fn solid_bmp([r, g, b]: [u8; 3]) -> Vec<u8> {
    let (w, h) = (8u32, 8u32);
    let data = w * h * 3;
    let mut out = Vec::with_capacity(54 + data as usize);
    out.extend_from_slice(b"BM");
    out.extend((54 + data).to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(data.to_le_bytes());
    out.extend(2835i32.to_le_bytes());
    out.extend(2835i32.to_le_bytes());
    out.extend([0u8; 8]);
    for _ in 0..w * h {
        out.extend([b, g, r]);
    }
    out
}

/// The desktop colour as "#RRGGBB" while a solid colour is the background; empty while a picture is.
pub fn color_text() -> String {
    if !sys::wallpaper_name().to_ascii_lowercase().starts_with("solid-") {
        return String::new();
    }
    let c = unsafe { GetSysColor(COLOR_BACKGROUND) };
    format!("#{:02X}{:02X}{:02X}", c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF)
}

/// Lets the user pick a colour and makes it the desktop: the system colour (kept in Control Panel\Colors for the next
/// sign-in) and a one-colour picture as the wallpaper, since the desktop otherwise keeps showing Windows' cached copy of
/// the last picture. Ok(None) when cancelled, Ok(Some("#RRGGBB")) when set, Err(message) when it failed (nothing changed).
pub fn pick_color(owner: HWND) -> Result<Option<String>, String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
    static CUSTOM: std::sync::Mutex<[u32; 16]> = std::sync::Mutex::new([0xFFFFFF; 16]);
    let mut custom = CUSTOM.lock().map_err(|e| e.to_string())?;
    let mut cc: CHOOSECOLORW = unsafe { std::mem::zeroed() };
    cc.lStructSize = size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = owner;
    cc.rgbResult = unsafe { GetSysColor(COLOR_BACKGROUND) };
    cc.lpCustColors = custom.as_mut_ptr();
    cc.Flags = CC_RGBINIT | CC_FULLOPEN;
    if unsafe { ChooseColorW(&mut cc) } == 0 {
        return Ok(None);
    }
    let c = cc.rgbResult;
    let rgb = [(c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8];
    let hex = format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
    let file = folder().ok_or_else(|| t!("Нет папки «Изображения»", "No Pictures folder", ja: "ピクチャ フォルダーがありません", pt: "Não há pasta Imagens", zh: "没有“图片”文件夹", es: "No hay carpeta Imágenes", de: "Kein Ordner „Bilder“", fr: "Aucun dossier Images", tr: "Resimler klasörü yok", tw: "沒有「圖片」資料夾", ko: "사진 폴더가 없습니다").to_string())?.join(format!("solid-{hex}.bmp"));
    std::fs::write(&file, solid_bmp(rgb)).map_err(|e| e.to_string())?;
    // the colour first, so the desktop already has it when the wallpaper change makes it repaint
    let old = unsafe { GetSysColor(COLOR_BACKGROUND) };
    unsafe { SetSysColors(1, [COLOR_BACKGROUND].as_ptr(), [c].as_ptr()) };
    if !sys::set_wallpaper(&file.to_string_lossy()) {
        unsafe { SetSysColors(1, [COLOR_BACKGROUND].as_ptr(), [old].as_ptr()) };
        return Err(t!("Windows не приняла фон", "Windows refused the background", ja: "Windows が背景を受け付けませんでした", pt: "O Windows recusou o plano de fundo", zh: "Windows 拒绝了该背景", es: "Windows rechazó el fondo", de: "Windows hat den Hintergrund abgelehnt", fr: "Windows a refusé l’arrière-plan", tr: "Windows arka planı kabul etmedi", tw: "Windows 拒絕了此背景", ko: "Windows에서 배경을 받아들이지 않았습니다").into());
    }
    sys::set_hkcu_string(r"Control Panel\Colors", "Background", &format!("{} {} {}", rgb[0], rgb[1], rgb[2]));
    Ok(Some(format!("#{hex}")))
}

// ---- a picture from a link ----

/// The clipboard's text, if any.
pub fn clipboard_text(owner: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let mut s = None;
        if !h.is_null() {
            let p = GlobalLock(h as _) as *const u16;
            if !p.is_null() {
                let cap = GlobalSize(h as _) / 2; // never read past the block, even without a closing NUL
                let len = (0..cap).take_while(|&i| *p.add(i) != 0).count();
                s = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
                GlobalUnlock(h as _);
            }
        }
        CloseClipboard();
        s
    }
}

/// The address to download for a link copied in a browser: http(s) only. Unsplash and Pexels picture links lose their
/// size parameters, so the original is fetched rather than a small preview. None: not a web address.
pub fn picture_url(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.len() > 2048 || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let low = s.to_ascii_lowercase();
    let rest = low.strip_prefix("https://").or_else(|| low.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    if ["images.unsplash.com", "images.pexels.com"].contains(&host) {
        return s.split(['?', '#']).next().map(str::to_string);
    }
    Some(s.to_string())
}

/// What a downloaded file is, by its first bytes: the formats the desktop can show (GDI+ decodes them). WebP is named
/// so it can be refused with a clear message.
pub fn image_kind(b: &[u8]) -> Option<&'static str> {
    match b {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'B', b'M', ..] => Some("bmp"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// The picture a web page names for link previews (`<meta property="og:image" content="...">`), if any.
pub fn og_image(html: &str) -> Option<String> {
    let low = html.to_ascii_lowercase();
    let at = ["property=\"og:image\"", "property='og:image'"].iter().find_map(|k| low.find(k))?;
    let start = low[..at].rfind("<meta")?;
    let end = start + low[start..].find('>')?;
    let (tag, tag_low) = (&html[start..end], &low[start..end]);
    let c = tag_low.find("content=")? + "content=".len();
    let quote = tag[c..].chars().next().filter(|q| *q == '"' || *q == '\'')?;
    let rest = &tag[c + 1..];
    let url = rest[..rest.find(quote)?].replace("&amp;", "&");
    picture_url(&url)
}

/// Downloads `url` (at most MAX_BYTES, 30 s without data ends it).
fn fetch(url: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let net = InternetOpenW(wide("WinRust-settings").as_ptr(), INTERNET_OPEN_TYPE_PRECONFIG, null(), null(), 0);
        if net.is_null() {
            return Err(t!("Нет доступа к интернету", "No internet access", ja: "インターネットに接続できません", pt: "Sem acesso à internet", zh: "无法访问互联网", es: "Sin acceso a internet", de: "Kein Internetzugang", fr: "Pas d’accès à Internet", tr: "İnternet erişimi yok", tw: "無法存取網際網路", ko: "인터넷에 연결할 수 없습니다").into());
        }
        let ms: u32 = 30_000;
        for opt in [INTERNET_OPTION_CONNECT_TIMEOUT, INTERNET_OPTION_RECEIVE_TIMEOUT] {
            InternetSetOptionW(net, opt, &ms as *const u32 as _, 4);
        }
        let h = InternetOpenUrlW(net, wide(url).as_ptr(), null(), 0, INTERNET_FLAG_NO_UI | INTERNET_FLAG_NO_COOKIES | INTERNET_FLAG_RELOAD, 0);
        if h.is_null() {
            InternetCloseHandle(net);
            return Err(t!("Не удалось открыть ссылку", "Could not open the link", ja: "リンクを開けませんでした", pt: "Não foi possível abrir o link", zh: "无法打开该链接", es: "No se pudo abrir el enlace", de: "Der Link konnte nicht geöffnet werden", fr: "Impossible d’ouvrir le lien", tr: "Bağlantı açılamadı", tw: "無法開啟連結", ko: "링크를 열 수 없습니다").into());
        }
        let (mut code, mut n) = (0u32, 4u32);
        HttpQueryInfoW(h, HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER, &mut code as *mut u32 as _, &mut n, null_mut());
        if code != 0 && code != 200 {
            InternetCloseHandle(h);
            InternetCloseHandle(net);
            return Err(tf!("Сервер ответил {}", "The server answered {}", ja: "サーバーの応答: {}", pt: "O servidor respondeu {}", zh: "服务器返回 {}", es: "El servidor respondió {}", de: "Der Server antwortete {}", fr: "Le serveur a répondu {}", tr: "Sunucunun yanıtı: {}", tw: "伺服器回應 {}", ko: "서버 응답: {}", code));
        }
        let (mut out, mut buf, mut err) = (Vec::new(), vec![0u8; 64 * 1024], None);
        loop {
            let mut got = 0u32;
            if InternetReadFile(h, buf.as_mut_ptr() as _, buf.len() as u32, &mut got) == 0 {
                err = Some(t!("Загрузка прервалась", "The download stopped", ja: "ダウンロードが中断しました", pt: "O download foi interrompido", zh: "下载已中断", es: "La descarga se interrumpió", de: "Der Download wurde abgebrochen", fr: "Le téléchargement s’est interrompu", tr: "İndirme yarıda kesildi", tw: "下載已中斷", ko: "다운로드가 중단되었습니다").to_string());
                break;
            }
            if got == 0 {
                break;
            }
            out.extend_from_slice(&buf[..got as usize]);
            if out.len() > MAX_BYTES {
                err = Some(t!("Файл больше 64 МБ", "The file is larger than 64 MB", ja: "ファイルが 64 MB を超えています", pt: "O arquivo tem mais de 64 MB", zh: "文件大于 64 MB", es: "El archivo ocupa más de 64 MB", de: "Die Datei ist größer als 64 MB", fr: "Le fichier dépasse 64 Mo", tr: "Dosya 64 MB'tan büyük", tw: "檔案大於 64 MB", ko: "파일이 64MB보다 큽니다").to_string());
                break;
            }
        }
        InternetCloseHandle(h);
        InternetCloseHandle(net);
        err.map_or(Ok(out), Err)
    }
}

/// Downloads the picture a link points to, keeps it in Pictures\Wallpapers and makes it the wallpaper. A link to a web
/// page works when the page names its picture for previews; otherwise the message says how to copy the picture's own
/// address. Runs on a worker thread; the result is the message for the bottom bar.
pub fn from_link(link: &str) -> Result<String, String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, SeqCst) {
        return Err(t!("Картинка уже загружается", "A picture is already downloading", ja: "画像はすでにダウンロード中です", pt: "Uma imagem já está sendo baixada", zh: "已有图片正在下载", es: "Ya se está descargando una imagen", de: "Es wird bereits ein Bild heruntergeladen", fr: "Une image est déjà en cours de téléchargement", tr: "Zaten bir resim indiriliyor", tw: "已有圖片正在下載", ko: "이미 사진을 다운로드하는 중입니다").into());
    }
    let r = download_and_set(link);
    BUSY.store(false, SeqCst);
    r
}

/// True when the bytes look like a web page rather than a file.
fn is_html(b: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]).to_ascii_lowercase();
    head.contains("<html") || head.contains("<!doctype html") || head.contains("<head")
}

fn download_and_set(link: &str) -> Result<String, String> {
    let how = t!(
        "Ссылка ведёт на страницу, а не на картинку: нажмите на картинку правой кнопкой и выберите «Копировать адрес изображения»",
        "The link is a web page, not a picture: right-click the picture and choose \"Copy image address\"",
        ja: "リンク先は画像ではなく Web ページです。画像を右クリックし、「画像アドレスをコピー」を選んでください", pt: "O link é uma página da web, não uma imagem: clique com o botão direito na imagem e escolha \"Copiar endereço da imagem\"", zh: "该链接是网页而不是图片：请右键单击图片，然后选择“复制图片地址”", es: "El enlace es una página web, no una imagen: haz clic derecho en la imagen y elige «Copiar dirección de imagen»", de: "Der Link führt zu einer Webseite, nicht zu einem Bild: Klicken Sie mit der rechten Maustaste auf das Bild und wählen Sie „Bildadresse kopieren“", fr: "Le lien mène à une page web, pas à une image : faites un clic droit sur l’image et choisissez « Copier l’adresse de l’image »", tr: "Bağlantı bir resim değil, bir web sayfası: resme sağ tıklayıp \"Resim adresini kopyala\" seçeneğini seç", tw: "此連結是網頁而不是圖片：請以滑鼠右鍵按一下圖片，然後選擇「複製圖片位址」", ko: "이 링크는 사진이 아니라 웹 페이지입니다. 사진을 마우스 오른쪽 단추로 클릭하고 \"이미지 주소 복사\"를 선택하세요"
    );
    let url = picture_url(link).ok_or_else(|| how.to_string())?;
    let unsupported = t!("Рабочий стол показывает только JPG, PNG, BMP и GIF", "The desktop can show only JPG, PNG, BMP and GIF pictures", ja: "デスクトップに表示できるのは JPG、PNG、BMP、GIF の画像だけです", pt: "A área de trabalho só mostra imagens JPG, PNG, BMP e GIF", zh: "桌面只能显示 JPG、PNG、BMP 和 GIF 图片", es: "El escritorio solo muestra imágenes JPG, PNG, BMP y GIF", de: "Der Desktop kann nur JPG-, PNG-, BMP- und GIF-Bilder anzeigen", fr: "Le bureau n’affiche que les images JPG, PNG, BMP et GIF", tr: "Masaüstü yalnızca JPG, PNG, BMP ve GIF resimlerini gösterebilir", tw: "桌面只能顯示 JPG、PNG、BMP 和 GIF 圖片", ko: "바탕 화면에는 JPG, PNG, BMP, GIF 사진만 표시할 수 있습니다");
    let mut data = fetch(&url)?;
    if image_kind(&data).is_none() {
        if !is_html(&data) {
            return Err(unsupported.into());
        }
        let page = String::from_utf8_lossy(&data[..data.len().min(512 * 1024)]).into_owned();
        let img = og_image(&page).ok_or_else(|| how.to_string())?;
        data = fetch(&img)?;
    }
    let kind = image_kind(&data).ok_or_else(|| unsupported.to_string())?;
    if kind == "webp" {
        return Err(t!("Картинки WebP рабочий стол пока не показывает: выберите JPG или PNG", "The desktop cannot show WebP pictures yet: choose a JPG or PNG", ja: "デスクトップはまだ WebP 画像を表示できません。JPG か PNG を選んでください", pt: "A área de trabalho ainda não mostra imagens WebP: escolha um JPG ou PNG", zh: "桌面暂不能显示 WebP 图片：请选择 JPG 或 PNG", es: "El escritorio aún no muestra imágenes WebP: elige un JPG o PNG", de: "Der Desktop kann noch keine WebP-Bilder anzeigen: Wählen Sie ein JPG oder PNG", fr: "Le bureau n’affiche pas encore les images WebP : choisissez un JPG ou un PNG", tr: "Masaüstü henüz WebP resimlerini gösteremiyor: bir JPG ya da PNG seç", tw: "桌面暫時無法顯示 WebP 圖片：請選擇 JPG 或 PNG", ko: "바탕 화면은 아직 WebP 사진을 표시할 수 없습니다. JPG 또는 PNG를 선택하세요").into());
    }
    let dir = folder().ok_or_else(|| t!("Нет папки «Изображения»", "No Pictures folder", ja: "ピクチャ フォルダーがありません", pt: "Não há pasta Imagens", zh: "没有“图片”文件夹", es: "No hay carpeta Imágenes", de: "Kein Ordner „Bilder“", fr: "Aucun dossier Images", tr: "Resimler klasörü yok", tw: "沒有「圖片」資料夾", ko: "사진 폴더가 없습니다").to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let file = (0..).map(|n| dir.join(if n == 0 { format!("wallpaper-{stamp}.{kind}") } else { format!("wallpaper-{stamp}-{n}.{kind}") })).find(|f| !f.exists()).unwrap_or_default();
    std::fs::write(&file, &data).map_err(|e| e.to_string())?;
    if sys::set_wallpaper(&file.to_string_lossy()) {
        Ok(tf!("Обои изменены: {}", "Wallpaper changed: {}", ja: "壁紙を変更しました: {}", pt: "Plano de fundo alterado: {}", zh: "壁纸已更改：{}", es: "Fondo de pantalla cambiado: {}", de: "Hintergrundbild geändert: {}", fr: "Fond d’écran modifié : {}", tr: "Duvar kâğıdı değiştirildi: {}", tw: "桌布已變更：{}", ko: "배경 화면을 변경했습니다: {}", file.display()))
    } else {
        Err(t!("Windows не приняла картинку", "Windows refused the picture", ja: "Windows が画像を受け付けませんでした", pt: "O Windows recusou a imagem", zh: "Windows 拒绝了该图片", es: "Windows rechazó la imagen", de: "Windows hat das Bild abgelehnt", fr: "Windows a refusé l’image", tr: "Windows resmi kabul etmedi", tw: "Windows 拒絕了此圖片", ko: "Windows에서 사진을 받아들이지 않았습니다").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_solid_colour_is_a_valid_bmp() {
        let b = solid_bmp([0x12, 0x34, 0x56]);
        assert_eq!(b.len(), 54 + 8 * 8 * 3);
        assert_eq!(&b[..2], b"BM");
        assert_eq!(u32::from_le_bytes(b[2..6].try_into().unwrap()) as usize, b.len());
        assert_eq!(&b[54..57], &[0x56, 0x34, 0x12]); // stored blue, green, red
        assert_eq!(image_kind(&b), Some("bmp"));
    }

    #[test]
    fn only_web_links_are_downloaded_and_previews_become_originals() {
        assert_eq!(picture_url(" https://example.com/a.jpg "), Some("https://example.com/a.jpg".into()));
        assert_eq!(picture_url("https://images.unsplash.com/photo-1?ixlib=rb-4.0.3&w=1200&q=80").as_deref(), Some("https://images.unsplash.com/photo-1"));
        assert_eq!(picture_url("https://images.pexels.com/photos/4/p.jpeg?auto=compress&w=1260").as_deref(), Some("https://images.pexels.com/photos/4/p.jpeg"));
        assert_eq!(picture_url("https://example.com/a.jpg?w=10").as_deref(), Some("https://example.com/a.jpg?w=10")); // other sites keep theirs
        assert_eq!(picture_url("file:///C:/x.jpg"), None);
        assert_eq!(picture_url("C:\\x.jpg"), None);
        assert_eq!(picture_url("https://"), None);
        assert_eq!(picture_url("two words"), None);
    }

    #[test]
    fn pictures_are_recognised_by_content() {
        assert_eq!(image_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(image_kind(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(image_kind(b"GIF89a"), Some("gif"));
        assert_eq!(image_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(image_kind(b"<!DOCTYPE html>"), None);
        assert!(is_html(b"<!DOCTYPE html><html>") && !is_html(&[0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f']));
    }

    #[test]
    fn a_page_names_its_preview_picture() {
        let html = r#"<head><meta name="x" content="y"><meta property="og:image" content="https://cdn.example.com/p.jpg?a=1&amp;b=2"></head>"#;
        assert_eq!(og_image(html).as_deref(), Some("https://cdn.example.com/p.jpg?a=1&b=2"));
        assert_eq!(og_image("<META PROPERTY='og:image' CONTENT='https://x.io/i.png'>").as_deref(), Some("https://x.io/i.png"));
        assert_eq!(og_image("<p>no picture</p>"), None);
    }

    #[test]
    #[ignore] // downloads from the internet: cargo test -p rust-settings wall::tests::live -- --ignored --nocapture
    fn live_downloads() {
        for (link, want) in [
            ("https://images.unsplash.com/photo-1506744038136-46273834b3fb?ixlib=rb-4.0.3&w=1200&q=80", "jpg"),
            ("https://images.pexels.com/photos/417074/pexels-photo-417074.jpeg?auto=compress&cs=tinysrgb&w=1260", "jpg"),
        ] {
            let data = fetch(&picture_url(link).unwrap()).unwrap();
            println!("{link}: {} bytes", data.len());
            assert_eq!(image_kind(&data), Some(want));
        }
        let page = fetch("https://en.wikipedia.org/wiki/Mount_Everest").unwrap();
        let img = og_image(&String::from_utf8_lossy(&page)).unwrap();
        let data = fetch(&img).unwrap();
        println!("og:image {img}: {} bytes", data.len());
        assert!(image_kind(&data).is_some());
    }
}
