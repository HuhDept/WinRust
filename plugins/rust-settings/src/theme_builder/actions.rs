//! Theme Builder actions: open/close, Apply, Save to `themes.txt`, Share / Import `WINRUST-LOOK-1:`, Restore / Cancel.

use super::{STATE, ThemeDraft, rows, with_draft, with_draft_mut};
use crate::*;
use winrust_common::style as st;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Saved, Style, Opacity, Corners, Aurora, IconVar, ExplorerLook, Tools,
    Side, BarSize, IconSize, AlignLeft, StartLeft, Floating, FlatBar,
}

impl Field {
    pub(crate) fn is_switch(self) -> bool {
        matches!(self, Self::Aurora | Self::AlignLeft | Self::StartLeft | Self::Floating | Self::FlatBar)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action { Open, ResetColors, PickFont, ResetFont, Apply, Save, Share, Import, Restore, Cancel }

/// Closes the builder and discards any unapplied draft without writing anything to disk.
pub(crate) fn close() {
    STATE.with_borrow_mut(|s| *s = None);
}

fn replace_personal_rows(new_rows: Vec<Row>) {
    APP.with_borrow_mut(|a| {
        if let Some(p) = a.pages.get_mut(PERSONAL_PAGE) {
            p.rows = new_rows;
        }
        (a.scroll, a.hover, a.keyed, a.pick, a.armed) = (0, None, None, None, None);
    });
    stale();
}

/// Applies `t` to the system. Respects `atmos::current().is_some()` (never writes `atmosphere.txt`
/// and does not overwrite custom colours or Aurora while an Atmosphere preset is active).
unsafe fn apply_theme(hwnd: HWND, t: &st::Theme) -> std::io::Result<()> {
    let locked = st::atmos::current().is_some();
    t.try_apply(true, locked)?;
    if !locked {
        if let Some(a) = t.extra.aurora { glass::set_aurora_enabled(a)?; }
    }
    if let Some(flat) = t.extra.flat_bar {
        topbar_opts::write_opt("topbar-flat.txt", u32::from(flat), 0);
    }
    st::broadcast();
    unsafe {
        frame(hwnd);
        refresh_fonts();
    }
    Ok(())
}

fn note_write_err(e: std::io::Error) {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        look::write_denied_note();
    } else {
        note(e.to_string());
    }
}

pub(crate) fn toggle(f: Field) {
    if f == Field::Aurora && st::atmos::current().is_some() {
        note(look::colors::original_hint().into());
        return;
    }
    with_draft_mut(|d| match f {
        Field::Aurora => d.draft.extra.aurora = Some(!d.draft.extra.aurora.unwrap_or(true)),
        Field::AlignLeft => d.draft.extra.align_left = Some(!d.draft.extra.align_left.unwrap_or(false)),
        Field::StartLeft => d.draft.extra.start_left = Some(!d.draft.extra.start_left.unwrap_or(false)),
        Field::Floating => d.draft.extra.floating = Some(!d.draft.extra.floating.unwrap_or(false)),
        Field::FlatBar => d.draft.extra.flat_bar = Some(!d.draft.extra.flat_bar.unwrap_or(false)),
        _ => {}
    });
    stale();
}

pub(crate) unsafe fn pick_color(hwnd: HWND, x: i32, left: i32, right: i32) {
    let Some(i) = look::column(x, left, right, look::SWATCHES) else { return };
    if look::colors_locked() {
        return;
    }
    let Some(cur) = with_draft(|d| d.shown_colors()[i]) else { return };
    if let Some(c) = sys::pick_color(hwnd, cur) {
        with_draft_mut(|d| { d.set_color(i, Some(c), false); });
        stale();
    }
}

pub(crate) unsafe fn run(hwnd: HWND, action: Action) {
    match action {
        Action::Open => {
            STATE.with_borrow_mut(|s| *s = Some(ThemeDraft::from_current()));
            replace_personal_rows(rows::rows());
        }
        Action::ResetColors => {
            if !look::colors_locked() {
                with_draft_mut(|d| { d.reset_colors(false); });
                stale();
            }
        }
        Action::PickFont => {
            let cur = with_draft(|d| d.draft.extra.font.clone())
                .flatten()
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| st::ui_face().into());
            if let Some(name) = unsafe { input::pick_ui_font(hwnd, &cur) } {
                with_draft_mut(|d| d.draft.extra.font = Some(name));
                replace_personal_rows(rows::rows());
            }
        }
        Action::ResetFont => {
            with_draft_mut(|d| d.draft.extra.font = Some(String::new()));
            replace_personal_rows(rows::rows());
        }
        Action::Apply => {
            if let Some(t) = with_draft(|d| d.draft.clone()) {
                match unsafe { apply_theme(hwnd, &t) } {
                    Ok(()) => {
                        with_draft_mut(|d| d.applied = true);
                        note(t!("Тема применена", "Theme applied", ar: "تم تطبيق السمة", ja: "テーマを適用しました", pt: "Tema aplicado", zh: "已应用主题", cs: "Motiv použit", es: "Tema aplicado", de: "Design angewendet", fr: "Thème appliqué", tr: "Tema uygulandı", tw: "已套用佈景主題", ko: "테마가 적용되었습니다", uk: "Тему застосовано", pl: "Zastosowano motyw").into());
                    }
                    Err(e) => note_write_err(e),
                }
            }
        }
        Action::Save => {
            let prefill = with_draft(|d| d.draft.name.clone()).unwrap_or_default();
            unsafe { open_prompt(hwnd, Prompt::ThemeName(prefill)) };
        }
        Action::Share => {
            if let Some(code) = with_draft(|d| {
                let mut t = d.draft.clone();
                if t.name.trim().is_empty() {
                    t.name = t.style.title().to_string();
                }
                t.share_code()
            }) {
                let ok = unsafe { copy_text(hwnd, &code) };
                note(if ok {
                    t!("Код темы скопирован в буфер обмена", "Theme code copied to clipboard", ar: "تم نسخ رمز السمة إلى الحافظة", ja: "テーマ コードをクリップボードにコピーしました", pt: "Código do tema copiado", zh: "主题代码已复制到剪贴板", cs: "Kód motivu zkopírován do schránky", es: "Código del tema copiado al portapapeles", de: "Designcode in die Zwischenablage kopiert", fr: "Code du thème copié dans le presse-papiers", tr: "Tema kodu panoya kopyalandı", tw: "佈景主題代碼已複製到剪貼簿", ko: "테마 코드가 클립보드에 복사되었습니다", uk: "Код теми скопійовано в буфер обміну", pl: "Kod motywu skopiowany do schowka")
                } else {
                    t!("Не удалось скопировать код темы", "Could not copy theme code", ar: "تعذر نسخ رمز السمة", ja: "テーマ コードをコピーできませんでした", pt: "Não foi possível copiar o código", zh: "无法复制主题代码", cs: "Kód motivu se nepodařilo zkopírovat", es: "No se pudo copiar el código del tema", de: "Designcode konnte nicht kopiert werden", fr: "Impossible de copier le code du thème", tr: "Tema kodu kopyalanamadı", tw: "無法複製佈景主題代碼", ko: "테마 코드를 복사할 수 없습니다", uk: "Не вдалося скопіювати код теми", pl: "Nie udało się skopiować kodu motywu")
                }.into());
            }
        }
        Action::Import => unsafe { open_prompt(hwnd, Prompt::ThemeImport) },
        Action::Restore => {
            if let Some((reapply, orig)) = with_draft_mut(|d| (d.restore(), d.original.clone())) {
                let res = if reapply { unsafe { apply_theme(hwnd, &orig) } } else { Ok(()) };
                replace_personal_rows(rows::rows());
                match res {
                    Ok(()) => note(t!("Исходная тема восстановлена", "Original theme restored", ar: "تمت استعادة السمة الأصلية", ja: "元のテーマに戻しました", pt: "Tema original restaurado", zh: "已恢复原始主题", cs: "Původní motiv obnoven", es: "Tema original restaurado", de: "Ursprüngliches Design wiederhergestellt", fr: "Thème d’origine restauré", tr: "Özgün tema geri yüklendi", tw: "已還原原始佈景主題", ko: "원래 테마가 복원되었습니다", uk: "Початкову тему відновлено", pl: "Przywrócono oryginalny motyw").into()),
                    Err(e) => note_write_err(e),
                }
            }
        }
        Action::Cancel => {
            close();
            replace_personal_rows(crate::personal_page_rows());
        }
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

pub(crate) fn submit_save(raw: &str) -> Result<String, String> {
    let name: String = raw.replace(['\t', '\r', '\n'], " ").trim().to_string();
    if name.is_empty() {
        return Err(t!("Введите название темы", "Enter a theme name", ar: "أدخل اسم السمة", ja: "テーマ名を入力してください", pt: "Digite um nome para o tema", zh: "请输入主题名称", cs: "Zadejte název motivu", es: "Escribe un nombre para el tema", de: "Geben Sie einen Designnamen ein", fr: "Saisissez un nom de thème", tr: "Bir tema adı girin", tw: "請輸入佈景主題名稱", ko: "테마 이름을 입력하세요", uk: "Введіть назву теми", pl: "Wpisz nazwę motywu").into());
    }
    let Some(t) = with_draft_mut(|d| {
        d.draft.name = name.clone();
        d.draft.clone()
    }) else {
        return Err(t!("Конструктор закрыт", "Builder is closed", ar: "المنشئ مغلق", ja: "ビルダーは閉じています", pt: "O construtor está fechado", zh: "构建器已关闭", cs: "Tvůrce je zavřený", es: "El constructor está cerrado", de: "Builder ist geschlossen", fr: "Le créateur est fermé", tr: "Oluşturucu kapalı", tw: "建立工具已關閉", ko: "빌더가 닫혀 있습니다", uk: "Конструктор закрито", pl: "Kreator jest zamknięty").into());
    };
    let mut list = st::themes();
    let replaced = if let Some(existing) = list.iter_mut().find(|item| item.name.eq_ignore_ascii_case(&name)) {
        *existing = t;
        true
    } else {
        list.push(t);
        false
    };
    st::try_save_themes(&list).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            t!("Этот параметр пока закрыт для записи: обновите и перезапустите панель задач WinRust.", "This setting cannot be written yet: update and restart the WinRust taskbar.", ar: "لا يمكن كتابة هذا الإعداد بعد: حدّث شريط مهام WinRust وأعد تشغيله.", ja: "この設定はまだ書き込めません。WinRust タスクバーを更新して再起動してください。", pt: "Ainda não é possível gravar: atualize e reinicie a barra WinRust.", zh: "暂时无法写入：请更新并重启 WinRust 任务栏。", es: "Aún no se puede guardar: actualiza y reinicia la barra de WinRust.", de: "Noch nicht speicherbar: WinRust-Taskleiste aktualisieren und neu starten.", fr: "Écriture impossible : mettez à jour et relancez la barre WinRust.", tr: "Henüz yazılamıyor: WinRust çubuğunu güncelleyip yeniden başlatın.", tw: "暫時無法寫入：請更新並重新啟動 WinRust 工作列。", ko: "아직 쓸 수 없습니다. WinRust 작업 표시줄을 업데이트하고 다시 시작하세요.", uk: "Цей параметр поки закритий для запису: оновіть і перезапустіть панель завдань WinRust.", pl: "Tego ustawienia nie można jeszcze zapisać: zaktualizuj i uruchom ponownie pasek zadań WinRust.").into()
        } else {
            e.to_string()
        }
    })?;
    Ok(if replaced {
        tf!("Тема «{}» обновлена", "Updated theme \"{}\"", ar: "تم تحديث السمة \"{}\"", ja: "テーマ「{}」を更新しました", pt: "Tema \"{}\" atualizado", zh: "已更新主题“{}”", cs: "Motiv „{}“ aktualizován", es: "Tema «{}» actualizado", de: "Design „{}“ aktualisiert", fr: "Thème « {} » mis à jour", tr: "\"{}\" teması güncellendi", tw: "已更新佈景主題「{}」", ko: "테마 '{}'이(가) 업데이트되었습니다", uk: "Тему «{}» оновлено", pl: "Zaktualizowano motyw „{}”", name)
    } else {
        tf!("Тема «{}» сохранена", "Saved theme \"{}\"", ar: "تم حفظ السمة \"{}\"", ja: "テーマ「{}」を保存しました", pt: "Tema \"{}\" salvo", zh: "已保存主题“{}”", cs: "Motiv „{}“ uložen", es: "Tema «{}» guardado", de: "Design „{}“ gespeichert", fr: "Thème « {} » enregistré", tr: "\"{}\" teması kaydedildi", tw: "已儲存佈景主題「{}」", ko: "테마 '{}'이(가) 저장되었습니다", uk: "Тему «{}» збережено", pl: "Zapisano motyw „{}”", name)
    })
}

