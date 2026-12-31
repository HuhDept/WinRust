//! Compact native Smart Boost settings dialog: threshold, auto-scan interval, opt-in notifications
//! and the confirm-before-cleaning switch, persisted in widgets.txt.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::t;

const ID_SAVE: i32 = 1;
const ID_CANCEL: i32 = 2;
const ID_THRESHOLD: i32 = 101;
const ID_INTERVAL: i32 = 102;
const ID_NOTIFY: i32 = 103;
const ID_CONFIRM: i32 = 104;
const ID_THRESHOLD_LABEL: i32 = 110;
const ID_INTERVAL_LABEL: i32 = 111;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn add_control(parent: HWND, class: &str, text: &str, style: u32, id: i32, font: isize) -> HWND {
    unsafe {
        let cls = wide(class);
        let txt = wide(text);
        let h = CreateWindowExW(0, cls.as_ptr(), txt.as_ptr(), style | WS_CHILD | WS_VISIBLE, 0, 0, 10, 10, parent, id as usize as HMENU, GetModuleHandleW(null()), null());
        if !h.is_null() && font != 0 {
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }
        h
    }
}

unsafe fn layout(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let pad = 16;
        let field_x = pad + 162;
        let place = |id: i32, x: i32, y: i32, ww: i32, hh: i32| {
            let c = GetDlgItem(hwnd, id);
            if !c.is_null() {
                MoveWindow(c, x, y, ww, hh, 1);
            }
        };
        place(ID_THRESHOLD_LABEL, pad, 15, 156, 20);
        place(ID_THRESHOLD, field_x, 12, 84, 24);
        place(ID_INTERVAL_LABEL, pad, 45, 156, 20);
        place(ID_INTERVAL, field_x, 42, 84, 24);
        place(ID_NOTIFY, pad, 78, w - pad * 2, 22);
        place(ID_CONFIRM, pad, 104, w - pad * 2, 22);
        let bw = 94;
        let bh = 28;
        place(ID_SAVE, w - pad - bw * 2 - 8, h - 12 - bh, bw, bh);
        place(ID_CANCEL, w - pad - bw, h - 12 - bh, bw, bh);
    }
}

