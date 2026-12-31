#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::start_tiles::{tile_inset, subtle_hover, draw_stack_on_outline, draw_store_banner, draw_pin_tile, draw_tile_label, draw_list_row_text, draw_drag_ghost, draw_start_footer};
use super::start_rail::draw_start_letter_rail;
#[allow(clippy::too_many_arguments)]
pub(in crate::fly::draw) unsafe fn paint_start(dc: HDC, _k: Kind, w: i32, h: i32, f_txt: HFONT, f_small: HFONT, f_glyph: HFONT, f_semi: HFONT, f_title: HFONT, f_label: HFONT) {
    let card = card();
    let cw = phone::content_w(w);
    let icons = start_icon_sizes();
    let over = OVER.get();
    let hot = |a: Act| over == Some(a);
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| glow(dc, rc.top * 4096 + rc.left + 1_000_000, hot(a), rc, from, to, rad);
    let q = QUERY.with_borrow(|q| q.clone());
    if show_start_search() && RectVisible(dc, &r(0, 0, cw, start_top())) != 0 {
        // Search bar
        surface(dc, r(20, 20, cw - 20, 56), card, sc(36));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E721}", r(28, 20, 56, 56), pal().dim, DT_CENTER);
        SelectObject(dc, f_txt);
        let field = r(64, 20, if show_start_kbd() { cw - 64 } else { cw - 28 }, 56);
        if !ime::paint(dc, &q, field) {
            text(dc, t!("Введите для поиска", "Type to search apps", id: "Ketik untuk mencari aplikasi", ja: "アプリを検索", pt: "Digite para pesquisar apps", zh: "输入以搜索应用", es: "Escribe para buscar aplicaciones", de: "Tippen, um Apps zu suchen", fr: "Saisissez du texte pour rechercher des applications", tr: "Uygulama aramak için yazın", tw: "輸入以搜尋應用程式", uk: "Введіть для пошуку програм", ar: "اكتب للبحث في التطبيقات", pl: "Pisz, aby wyszukać aplikacje"), field, pal().dim, DT_LEFT);
        }
        if show_start_kbd() {
            let (kr, ka) = (r(cw - 58, 24, cw - 26, 52), Act::Keyboard);
            g(ka, kr, card, mix(card, pal().text, 0.1), sc(14));
            SelectObject(dc, f_glyph);
            text(dc, "\u{E765}", kr, if hot(ka) { icon_ink() } else { pal().dim }, DT_CENTER);
            SelectObject(dc, f_txt);
        }
    }
    // Optional mod store banner
    if store_on() { draw_store_banner(dc, cw, card, hot(Act::Store), f_glyph, f_txt, f_small); }
    let vp_top = list_y();
    let vp_bot = start_vp_bottom();
    let hov = subtle_hover();
    // Before APPS is locked: paint_start_letters lays out the list and acquires APPS.
    if start_letters_active() {
        let saved = SaveDC(dc);
        IntersectClipRect(dc, 0, sc(vp_top), sc(cw), sc(vp_bot));
        paint_start_letters(dc, cw, over, hov, f_title, f_semi, f_txt);
        RestoreDC(dc, saved);
        if RectVisible(dc, &r(0, vp_bot, cw, h)) != 0 { draw_start_footer(dc, cw, h, f_glyph, f_small, over); }
        if phone::panel_on() { paint_phone_panel(dc, w, h, card, over, f_glyph, f_txt, f_small, f_semi); }
        return;
    }

    let active_drag = PIN_DRAG.get().filter(|d| d.active);
    let drag_on = active_drag.is_some();
    let sy = SCROLL_Y.get();
    let layout = start_layout(cw);
    let f = &layout.filtered;
    let pin_items = lock_pins().items.clone();
    let drop_preview = active_drag.and_then(|d| pin_drop_preview(cw, d));
    warm_pin_names(&pin_items);
    let apps = lock_apps();
    let chosen = CHOSEN.get();
    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, sc(vp_top), sc(cw), sc(vp_bot));

    if layout.pin_count == 0 && layout.app_count == 0 {
        if q.is_empty() {
            text(dc, t!("Здесь пока пусто", "Nothing here yet", id: "Belum ada apa pun di sini", ja: "まだ何もありません", pt: "Nada aqui ainda", zh: "这里还什么都没有", es: "Todavía no hay nada aquí", de: "Hier ist noch nichts", fr: "Rien pour le moment", tr: "Şimdilik burada bir şey yok", tw: "這裡還沒有任何項目", uk: "Тут поки порожньо", ar: "لا شيء هنا بعد", pl: "Na razie nic tu nie ma"), r(24, vp_top + START_HEADER_H, cw - 24, vp_top + START_HEADER_H + 30), pal().text, DT_LEFT);
            text(dc, t!("Перетащите приложение или файл на кнопку «Пуск», чтобы добавить", "Drag an app or file onto the Start button to add it", id: "Seret aplikasi atau file ke tombol Mulai untuk menambahkannya", ja: "スタート ボタンにアプリやファイルをドラッグして追加します", pt: "Arraste um app ou arquivo para o botão Iniciar para adicionar", zh: "把应用或文件拖到“开始”按钮即可添加", es: "Arrastra una aplicación o un archivo al botón Inicio para agregarlo", de: "Ziehen Sie eine App oder Datei auf die Start-Schaltfläche, um sie hinzuzufügen", fr: "Faites glisser une application ou un fichier sur le bouton Démarrer pour l’ajouter", tr: "Eklemek için bir uygulamayı veya dosyayı Başlat düğmesine sürükleyin", tw: "將應用程式或檔案拖曳到「開始」按鈕即可新增", uk: "Перетягніть програму або файл на кнопку «Пуск», щоб додати", ar: "اسحب تطبيقًا أو ملفًا إلى زر ابدأ لإضافته", pl: "Przeciągnij aplikację lub plik na przycisk Start, aby je dodać"), r(24, vp_top + START_HEADER_H + 30, cw - 24, vp_top + START_HEADER_H + 58), pal().dim, DT_LEFT);
            text(dc, t!("Или найдите приложение и добавьте его из меню по правой кнопке", "Or search an app and right-click it → Add to Start", id: "Atau cari aplikasi lalu klik kanan → Tambahkan ke Mulai", ja: "またはアプリを検索し、右クリックして「スタートに追加」を選びます", pt: "Ou pesquise um app e use o menu do botão direito → Adicionar ao Iniciar", zh: "或者搜索应用，右键点击 → 添加到开始菜单", es: "O busca una aplicación y haz clic derecho → Agregar a Inicio", de: "Oder suchen Sie eine App und klicken Sie mit der rechten Maustaste darauf → Zu Start hinzufügen", fr: "Ou recherchez une application et faites un clic droit dessus → Ajouter à Démarrer", tr: "Ya da uygulamayı ara ve sağ tıkla → Başlat'a ekle", tw: "或搜尋應用程式並按一下右鍵 → 新增至「開始」", uk: "Або знайдіть програму та клацніть її правою кнопкою → Додати до Пуску", ar: "أو ابحث عن تطبيق وانقر عليه بزر الفأرة الأيمن ← إضافة إلى ابدأ", pl: "Albo wyszukaj aplikację i kliknij ją prawym przyciskiem → Dodaj do menu Start"), r(24, vp_top + START_HEADER_H + 58, cw - 24, vp_top + START_HEADER_H + 86), pal().dim, DT_LEFT);
        } else {
            text(dc, t!("Приложения не найдены", "No apps found", id: "Tidak ada aplikasi ditemukan", ar: "لم يتم العثور على تطبيقات", ja: "アプリが見つかりません", pt: "Nenhum app encontrado", zh: "未找到应用", es: "No se encontraron aplicaciones", de: "Keine Apps gefunden", fr: "Aucune application trouvée", tr: "Uygulama bulunamadı", tw: "找不到應用程式", uk: "Програми не знайдено", pl: "Nie znaleziono aplikacji"), r(24, vp_top, cw - 24, vp_top + 40), pal().dim, DT_LEFT);
        }
    }

    let now = std::time::Instant::now();
    for (node_idx, node) in layout.nodes.iter().enumerate() {
        match node {
            StartNode::SectionHeader { text: heading, top, bottom, hint } => {
                let rc = start_node_rect(24, *top + 2, cw - 24, *bottom - 6, sy);
                if RectVisible(dc, &rc) != 0 {
                    SelectObject(dc, f_semi);
                    text(dc, heading, rc, pal().text, DT_LEFT);
                    if let Some((label, right)) = hint {
                        let width = winrust_common::dwrite::measure_text(dc, heading, 0, DT_SINGLELINE | DT_NOPREFIX).0;
                        let area = RECT { left: rc.left + width + sc(12), right: sc(*right), ..rc };
                        if area.left < area.right {
                            SelectObject(dc, f_small);
                            text(dc, label, area, pal().dim, DT_LEFT);
                        }
                    }
                    SelectObject(dc, f_txt);
                }
            }
            StartNode::LetterHeader { label, top, bottom } => {
                let row_rc = start_node_rect(12, *top, cw - 12, *bottom, sy);
                if RectVisible(dc, &row_rc) != 0 {
                    let is_hot = !drag_on && over == Some(Act::LetterHeader(node_idx));
                    row_glow(dc, 5_000_000 + node_idx as i32, is_hot, row_rc, pal().bg, hov, sc(6));
                    SelectObject(dc, f_label);
                    text(dc, label, start_node_rect(24, *top, cw - 24, *bottom, sy), pal().text, DT_LEFT);
                    SelectObject(dc, f_txt);
                }
            }
            StartNode::PinTile { idx, left, top, right, bottom } => {
                if active_drag.is_some_and(|d| d.src == PinDragSrc::Top(*idx)) {
                    continue;
                }
                let Some(item) = pin_items.get(*idx) else { continue };
                let (gx, gy) = tile_glide_offset(&pin_item_glide_key(item), now);
                let rc = start_node_rect(*left, *top, *right, *bottom, sy);
                let rc = RECT { left: rc.left + gx, top: rc.top + gy, right: rc.right + gx, bottom: rc.bottom + gy };
                if RectVisible(dc, &rc) == 0 {
                    continue; // scrolled away, or not part of this frame
                }
                let box_rc = tile_inset(rc);
                let pulse = match item {
                    crate::start_pins::StartItem::App(path) => JUST.with_borrow(|j| {
                        let age = now_ms().saturating_sub(j.1) as f32 / 1200.0;
                        if winrust_common::motion::enabled() && age < 1.0 && !j.0.is_empty() && path.eq_ignore_ascii_case(&j.0) { (1.0 - age) * (1.0 - age) } else { 0.0 }
                    }),
                    _ => 0.0,
                };
                let sel = chosen && *idx == SEL.get() && OPEN_PIN_GROUP.get().is_none();
                let base = if sel { mix(pal().bg, pal().accent, 0.12) } else { pal().bg };
                if pulse > 0.0 || sel {
                    BUSY.set(BUSY.get() || pulse > 0.0);
                    fill(dc, box_rc, mix(base, pal().accent, 0.45 * pulse), sc(8));
                }
                let is_hot = !drag_on && over == Some(Act::PinItem(*idx));
                row_glow(dc, 2_000_000 + *idx as i32, is_hot, box_rc, base, if sel { mix(hov, pal().accent, 0.16) } else { hov }, sc(8));
                draw_pin_tile(dc, rc, item, &apps, card, f_small, f_txt, icons.pin);
            }
            StartNode::AppRow { idx, left, top, right, bottom, tile } => {
                let rc = start_node_rect(*left, *top, *right, *bottom, sy);
                if RectVisible(dc, &rc) == 0 {
                    continue; // scrolled away, or not part of this frame
                }
                let Some(app) = f.get(*idx).and_then(|&ai| apps.get(ai)) else { continue };
                let box_rc = if *tile { tile_inset(rc) } else { rc };
                let pulse = JUST.with_borrow(|j| {
                    let age = now_ms().saturating_sub(j.1) as f32 / 1200.0;
                    if age < 1.0 && !j.0.is_empty() && app.path == wide(&j.0) { (1.0 - age) * (1.0 - age) } else { 0.0 }
                });
                let sel = chosen && (layout.pin_count + *idx) == SEL.get() && OPEN_PIN_GROUP.get().is_none();
                let base = if sel { mix(pal().bg, pal().accent, 0.12) } else { pal().bg };
                if pulse > 0.0 || sel {
                    BUSY.set(BUSY.get() || pulse > 0.0);
                    fill(dc, box_rc, mix(base, pal().accent, 0.45 * pulse), sc(8));
                }
                let is_hot = !drag_on && over == Some(Act::App(*idx));
                row_glow(dc, 3_000_000 + *idx as i32, is_hot, box_rc, base, if sel { mix(hov, pal().accent, 0.16) } else { hov }, sc(8));
                if sel && !*tile {
                    fill(dc, RECT { left: rc.left, top: rc.top + sc(10), right: rc.left + sc(3), bottom: rc.bottom - sc(10) }, pal().accent, sc(3));
                }
                let recent = layout.horizontal_recent && *idx < layout.recent_count;
                let icon_size = if recent { icons.recent.min((rc.right - rc.left - sc(8)).max(1)) } else if *tile { icons.pin } else { icons.list };
                let folder = app.path_str.strip_prefix(GROUP);
                if folder.is_some() {
                    SelectObject(dc, f_glyph);
                    let at = if *tile { RECT { top: rc.top + sc(10), bottom: rc.top + sc(10) + icon_size, ..rc } } else { RECT { left: rc.left + sc(10), right: rc.left + sc(38), ..rc } };
                    text(dc, if folder == Some(lock_open_group().as_str()) { "\u{E70D}" } else { "\u{E8B7}" }, at, pal().accent, DT_CENTER);
                    SelectObject(dc, f_txt);
                } else {
                    let ic = cached_icon(&app.path, icons.pin);
                    if !ic.is_null() {
                        let (ix, iy) = if *tile { ((rc.left + rc.right - icon_size) / 2, rc.top + sc(if recent { 7 } else { 10 })) } else { (rc.left + sc(12), (rc.top + rc.bottom - icon_size) / 2) };
                        crate::mac::draw_icon(dc, ic, ix as f32, iy as f32, icon_size as f32, 0.0);
                    }
                }
                if *tile {
                    SelectObject(dc, f_small);
                    let inset = sc(if recent { 6 } else { 4 }).min((rc.right - rc.left) / 4);
                    let label_rc = RECT { left: rc.left + inset, top: rc.top + sc(if recent { 11 } else { 14 }) + icon_size, right: rc.right - inset, bottom: rc.bottom - sc(4) };
                    if recent { text(dc, &app.name, label_rc, pal().text, DT_CENTER); } else { draw_tile_label(dc, &app.name, label_rc); }
                    SelectObject(dc, f_txt);
                    continue;
                }
                let kind = if sel && !q.is_empty() { "Enter ↵" } else if app.is_store { t!("Приложение", "App", id: "Aplikasi", ar: "تطبيق", ja: "アプリ", pt: "App", ar: "تطبيق", zh: "应用", es: "Aplicación", fr: "Application", tr: "Uygulama", tw: "應用程式", uk: "Програма", de: "App", pl: "Aplikacja") } else { "" };
                draw_list_row_text(dc, rc, rc.left + sc(46), &app.name, kind, f_txt, f_small);
            }
        }
    }

    if let Some((target, crate::start_pins::DropAction::StackOn(_), target_rc)) = drop_preview {
        if active_drag.is_some_and(|d| d.src != PinDragSrc::Top(target)) {
            draw_stack_on_outline(dc, target_rc);
        }
    }

    RestoreDC(dc, saved);
    draw_start_letter_rail(dc, cw, &layout, sy, vp_top, vp_bot, card, f_txt, f_semi, f_small, over);
    if RectVisible(dc, &r(0, vp_bot, cw, h)) != 0 {
        draw_start_footer(dc, cw, h, f_glyph, f_small, over);
    }

    if q.is_empty() {
        paint_open_group(dc, cw, h, &apps, card, f_small, f_txt, f_title, icons.pin, active_drag);
        if let Some(d) = active_drag {
            draw_drag_ghost(dc, d, &pin_items, &apps, card, f_small, f_txt, icons.pin);
        }
    }
    if phone::panel_on() {
        paint_phone_panel(dc, w, h, card, over, f_glyph, f_txt, f_small, f_semi);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_phone_panel(dc: HDC, w: i32, h: i32, card: u32, over: Option<Act>, f_glyph: HFONT, f_txt: HFONT, f_small: HFONT, f_semi: HFONT) {
    let rect = phone::panel_rect(w, h);
    surface(dc, rect, mix(card, pal().text, 0.04), sc(18));
    let Some(phone) = phone::find() else { return };
    let x0 = w - phone::PANEL_W;
    let badge = r(x0 + 16, 28, x0 + 60, 72);
    fill(dc, badge, mix(card, pal().accent, 0.18), sc(22));
    SelectObject(dc, f_glyph);
    text(dc, "\u{E8EA}", badge, pal().accent, DT_CENTER);
    SelectObject(dc, f_semi);
    text(dc, &phone.name, r(x0 + 72, 28, w - 18, 52), pal().text, DT_LEFT | DT_END_ELLIPSIS);
    SelectObject(dc, f_small);
    text(dc, t!("Телефон", "Phone", id: "Telepon", ar: "هاتف", ja: "スマートフォン", pt: "Telefone", zh: "手机", cs: "Telefon", es: "Teléfono", de: "Smartphone", fr: "Téléphone", tr: "Telefon", tw: "手機", ko: "휴대폰", uk: "Телефон", pl: "Telefon"), r(x0 + 72, 50, w - 18, 70), pal().dim, DT_LEFT);
    for (rc, act, glyph, label) in [
        (phone::send_rect(w, h), Act::PhoneSend, "\u{E724}", t!("Отправить файл", "Send file", id: "Kirim file", ar: "إرسال ملف", ja: "ファイルを送信", pt: "Enviar arquivo", zh: "发送文件", cs: "Odeslat soubor", es: "Enviar archivo", de: "Datei senden", fr: "Envoyer un fichier", tr: "Dosya gönder", tw: "傳送檔案", ko: "파일 보내기", uk: "Надіслати файл", pl: "Wyślij plik")),
        (phone::photos_rect(w, h), Act::PhonePhotos, "\u{E91B}", t!("Фото телефона", "Phone photos", id: "Foto telepon", ar: "صور الهاتف", ja: "スマートフォンの写真", pt: "Fotos do telefone", zh: "手机照片", cs: "Fotky telefonu", es: "Fotos del teléfono", de: "Smartphone-Fotos", fr: "Photos du téléphone", tr: "Telefon fotoğrafları", tw: "手機照片", ko: "휴대폰 사진", uk: "Фото телефону", pl: "Zdjęcia z telefonu")),
    ] {
        let hot = over == Some(act);
        let base = mix(card, pal().text, if hot { 0.14 } else { 0.06 });
        fill(dc, rc, base, sc(12));
        SelectObject(dc, f_glyph);
        text(dc, glyph, RECT { left: rc.left + sc(12), right: rc.left + sc(44), ..rc }, pal().accent, DT_CENTER);
        SelectObject(dc, f_txt);
        text(dc, label, RECT { left: rc.left + sc(48), right: rc.right - sc(8), ..rc }, pal().text, DT_LEFT | DT_END_ELLIPSIS);
    }
    SelectObject(dc, f_small);
    text(dc, &phone::status(), r(x0 + 16, 236, w - 16, h - 24), pal().dim, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_END_ELLIPSIS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::io::{ErrorKind, Read};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    struct TempDirGuard(PathBuf);
    impl TempDirGuard {
        fn create(prefix: &str) -> Self {
            let pid = std::process::id();
            for attempt in 0..100u32 {
                let path = std::env::temp_dir().join(format!("{prefix}-{pid}-{attempt}"));
                match std::fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("failed to create temp dir {}: {err}", path.display()),
                }
            }
            panic!("exhausted temp dir attempts for prefix {prefix}");
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct MemoryDc {
        dc: HDC,
        bmp: HBITMAP,
        old_bmp: HGDIOBJ,
        old_font: HGDIOBJ,
        font: HFONT,
    }
    impl MemoryDc {
        unsafe fn new(w: i32, h: i32) -> Self {
            let screen = GetDC(null_mut());
            assert!(!screen.is_null(), "GetDC(NULL) returned null");
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            ReleaseDC(null_mut(), screen);
            assert!(!dc.is_null() && !bmp.is_null(), "failed to create memory DC/bitmap");
            let old_bmp = SelectObject(dc, bmp as _);
            assert!(!old_bmp.is_null(), "SelectObject(bitmap) failed");
            let font = GetStockObject(DEFAULT_GUI_FONT) as HFONT;
            assert!(!font.is_null(), "GetStockObject(DEFAULT_GUI_FONT) returned null");
            let old_font = SelectObject(dc, font as _);
            assert!(!old_font.is_null(), "SelectObject(font) failed");
            Self { dc, bmp, old_bmp, old_font, font }
        }
    }
    impl Drop for MemoryDc {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old_font);
                SelectObject(self.dc, self.old_bmp);
                DeleteObject(self.bmp as _);
                DeleteDC(self.dc);
            }
        }
    }

    #[test]
    fn paint_start_with_active_letter_grid_does_not_deadlock() {
        const CHILD: &str = "WINRUST_LETTER_GRID_PAINT_TEST_CHILD";
        if std::env::var_os(CHILD).as_deref() != Some(OsStr::new("1")) {
            let profile = TempDirGuard::create("winrust-letter-grid-paint");
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "fly::draw::pages::start::tests::paint_start_with_active_letter_grid_does_not_deadlock",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("APPDATA", &profile.0)
                .env("WINRUST_STYLE", "win11-light")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();

            let mut out_pipe = child.stdout.take().unwrap();
            let mut err_pipe = child.stderr.take().unwrap();
            let out_reader = std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = out_pipe.read_to_end(&mut buf);
                buf
            });
            let err_reader = std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = err_pipe.read_to_end(&mut buf);
                buf
            });

            let deadline = Instant::now() + Duration::from_secs(30);
            let mut status = None;
            while Instant::now() < deadline {
                if let Some(exit) = child.try_wait().unwrap() {
                    status = Some(exit);
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let timed_out = status.is_none();
            if timed_out {
                if let Err(err) = child.kill() {
                    if child.try_wait().unwrap().is_none() {
                        panic!("failed to terminate timed-out child test: {err}");
                    }
                }
            }
            let status = status.unwrap_or_else(|| child.wait().unwrap());
            let stdout = String::from_utf8_lossy(&out_reader.join().unwrap()).into_owned();
            let stderr = String::from_utf8_lossy(&err_reader.join().unwrap()).into_owned();
            assert!(!timed_out, "child test timed out after 30s\n{stdout}\n{stderr}");
            assert!(
                status.success() && stdout.contains("1 passed"),
                "child test failed ({status})\n{stdout}\n{stderr}",
            );
            return;
        }

        assert!(
            !crate::mac() && style() != i18n::style::Style::Win7,
            "isolated child must use default Windows style"
        );
        let prefs = crate::start_prefs::current();
        assert!(
            prefs.group_by_initial,
            "isolated child must use default grouped Start preferences"
        );

        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || unsafe {
            let mut token = 0;
            let mut startup: GdiplusStartupInput = zeroed();
            startup.GdiplusVersion = 1;
            assert_eq!(GdiplusStartup(&mut token, &startup, null_mut()), 0);

            SCALE.set(1.0);
            BAR_ROOM.set(640);
            QUERY.set(String::new());
            QUERY_GEN.set(QUERY_GEN.get().wrapping_add(1));
            OPEN_PIN_GROUP.set(None);
            FILTER_CACHE.set(None);
            toggle_start_letters();
            assert!(start_letters_active(), "letter grid must be active to exercise paint_start_letters");

            let surface = MemoryDc::new(560, 640);
            let f = surface.font;
            paint_start(surface.dc, Kind::Start, 560, 640, f, f, f, f, f, f);
            close_start_letters();
            let _ = tx.send(());
        });

        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(()) => worker.join().unwrap(),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                eprintln!("paint_start timed out while painting active letter grid (possible re-entrant APPS lock)");
                std::process::exit(2);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => worker.join().unwrap(),
        }
    }
}