pub(crate) fn submit_import(code: &str) -> Result<String, String> {
    let Some(parsed) = st::Theme::from_share_code(code) else {
        return Err(t!("Неверный код WINRUST-LOOK-1", "Invalid WINRUST-LOOK-1 code", ar: "رمز WINRUST-LOOK-1 غير صالح", ja: "無効な WINRUST-LOOK-1 コードです", pt: "Código WINRUST-LOOK-1 inválido", zh: "无效的 WINRUST-LOOK-1 代码", cs: "Neplatný kód WINRUST-LOOK-1", es: "Código WINRUST-LOOK-1 no válido", de: "Ungültiger WINRUST-LOOK-1-Code", fr: "Code WINRUST-LOOK-1 invalide", tr: "Geçersiz WINRUST-LOOK-1 kodu", tw: "無效的 WINRUST-LOOK-1 代碼", ko: "잘못된 WINRUST-LOOK-1 코드입니다", uk: "Неправильний код WINRUST-LOOK-1", pl: "Nieprawidłowy kod WINRUST-LOOK-1").into());
    };
    let Some(dropped_font) = with_draft_mut(|d| d.load_imported(parsed, st::font_family_installed)) else {
        return Err(t!("Конструктор закрыт", "Builder is closed", ar: "المنشئ مغلق", ja: "ビルダーは閉じています", pt: "O construtor está fechado", zh: "构建器已关闭", cs: "Tvůrce je zavřený", es: "El constructor está cerrado", de: "Builder ist geschlossen", fr: "Le créateur est fermé", tr: "Oluşturucu kapalı", tw: "建立工具已關閉", ko: "빌더가 닫혀 있습니다", uk: "Конструктор закрито", pl: "Kreator jest zamknięty").into());
    };
    stale();
    Ok(if dropped_font {
        t!("Тема загружена в черновик (шрифт не установлен)", "Theme loaded into draft (font not installed)", ar: "تم تحميل السمة إلى المسودة (الخط غير مثبت)", ja: "テーマを下書きに読み込みました（フォント未インストール）", pt: "Tema carregado no rascunho (fonte não instalada)", zh: "主题已加载到草稿（未安装该字体）", cs: "Motiv načten do návrhu (písmo není nainstalováno)", es: "Tema cargado en el borrador (fuente no instalada)", de: "Design in Entwurf geladen (Schriftart nicht installiert)", fr: "Thème chargé dans le brouillon (police absente)", tr: "Tema taslağa yüklendi (yazı tipi yüklü değil)", tw: "佈景主題已載入草稿（未安裝字型）", ko: "초안에 테마를 불러왔습니다(글꼴 미설치)", uk: "Тему завантажено в чернетку (шрифт не встановлено)", pl: "Motyw wczytany do szkicu (brak czcionki)")
    } else {
        t!("Тема загружена в черновик", "Theme loaded into draft", ar: "تم تحميل السمة إلى المسودة", ja: "テーマを下書きに読み込みました", pt: "Tema carregado no rascunho", zh: "主题已加载到草稿", cs: "Motiv načten do návrhu", es: "Tema cargado en el borrador", de: "Design in Entwurf geladen", fr: "Thème chargé dans le brouillon", tr: "Tema taslağa yüklendi", tw: "佈景主題已載入草稿", ko: "초안에 테마를 불러왔습니다", uk: "Тему завантажено в чернетку", pl: "Motyw wczytany do szkicu")
    }.into())
}

unsafe fn copy_text(owner: HWND, text: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        },
    };
    const CF_UNICODETEXT: u32 = 13;
    let wide_text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(owner) == 0 {
            return false;
        }
        let ok = if EmptyClipboard() != 0 {
            let bytes = wide_text.len() * size_of::<u16>();
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if !h.is_null() {
                let ptr = GlobalLock(h) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(wide_text.as_ptr(), ptr, wide_text.len());
                    GlobalUnlock(h);
                    if !SetClipboardData(CF_UNICODETEXT, h).is_null() {
                        true
                    } else {
                        GlobalFree(h);
                        false
                    }
                } else {
                    GlobalFree(h);
                    false
                }
            } else {
                false
            }
        } else {
            false
        };
        CloseClipboard();
        ok
    }
}
