#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

pub(in crate::fly::draw) unsafe fn cached_icon(wpath: &[u16], px: i32) -> HICON {
    ICONS.with_borrow_mut(|m| {
        if let Some(&ic) = m.get(wpath) {
            if ic.is_null() && ICON_RETRY.with_borrow_mut(|r| r.insert(wpath.to_vec())) {
                enqueue_icon(wpath.to_vec(), px);
            }
            ic
        } else {
            m.insert(wpath.to_vec(), null_mut());
            enqueue_icon(wpath.to_vec(), px);
            null_mut()
        }
    })
}

pub(super) fn lerp_rect(a: RECT, b: RECT, t: f32) -> RECT {
    let lerp = |u: i32, v: i32| u + ((v - u) as f32 * t).round() as i32;
    RECT { left: lerp(a.left, b.left), top: lerp(a.top, b.top), right: lerp(a.right, b.right), bottom: lerp(a.bottom, b.bottom) }
}

pub(super) fn tile_inset(rc: RECT) -> RECT {
    RECT { left: rc.left + sc(4), top: rc.top + sc(3), right: rc.right - sc(4), bottom: rc.bottom - sc(3) }
}

pub(super) fn subtle_hover() -> u32 {
    if style().light() { mix(pal().bg, pal().dim, 0.09) } else { mix(pal().bg, pal().text, 0.06) }
}

pub(super) fn accent_argb(alpha: u32) -> u32 {
    let ac = pal().accent;
    let rgb = (ac & 255) << 16 | (ac & 0xFF00) | (ac >> 16 & 255);
    (alpha << 24) | rgb
}

