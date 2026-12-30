//! Shared localized labels (`t!()`) and crisp GDI+ vector icons for classic XP and Win7 Start menus.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawRectangle};

/// Localized label for a `START_LINKS` entry index across all supported languages.
pub(crate) fn link_label(idx: usize) -> &'static str {
    match idx {
        0 => t!("Проводник", "File Explorer", es: "Explorador de archivos", de: "Datei-Explorer", fr: "Explorateur de fichiers", ja: "エクスプローラー", pt: "Explorador de Arquivos", zh: "文件资源管理器", tw: "檔案總管", uk: "Провідник"),
        1 => t!("Загрузки", "Downloads", es: "Descargas", de: "Downloads", fr: "Téléchargements", ja: "ダウンロード", pt: "Downloads", zh: "下载", tw: "下載", uk: "Завантаження"),
        2 => t!("Документы", "Documents", es: "Documentos", de: "Dokumente", fr: "Documents", ja: "ドキュメント", pt: "Documentos", zh: "文档", tw: "文件", uk: "Документи"),
        3 => t!("Изображения", "Pictures", es: "Imágenes", de: "Bilder", fr: "Images", ja: "ピクチャ", pt: "Imagens", zh: "图片", tw: "圖片", uk: "Зображення"),
        4 => t!("Музыка", "Music", es: "Música", de: "Musik", fr: "Musique", ja: "ミュージック", pt: "Música", zh: "音乐", tw: "音樂", uk: "Музика"),
        5 => t!("Видео", "Videos", es: "Videos", de: "Videos", fr: "Vidéos", ja: "ビデオ", pt: "Vídeos", zh: "视频", tw: "影片", uk: "Відео"),
        6 => t!("Параметры", "Settings", es: "Configuración", de: "Einstellungen", fr: "Paramètres", ja: "設定", pt: "Configurações", zh: "设置", tw: "設定", uk: "Параметри"),
        7 => t!("Microsoft Store", "Microsoft Store", es: "Microsoft Store", de: "Microsoft Store", fr: "Microsoft Store", ja: "Microsoft Store", pt: "Microsoft Store", zh: "Microsoft Store", tw: "Microsoft Store", uk: "Microsoft Store"),
        8 => t!("Установленные приложения", "Installed apps", es: "Aplicaciones instaladas", de: "Installierte Apps", fr: "Applications installées", ja: "インストールされているアプリ", pt: "Aplicativos instalados", zh: "已安装的应用", tw: "已安裝的應用程式", uk: "Установлені програми"),
        9 => t!("Терминал", "Terminal", es: "Terminal", de: "Terminal", fr: "Terminal", ja: "ターミナル", pt: "Terminal", zh: "终端", tw: "終端機", uk: "Термінал"),
        10 => t!("Диспетчер задач", "Task Manager", es: "Administrador de tareas", de: "Task-Manager", fr: "Gestionnaire des tâches", ja: "タスク マネージャー", pt: "Gerenciador de Tarefas", zh: "任务管理器", tw: "工作管理員", uk: "Диспетчер завдань"),
        11 => t!("Панель управления", "Control Panel", es: "Panel de control", de: "Systemsteuerung", fr: "Panneau de configuration", ja: "コントロール パネル", pt: "Painel de Controle", zh: "控制面板", tw: "控制台", uk: "Панель керування"),
        12 => t!("Диспетчер устройств", "Device Manager", es: "Administrador de dispositivos", de: "Geräte-Manager", fr: "Gestionnaire de périphériques", ja: "デバイス マネージャー", pt: "Gerenciador de Dispositivos", zh: "设备管理器", tw: "裝置管理員", uk: "Диспетчер пристроїв"),
        13 => t!("Сеть", "Network", es: "Red", de: "Netzwerk", fr: "Réseau", ja: "ネットワーク", pt: "Rede", zh: "网络", tw: "網路", uk: "Мережа"),
        14 => t!("Электропитание", "Power options", es: "Opciones de energía", de: "Energieoptionen", fr: "Options d’alimentation", ja: "電源オプション", pt: "Opções de Energia", zh: "电源选项", tw: "電源選項", uk: "Електроживлення"),
        15 => t!("Управление дисками", "Disk Management", es: "Administración de discos", de: "Datenträgerverwaltung", fr: "Gestion des disques", ja: "ディスクの管理", pt: "Gerenciamento de Disco", zh: "磁盘管理", tw: "磁碟管理", uk: "Керування дисками"),
        16 => t!("Управление компьютером", "Computer Management", es: "Administración de equipos", de: "Computerverwaltung", fr: "Gestion de l’ordinateur", ja: "コンピューターの管理", pt: "Gerenciamento do Computador", zh: "计算机管理", tw: "電腦管理", uk: "Керування комп’ютером"),
        17 => t!("Просмотр событий", "Event Viewer", es: "Visor de eventos", de: "Ereignisanzeige", fr: "Observateur d’événements", ja: "イベント ビューアー", pt: "Visualizador de Eventos", zh: "事件查看器", tw: "事件檢視器", uk: "Перегляд подій"),
        18 => t!("О системе", "About this PC", es: "Acerca de este equipo", de: "Info zu diesem PC", fr: "À propos de ce PC", ja: "この PC について", pt: "Sobre este PC", zh: "关于本机", tw: "關於本機", uk: "Про систему"),
        19 => t!("Центр мобильности", "Mobility Center", es: "Centro de movilidad", de: "Mobilitätscenter", fr: "Centre de mobilité", ja: "モビリティ センター", pt: "Central de Mobilidade", zh: "移动中心", tw: "行動中心", uk: "Центр мобільності"),
        20 => t!("Выполнить", "Run", es: "Ejecutar", de: "Ausführen", fr: "Exécuter", ja: "ファイル名を指定して実行", pt: "Executar", zh: "运行", tw: "執行", uk: "Виконати"),
        21 => t!("Корзина", "Recycle Bin", es: "Papelera de reciclaje", de: "Papierkorb", fr: "Corbeille", ja: "ごみ箱", pt: "Lixeira", zh: "回收站", tw: "資源回收筒", uk: "Кошик"),
        _ => i18n::style::START_LINKS.get(idx).map_or("", |e| e.2),
    }
}