fn text_of(hwnd: HWND, id: i32) -> String {
    unsafe {
        let c = GetDlgItem(hwnd, id);
        if c.is_null() {
            return String::new();
        }
        let len = GetWindowTextLengthW(c).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(c, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

fn checked(hwnd: HWND, id: i32) -> bool {
    unsafe {
        let c = GetDlgItem(hwnd, id);
        !c.is_null() && SendMessageW(c, BM_GETCHECK, 0, 0) == 1
    }
}

unsafe fn save(hwnd: HWND) {
    unsafe {
        let d = crate::app::boost_config();
        let threshold = text_of(hwnd, ID_THRESHOLD).trim().parse::<u32>().ok().map(|v| v.clamp(64, 65_536)).unwrap_or(d.0);
        let interval = text_of(hwnd, ID_INTERVAL).trim().parse::<u32>().ok().map(|v| v.clamp(1, 1440)).unwrap_or(d.1);
        let notify = checked(hwnd, ID_NOTIFY);
        let confirm = checked(hwnd, ID_CONFIRM);
        let mut c = crate::app::cfg();
        let changed = (c.boost_threshold_mb, c.boost_interval_min, c.boost_notify, c.boost_confirm) != (threshold, interval, notify, confirm);
        if changed {
            c.boost_threshold_mb = threshold;
            c.boost_interval_min = interval;
            c.boost_notify = notify;
            c.boost_confirm = confirm;
            if let Err(e) = c.save() {
                let msg = wide(&e.to_string());
                let title = wide(t!("Smart boost", "Smart boost", ar: "Smart boost", cs: "Smart boost", ja: "スマート ブースト", pt: "Smart boost", zh: "智能加速", es: "Smart boost", de: "Smart boost", fr: "Smart boost", tr: "Smart boost", tw: "智慧加速", ko: "스마트 부스트", uk: "Розумне прискорення"));
                MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
                return;
            }
        }
        DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let font = GetStockObject(DEFAULT_GUI_FONT);
                let font = font as isize;
                let d = crate::app::boost_config();
                let s_static = 0u32;
                let s_edit = WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_NUMBER as u32 | ES_AUTOHSCROLL as u32;
                let s_check = WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32;
                add_control(hwnd, "STATIC", t!("Порог очистки (МБ)", "Cleanup threshold (MB)", ar: "حد التنظيف (ميغابايت)", cs: "Prah čištění (MB)", ja: "クリーンアップのしきい値 (MB)", pt: "Limite de limpeza (MB)", zh: "清理阈值（MB）", es: "Umbral de limpieza (MB)", de: "Bereinigungsschwelle (MB)", fr: "Seuil de nettoyage (Mo)", tr: "Temizleme eşiği (MB)", tw: "清理閾值（MB）", ko: "정리 임계값(MB)", uk: "Поріг очищення (МБ)"), s_static, ID_THRESHOLD_LABEL, font);
                add_control(hwnd, "STATIC", t!("Автосканирование (мин)", "Auto-scan interval (min)", ar: "فترة الفحص التلقائي (دقيقة)", cs: "Interval automatické kontroly (min)", ja: "自動スキャン間隔 (分)", pt: "Intervalo de verificação automática (min)", zh: "自动扫描间隔（分钟）", es: "Intervalo de análisis automático (min)", de: "Automatischer Scan-Intervall (Min.)", fr: "Intervalle d’analyse auto (min)", tr: "Otomatik tarama aralığı (dk)", tw: "自動掃描間隔（分鐘）", ko: "자동 검사 간격(분)", uk: "Інтервал автосканування (хв)"), s_static, ID_INTERVAL_LABEL, font);
                let th = add_control(hwnd, "EDIT", &d.0.to_string(), s_edit, ID_THRESHOLD, font);
                add_control(hwnd, "EDIT", &d.1.to_string(), s_edit, ID_INTERVAL, font);
                let notif = add_control(hwnd, "BUTTON", t!("Уведомлять, когда ПК можно ускорить", "Notify when PC can be boosted", ar: "إشعارني عندما يمكن تسريع الكمبيوتر", cs: "Upozornit, když lze PC zrychlit", ja: "PC を高速化できるときに通知", pt: "Notificar quando o PC puder ser acelerado", zh: "电脑可加速时通知", es: "Avisar cuando se pueda acelerar el PC", de: "Benachrichtigen, wenn der PC beschleunigt werden kann", fr: "Notifier quand le PC peut être accéléré", tr: "PC hızlandırılabildiğinde bildir", tw: "電腦可加速時通知", ko: "PC를 최적화할 수 있을 때 알림", uk: "Сповіщати, коли ПК можна прискорити"), s_check, ID_NOTIFY, font);
                let conf = add_control(hwnd, "BUTTON", t!("Спрашивать подтверждение перед очисткой", "Confirm before cleaning", ar: "تأكيد قبل التنظيف", cs: "Potvrdit před čištěním", ja: "クリーンアップ前に確認", pt: "Confirmar antes de limpar", zh: "清理前确认", es: "Confirmar antes de limpiar", de: "Vor dem Bereinigen bestätigen", fr: "Confirmer avant le nettoyage", tr: "Temizlemeden önce onayla", tw: "清理前確認", ko: "정리 전에 확인", uk: "Підтверджувати перед очищенням"), s_check, ID_CONFIRM, font);
                if !notif.is_null() {
                    SendMessageW(notif, BM_SETCHECK, usize::from(d.2), 0);
                }
                if !conf.is_null() {
                    SendMessageW(conf, BM_SETCHECK, usize::from(d.3), 0);
                }
                let save_txt = t!("Сохранить", "Save", ar: "حفظ", cs: "Uložit", ja: "保存", pt: "Salvar", zh: "保存", es: "Guardar", de: "Speichern", fr: "Enregistrer", tr: "Kaydet", tw: "儲存", ko: "저장", uk: "Зберегти");
                let cancel_txt = t!("Отмена", "Cancel", ar: "إلغاء", cs: "Zrušit", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати");
                add_control(hwnd, "BUTTON", save_txt, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32, ID_SAVE, font);
                add_control(hwnd, "BUTTON", cancel_txt, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32, ID_CANCEL, font);
                layout(hwnd);
                if !th.is_null() {
                    SetFocus(th);
                }
                0
            }
            WM_SIZE => {
                layout(hwnd);
                0
            }
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as i32;
                let code = ((wparam >> 16) & 0xFFFF) as u32;
                if code == BN_CLICKED {
                    if id == ID_SAVE { save(hwnd); }
                    else if id == ID_CANCEL { DestroyWindow(hwnd); }
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Opens (or focuses) the single Smart Boost settings window.
pub fn open(owner: HWND) {
    unsafe {
        let class = wide("WinRustSmartBoostDialog");
        if FindWindowW(class.as_ptr(), null()).is_null() {
            let hinst = GetModuleHandleW(null());
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(dialog_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW + 1) as _,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassExW(&wc);
            let title = wide(t!("Smart boost", "Smart boost", ar: "Smart boost", cs: "Smart boost", ja: "スマート ブースト", pt: "Smart boost", zh: "智能加速", es: "Smart boost", de: "Smart boost", fr: "Smart boost", tr: "Smart boost", tw: "智慧加速", ko: "스마트 부스트", uk: "Розумне прискорення"));
            let p = winrust_common::place::centered(400, 250);
            let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, p.x, p.y, p.w, p.h, owner, null_mut(), hinst, null());
            if !hwnd.is_null() {
                SetForegroundWindow(hwnd);
            }
            return;
        }
        let existing = FindWindowW(class.as_ptr(), null());
        ShowWindow(existing, SW_SHOW);
        SetForegroundWindow(existing);
    }
}
