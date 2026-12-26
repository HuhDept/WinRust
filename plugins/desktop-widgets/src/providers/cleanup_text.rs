//! Localized texts and pure formatting for the PC Boost (Cleanup) card.

use winrust_common::widgets::Size;
use winrust_common::{t, tf};
use super::cleanup;
use super::sysinfo::{fmt_size, Sys};
use crate::theme::Theme;

/// Font size that keeps `text` on one line inside `width` DIP, capped at `max_dip`.
pub fn fit_dip(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.55)).clamp(5.8, max_dip)
}

fn scanning_word() -> &'static str {
    t!("Сканирование…", "Scanning…", ja: "スキャン中…", pt: "Verificando…", zh: "正在扫描…", es: "Analizando…", de: "Prüfen…", fr: "Analyse…", tr: "Taranıyor…", tw: "正在掃描…", ko: "검사 중…", uk: "Сканування…")
}

fn ready_word() -> &'static str {
    t!("Готово", "Ready", ja: "準備完了", pt: "Pronto", zh: "就绪", es: "Listo", de: "Bereit", fr: "Prêt", tr: "Hazır", tw: "就緒", ko: "준비됨", uk: "Готово")
}

fn healthy_word() -> &'static str {
    t!("В норме", "Healthy", ja: "良好", pt: "Saudável", zh: "健康", es: "Saludable", de: "Gesund", fr: "Sain", tr: "Sağlıklı", tw: "健康", ko: "양호", uk: "У нормі")
}

fn optimized_word() -> &'static str {
    t!("Ускорено", "Optimized", ja: "最適化済み", pt: "Otimizado", zh: "已优化", es: "Optimizado", de: "Optimiert", fr: "Optimisé", tr: "Hızlandı", tw: "已最佳化", ko: "최적화됨", uk: "Прискорено")
}

pub fn memory_word(size: Size) -> &'static str {
    if size == Size::One {
        t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存", es: "Memoria", de: "Speicher", fr: "Mémoire", tr: "Bellek", tw: "記憶體", ko: "메모리", uk: "Пам'ять")
    } else {
        t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存", es: "Memoria", de: "Arbeitsspeicher", fr: "Mémoire", tr: "Bellek", tw: "記憶體", ko: "메모리", uk: "Пам'ять")
    }
}

pub fn temp_word(size: Size) -> &'static str {
    if size == Size::One {
        t!("Врем.", "Temp files", ja: "一時", pt: "Temp.", zh: "临时文件", es: "Temp.", de: "Temp.", fr: "Temp.", tr: "Geçici", tw: "暫存", ko: "임시", uk: "Тимч.")
    } else {
        t!("Временные файлы", "Temporary files", ja: "一時ファイル", pt: "Arquivos temporários", zh: "临时文件", es: "Archivos temporales", de: "Temporäre Dateien", fr: "Fichiers temporaires", tr: "Geçici dosyalar", tw: "暫存檔案", ko: "임시 파일", uk: "Тимчасові файли")
    }
}

pub fn boost_word() -> &'static str {
    t!("Ускорить", "Boost", ja: "ブースト", pt: "Acelerar", zh: "加速", es: "Acelerar", de: "Beschleunigen", fr: "Booster", tr: "Hızlandır", tw: "加速", ko: "부스트", uk: "Прискорити")
}

pub fn temp_sub(snap: &cleanup::Snap, compact: bool) -> String {
    if compact {
        tf!("{} файлов", "{} files", ja: "{} 件", pt: "{} arquivos", zh: "{} 个文件", es: "{} archivos", de: "{} Dateien", fr: "{} fichiers", tr: "{} dosya", tw: "{} 個檔案", ko: "파일 {}개", uk: "{} файлів", snap.files)
    } else {
        tf!("{} файлов старше 1 ч", "{} files older than 1 h", ja: "{} 件 (1 時間以上前)", pt: "{} arquivos com mais de 1 h", zh: "{} 个超过 1 小时的文件", es: "{} archivos de más de 1 h", de: "{} Dateien älter als 1 Std.", fr: "{} fichiers de plus d’1 h", tr: "1 saatten eski {} dosya", tw: "{} 個超過 1 小時的檔案", ko: "1시간 이상 된 파일 {}개", uk: "{} файлів старше 1 год", snap.files)
    }
}