pub(super) unsafe fn draw_stack_on_outline(dc: HDC, target_rc: RECT) {
    fill_outline_alpha(dc, inset(target_rc, sc(4)), accent_argb(0x26), accent_argb(0xCC), sc(2).max(1) as f32, sc(8));
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_store_banner(dc: HDC, w: i32, card: u32, hot: bool, f_glyph: HFONT, f_txt: HFONT, f_small: HFONT) {
    let sr = r(20, start_top(), w - 20, start_top() + 52);
    if RectVisible(dc, &sr) == 0 {
        return;
    }
    let tint = mix(card, pal().accent, 0.16);
    glow(dc, sr.top * 4096 + sr.left + 1_000_000, hot, sr, tint, mix(tint, pal().accent, 0.12), sc(12));
    fill(dc, RECT { left: sr.left, top: sr.top + sc(12), right: sr.left + sc(3), bottom: sr.bottom - sc(12) }, pal().accent, sc(3));
    SelectObject(dc, f_glyph);
    text(dc, "\u{E719}", RECT { left: sr.left + sc(14), right: sr.left + sc(46), ..sr }, pal().accent, DT_CENTER);
    SelectObject(dc, f_txt);
    text(dc, t!("Магазин модов", "Mod store", ja: "MOD ストア", pt: "Loja de mods", zh: "模组商店", es: "Tienda de mods", de: "Mod-Store", fr: "Boutique de mods", tr: "Mod mağazası", tw: "模組商店", uk: "Магазин модів"), RECT { left: sr.left + sc(56), top: sr.top + sc(6), right: sr.right - sc(40), bottom: sr.top + sc(28) }, pal().text, DT_LEFT);
    SelectObject(dc, f_small);
    text(dc, t!("Фишки от сообщества, проверенные модератором", "Features from the community, checked by a moderator", ja: "コミュニティ製の機能、モデレーター確認済み", pt: "Recursos da comunidade, verificados por um moderador", zh: "社区制作的功能，经审核员审核", es: "Funciones de la comunidad, revisadas por un moderador", de: "Funktionen aus der Community, von einem Moderator geprüft", fr: "Fonctionnalités proposées par la communauté et vérifiées par un modérateur", tr: "Topluluk özellikleri, moderatör kontrolünden geçmiş", tw: "社群製作的功能，經審核員審查", uk: "Фішки від спільноти, перевірені модератором"), RECT { left: sr.left + sc(56), top: sr.top + sc(27), right: sr.right - sc(40), bottom: sr.bottom - sc(6) }, pal().dim, DT_LEFT);
    SelectObject(dc, f_txt);
    text(dc, "›", RECT { left: sr.right - sc(36), right: sr.right - sc(12), ..sr }, pal().dim, DT_CENTER);
}

pub(super) unsafe fn draw_empty_start(dc: HDC, w: i32, vp_top: i32, q: &str) {
    if q.is_empty() {
        text(dc, t!("Здесь пока пусто", "Nothing here yet", ja: "まだ何もありません", pt: "Nada aqui ainda", zh: "这里还什么都没有", es: "Todavía no hay nada aquí", de: "Hier ist noch nichts", fr: "Rien pour le moment", tr: "Şimdilik burada bir şey yok", tw: "這裡還沒有任何項目", uk: "Тут поки порожньо"), r(24, vp_top + START_HEADER_H, w - 24, vp_top + START_HEADER_H + 30), pal().text, DT_LEFT);
        text(dc, t!("Перетащите приложение или файл на кнопку «Пуск», чтобы добавить", "Drag an app or file onto the Start button to add it", ja: "スタート ボタンにアプリやファイルをドラッグして追加します", pt: "Arraste um app ou arquivo para o botão Iniciar para adicionar", zh: "把应用或文件拖到“开始”按钮即可添加", es: "Arrastra una aplicación o un archivo al botón Inicio para agregarlo", de: "Ziehen Sie eine App oder Datei auf die Start-Schaltfläche, um sie hinzuzufügen", fr: "Faites glisser une application ou un fichier sur le bouton Démarrer pour l’ajouter", tr: "Eklemek için bir uygulamayı veya dosyayı Başlat düğmesine sürükleyin", tw: "將應用程式或檔案拖曳到「開始」按鈕即可新增", uk: "Перетягніть програму або файл на кнопку «Пуск», щоб додати"), r(24, vp_top + START_HEADER_H + 30, w - 24, vp_top + START_HEADER_H + 58), pal().dim, DT_LEFT);
        text(dc, t!("Или найдите приложение и добавьте его из меню по правой кнопке", "Or search an app and right-click it → Add to Start", ja: "またはアプリを検索し、右クリックして「スタートに追加」を選びます", pt: "Ou pesquise um app e use o menu do botão direito → Adicionar ao Iniciar", zh: "或者搜索应用，右键点击 → 添加到开始菜单", es: "O busca una aplicación y haz clic derecho → Agregar a Inicio", de: "Oder suchen Sie eine App und klicken Sie mit der rechten Maustaste darauf → Zu Start hinzufügen", fr: "Ou recherchez une application et faites un clic droit dessus → Ajouter à Démarrer", tr: "Ya da uygulamayı ara ve sağ tıkla → Başlat'a ekle", tw: "或搜尋應用程式並按一下右鍵 → 新增至「開始」", uk: "Або знайдіть програму та клацніть її правою кнопкою → Додати до Пуску"), r(24, vp_top + START_HEADER_H + 58, w - 24, vp_top + START_HEADER_H + 86), pal().dim, DT_LEFT);
    } else {
        text(dc, t!("Приложения не найдены", "No apps found", ja: "アプリが見つかりません", pt: "Nenhum app encontrado", zh: "未找到应用", es: "No se encontraron aplicaciones", de: "Keine Apps gefunden", fr: "Aucune application trouvée", tr: "Uygulama bulunamadı", tw: "找不到應用程式", uk: "Програми не знайдено"), r(24, vp_top, w - 24, vp_top + 40), pal().dim, DT_LEFT);
    }
}

pub(super) unsafe fn draw_pin_tile(dc: HDC, rc: RECT, item: &crate::start_pins::StartItem, apps: &[AppEntry], card: u32, f_small: HFONT, f_txt: HFONT, px: i32) {
    match item {
        crate::start_pins::StartItem::App(path) => {
            let wpath = wide(path);
            let ic = cached_icon(&wpath, px);
            if !ic.is_null() {
                crate::mac::draw_icon(dc, ic, ((rc.left + rc.right - px) / 2) as f32, (rc.top + sc(12)) as f32, px as f32, 0.0);
            }
            SelectObject(dc, f_small);
            text(dc, &app_name_for_path(apps, path), RECT { left: rc.left + sc(6), top: rc.top + sc(16) + px, right: rc.right - sc(6), bottom: rc.bottom - sc(6) }, pal().text, DT_CENTER);
            SelectObject(dc, f_txt);
        }
        crate::start_pins::StartItem::Group { name, apps: members } => {
            let box_sz = (px + sc(8)).clamp(sc(36), sc(46));
            let bx = (rc.left + rc.right - box_sz) / 2;
            let by = rc.top + sc(8);
            let box_rc = RECT { left: bx, top: by, right: bx + box_sz, bottom: by + box_sz };
            surface(dc, box_rc, mix(card, pal().text, 0.04), sc(10));
            let pad = sc(4);
            let gap = sc(2).max(1);
            let mini = ((box_sz - pad * 2 - gap) / 2).max(sc(10));
            for (m, mpath) in members.iter().take(4).enumerate() {
                let wpath = wide(mpath);
                let ic = cached_icon(&wpath, px);
                if !ic.is_null() {
                    let (mc, mr) = ((m % 2) as i32, (m / 2) as i32);
                    let mx = box_rc.left + pad + mc * (mini + gap);
                    let my = box_rc.top + pad + mr * (mini + gap);
                    crate::mac::draw_icon(dc, ic, mx as f32, my as f32, mini as f32, 0.0);
                }
            }
            SelectObject(dc, f_small);
            text(dc, name, RECT { left: rc.left + sc(6), top: box_rc.bottom + sc(4), right: rc.right - sc(6), bottom: rc.bottom - sc(6) }, pal().text, DT_CENTER);
            SelectObject(dc, f_txt);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_drag_ghost(dc: HDC, d: PinDrag, pin_items: &[crate::start_pins::StartItem], apps: &[AppEntry], card: u32, f_small: HFONT, f_txt: HFONT, px: i32) {
    let dragged_item = match d.src {
        PinDragSrc::Top(idx) => pin_items.get(idx).cloned(),
        PinDragSrc::Member { group, member } => pin_items.get(group).and_then(|it| match it {
            crate::start_pins::StartItem::Group { apps, .. } => apps.get(member).map(|p| crate::start_pins::StartItem::App(p.clone())),
            _ => None,
        }),
    };
    let Some(item) = dragged_item else { return };
    // Read live cursor position at paint time so the held icon tracks the pointer without queue lag.
    let mut cur = POINT { x: d.cur.0, y: d.cur.1 };
    if GetCursorPos(&mut cur) == 0 || ScreenToClient(FH.get(), &mut cur) == 0 {
        cur = POINT { x: d.cur.0, y: d.cur.1 };
    }
    let (gw, gh) = (sc(86), sc(PIN_H));
    let ghost = RECT { left: cur.x - gw / 2, top: cur.y - gh / 2, right: cur.x + gw / 2, bottom: cur.y + gh / 2 };
    winrust_common::dwrite::flush_text_frame();
    fill_alpha(dc, RECT { left: ghost.left - sc(2), top: ghost.top + sc(4), right: ghost.right + sc(2), bottom: ghost.bottom + sc(8) }, 0x5500_0000, sc(12));
    surface(dc, ghost, mix(card, pal().accent, 0.14), sc(10));
    draw_pin_tile(dc, ghost, &item, apps, card, f_small, f_txt, px);
}

pub(super) unsafe fn draw_start_footer(dc: HDC, w: i32, h: i32, f_glyph: HFONT, f_small: HFONT, over: Option<Act>) {
    let n = power_order().len() as i32;
    for (rc, a) in power_rects(w, h) {
        let key = rc.top * 4096 + rc.left + 1_000_000;
        match a {
            Act::Power(p) => {
                glow(dc, key, over == Some(a), rc, pal().bg, pal().hover, sc(8));
                SelectObject(dc, f_glyph);
                text(dc, power_face(p).0, rc, pal().text, DT_CENTER);
            }
            // the question after a power button: the red button does it (red even at rest), the other leaves it
            Act::PowerGo(p) => {
                let rest = mix(pal().bg, BAD, 0.45);
                fill(dc, rc, rest, sc(8));
                glow(dc, key, over == Some(a), rc, rest, BAD, sc(8));
                SelectObject(dc, f_small);
                text(dc, crate::power_verb(p), rc, pal().text, DT_CENTER);
            }
            Act::PowerNo => {
                let rest = mix(pal().bg, pal().hover, 0.6);
                fill(dc, rc, rest, sc(8));
                glow(dc, key, over == Some(a), rc, rest, pal().hover, sc(8));
                SelectObject(dc, f_small);
                text(dc, crate::power_cancel(), rc, pal().text, DT_CENTER);
            }
            _ => {}
        }
    }
    SelectObject(dc, f_small);
    let note = NOTE.with_borrow(|n| n.clone());
    let hint = if let Some(Act::Power(p)) = over {
        match p {
            0 => t!("Блокировка", "Lock", ja: "ロック", pt: "Bloquear", zh: "锁屏", es: "Bloquear", de: "Sperren", fr: "Verrouiller", tr: "Kilitle", tw: "鎖定", uk: "Блокування"),
            1 => t!("Сон", "Sleep", ja: "スリープ", pt: "Suspender", zh: "睡眠", es: "Suspender", de: "Energie sparen", fr: "Veille", tr: "Uyku", tw: "睡眠", uk: "Сон"),
            2 => t!("Перезагрузка", "Restart", ja: "再起動", pt: "Reiniciar", zh: "重启", es: "Reiniciar", de: "Neu starten", fr: "Redémarrer", tr: "Yeniden başlat", tw: "重新啟動", uk: "Перезавантаження"),
            3 => t!("Завершение работы", "Shut down", ja: "シャットダウン", pt: "Desligar", zh: "关机", es: "Apagar", de: "Herunterfahren", fr: "Arrêter", tr: "Kapat", tw: "關機", uk: "Завершити роботу"),
            5 => t!("Выход", "Sign out", ja: "サインアウト", pt: "Sair", zh: "注销", es: "Cerrar sesión", de: "Abmelden", fr: "Se déconnecter", tr: "Oturumu kapat", tw: "登出", uk: "Вихід"),
            _ => t!("Гибернация", "Hibernate", ja: "休止状態", pt: "Hibernar", zh: "休眠", es: "Hibernar", de: "Ruhezustand", fr: "Mettre en veille prolongée", tr: "Hazırda beklet", tw: "休眠", uk: "Гібернація"),
        }.to_string()
    } else {
        match CONFIRM.get() {
            p @ 0..=5 => crate::power_question(p as u8).to_string(),
            _ if !note.is_empty() => note,
            _ => std::env::var("USERNAME").unwrap_or_default(),
        }
    };
    let (room, ink) = if asks_power() { (274, pal().text) } else { (16 + 44 * n + 8, pal().dim) }; // what the buttons take
    text(dc, &hint, r(24, h - 52, w - room, h - 12), ink, DT_LEFT);
}