fn argb(c: u32) -> u32 { 0xFF00_0000 | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF) }

unsafe fn with_pen(dc: HDC, color: u32, stroke: f32, draw: impl FnOnce(*mut GpGraphics, *mut GpPen)) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(argb(color), stroke, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        draw(g, pen);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

/// Paints a crisp vector power symbol (open top circle + vertical stem) centered in `rc`.
pub(crate) unsafe fn paint_power_icon(dc: HDC, rc: RECT, color: u32) {
    let s = ((rc.right - rc.left).min(rc.bottom - rc.top) - sc(4)).clamp(sc(10), sc(15)) as f32;
    let (cx, cy, r, stroke) = ((rc.left + rc.right) as f32 * 0.5, (rc.top + rc.bottom) as f32 * 0.5, s * 0.42, (s * 0.13).max(1.4));
    with_pen(dc, color, stroke, |g, pen| {
        GdipDrawArc(g, pen, cx - r, cy - r + 0.5, r * 2.0, r * 2.0, -55.0, 290.0);
        GdipDrawLine(g, pen, cx, cy - r - stroke * 0.5, cx, cy - r * 0.05);
    });
}

/// Paints a crisp filled right-pointing triangle (`▸`) centered in `rc`.
pub(crate) unsafe fn paint_right_triangle(dc: HDC, rc: RECT, color: u32) {
    use windows_sys::Win32::Graphics::Gdi as g;
    let (cx, cy, hh, hw) = ((rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2, sc(4).max(3), sc(3).max(2));
    let pts = [POINT { x: cx - hw, y: cy - hh }, POINT { x: cx + hw, y: cy }, POINT { x: cx - hw, y: cy + hh }];
    let (pen, brush) = (g::CreatePen(g::PS_SOLID, 1, color), g::CreateSolidBrush(color));
    let (op, ob) = (g::SelectObject(dc as _, pen), g::SelectObject(dc as _, brush));
    g::Polygon(dc as _, pts.as_ptr() as _, 3);
    g::SelectObject(dc as _, op); g::SelectObject(dc as _, ob);
    g::DeleteObject(pen); g::DeleteObject(brush);
}

/// Paints a crisp 16-DIP vector icon for a right-column `START_LINKS` index with zero font clipping.
pub(crate) unsafe fn paint_link_icon(dc: HDC, rc: RECT, idx: usize, color: u32) {
    let s = ((rc.right - rc.left).min(rc.bottom - rc.top) - sc(6)).clamp(sc(11), sc(15)) as f32;
    let (x, y, stroke) = ((rc.left + rc.right) as f32 * 0.5 - s * 0.5, (rc.top + rc.bottom) as f32 * 0.5 - s * 0.5, (s * 0.105).max(1.25));
    let ln = |g, p, x1, y1, x2, y2| { GdipDrawLine(g, p, x + s * x1, y + s * y1, x + s * x2, y + s * y2); };
    with_pen(dc, color, stroke, |g, p| match idx {
        0 | 3 | 4 | 5 => {
            GdipDrawRectangle(g, p, x + s * 0.08, y + s * 0.24, s * 0.84, s * 0.60);
            ln(g, p, 0.08, 0.24, 0.20, 0.12); ln(g, p, 0.20, 0.12, 0.44, 0.12); ln(g, p, 0.44, 0.12, 0.52, 0.24);
        }
        1 => {
            ln(g, p, 0.50, 0.12, 0.50, 0.66); ln(g, p, 0.28, 0.46, 0.50, 0.68);
            ln(g, p, 0.72, 0.46, 0.50, 0.68); ln(g, p, 0.16, 0.84, 0.84, 0.84);
        }
        2 => {
            GdipDrawRectangle(g, p, x + s * 0.18, y + s * 0.10, s * 0.64, s * 0.80);
            ln(g, p, 0.30, 0.36, 0.70, 0.36); ln(g, p, 0.30, 0.56, 0.70, 0.56); ln(g, p, 0.30, 0.74, 0.56, 0.74);
        }
        6 | 11 | 12 | 15 | 16 => {
            GdipDrawEllipse(g, p, x + s * 0.18, y + s * 0.18, s * 0.64, s * 0.64);
            GdipDrawEllipse(g, p, x + s * 0.36, y + s * 0.36, s * 0.28, s * 0.28);
            ln(g, p, 0.50, 0.04, 0.50, 0.18); ln(g, p, 0.50, 0.82, 0.50, 0.96);
            ln(g, p, 0.04, 0.50, 0.18, 0.50); ln(g, p, 0.82, 0.50, 0.96, 0.50);
        }
        7 => {
            GdipDrawRectangle(g, p, x + s * 0.14, y + s * 0.30, s * 0.72, s * 0.58);
            GdipDrawArc(g, p, x + s * 0.32, y + s * 0.10, s * 0.36, s * 0.38, 180.0, 180.0);
        }
        8 => {
            for (rx, ry) in [(0.12, 0.12), (0.56, 0.12), (0.12, 0.56), (0.56, 0.56)] {
                GdipDrawRectangle(g, p, x + s * rx, y + s * ry, s * 0.32, s * 0.32);
            }
        }
        9 | 20 => {
            GdipDrawRectangle(g, p, x + s * 0.08, y + s * 0.16, s * 0.84, s * 0.68);
            ln(g, p, 0.24, 0.36, 0.42, 0.50); ln(g, p, 0.42, 0.50, 0.24, 0.64); ln(g, p, 0.48, 0.64, 0.74, 0.64);
        }
        10 | 17 => {
            GdipDrawRectangle(g, p, x + s * 0.08, y + s * 0.16, s * 0.84, s * 0.68);
            ln(g, p, 0.16, 0.56, 0.34, 0.56); ln(g, p, 0.34, 0.56, 0.46, 0.30);
            ln(g, p, 0.46, 0.30, 0.60, 0.70); ln(g, p, 0.60, 0.70, 0.70, 0.52); ln(g, p, 0.70, 0.52, 0.84, 0.52);
        }
        _ => {
            GdipDrawRectangle(g, p, x + s * 0.12, y + s * 0.16, s * 0.76, s * 0.68);
            ln(g, p, 0.12, 0.34, 0.88, 0.34);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_classic_start_link_has_non_empty_localized_label() {
        for i in 0..i18n::style::START_LINKS.len() {
            assert!(!link_label(i).trim().is_empty(), "link {i} label must not be empty");
        }
        for i in i18n::style::start_links(i18n::style::START_LINKS_DEFAULT) {
            assert!(!link_label(i).trim().is_empty(), "default link {i} label must not be empty");
        }
    }
}