pub fn status_line(snap: &cleanup::Snap, compact: bool) -> String {
    if snap.scanning {
        return scanning_word().to_string();
    }
    if let Some(freed) = snap.freed {
        return tf!(
            "Освобождено {}",
            "Freed {}",
            ja: "{} を解放",
            pt: "Liberado {}",
            zh: "已释放 {}",
            es: "Liberado {}",
            de: "Freigegeben: {}",
            fr: "Libéré : {}",
            tr: "Boşaltılan {}",
            tw: "已釋放 {}",
            ko: "확보 {}",
            uk: "Звільнено {}",
            cleanup::fmt_bytes(freed)
        );
    }
    if snap.files == 0 {
        if compact {
            return t!("Нет временных файлов", "No temp files", ja: "一時ファイルなし", pt: "Nenhum arquivo temp.", zh: "没有临时文件", es: "Sin archivos temp.", de: "Keine Temp-Dateien", fr: "Aucun fichier temp.", tr: "Geçici dosya yok", tw: "沒有暫存檔案", ko: "임시 파일 없음", uk: "Немає тимчасових файлів").to_string();
        }
        return t!("Нет временных файлов старше 1 ч", "No temp files older than 1 h", ja: "1 時間以上前の一時ファイルはありません", pt: "Nenhum arquivo temporário com mais de 1 h", zh: "没有超过 1 小时的临时文件", es: "No hay archivos temporales de más de 1 h", de: "Keine Temp-Dateien älter als 1 Std.", fr: "Aucun fichier temporaire de plus d’1 h", tr: "1 saatten eski geçici dosya yok", tw: "沒有超過 1 小時的暫存檔案", ko: "1시간 이상 된 임시 파일 없음", uk: "Немає тимчасових файлів старше 1 год").to_string();
    }
    temp_sub(snap, false)
}

pub fn pill_status(snap: &cleanup::Snap, th: &Theme) -> (String, u32) {
    if snap.scanning {
        (scanning_word().to_string(), th.accent)
    } else if snap.freed.is_some() {
        (optimized_word().to_string(), th.good)
    } else if snap.files == 0 {
        (healthy_word().to_string(), th.good)
    } else {
        (ready_word().to_string(), th.accent)
    }
}

pub fn mem_summary(s: &Sys, compact: bool) -> String {
    if compact {
        let gb = 1024.0 * 1024.0 * 1024.0;
        let (used, total) = (s.mem_used as f64 / gb, s.mem_total as f64 / gb);
        if total >= 1000.0 {
            format!("{:.1}/{:.1}T", used / 1024.0, total / 1024.0)
        } else {
            format!("{used:.0}/{total:.0}G")
        }
    } else {
        let used = fmt_size(s.mem_used).replace(" GB", "").replace(" TB", "");
        format!("{used} / {}", fmt_size(s.mem_total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_memory_summary_keeps_units_short() {
        let s = Sys { mem_used: 13_314_398_208, mem_total: 34_255_641_344, ..Default::default() };
        assert_eq!(mem_summary(&s, true), "12/32G");
        assert_eq!(mem_summary(&s, false), "12.4 / 31.9 GB");
        let tb = Sys { mem_used: 1_300_000_000_000, mem_total: 2_200_000_000_000, ..Default::default() };
        assert_eq!(mem_summary(&tb, true), "1.2/2.0T");
    }

    #[test]
    fn status_texts_cover_scan_clean_and_free_states() {
        assert_eq!(status_line(&cleanup::Snap { scanning: true, ..Default::default() }, false), "Сканирование…");
        assert_eq!(status_line(&cleanup::Snap::default(), true), "Нет временных файлов");
        assert_eq!(status_line(&cleanup::Snap::default(), false), "Нет временных файлов старше 1 ч");
        assert_eq!(status_line(&cleanup::Snap { files: 3, size: 2048, ..Default::default() }, false), "3 файлов старше 1 ч");
        assert_eq!(status_line(&cleanup::Snap { files: 3, size: 2048, ..Default::default() }, true), "3 файлов старше 1 ч");
        assert_eq!(status_line(&cleanup::Snap { freed: Some(512), ..Default::default() }, false), "Освобождено 512 B");
        assert_eq!(temp_sub(&cleanup::Snap { files: 2, ..Default::default() }, true), "2 файлов");
        let th = crate::theme::theme();
        assert_eq!(pill_status(&cleanup::Snap::default(), &th).0, "В норме");
        assert_eq!(pill_status(&cleanup::Snap { files: 1, ..Default::default() }, &th).0, "Готово");
        assert_eq!(pill_status(&cleanup::Snap { freed: Some(1), ..Default::default() }, &th).0, "Ускорено");
    }
}
