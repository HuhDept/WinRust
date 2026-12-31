//! Localized texts and pure formatting for the PC Boost (Cleanup) card and Smart Boost dialog.

use winrust_common::widgets::Size;
use winrust_common::{t, tf};
use super::cleanup;
use super::sysinfo::fmt_size;

/// Font size that keeps `text` on one line inside `width` DIP, capped at `max_dip`.
pub fn fit_dip(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.55)).clamp(10.5, max_dip)
}

fn scanning_word() -> &'static str {
    t!("Сканирование…", "Scanning…", ar: "جارٍ الفحص…", cs: "Kontroluji…", ja: "スキャン中…", pt: "Verificando…", zh: "正在扫描…", es: "Analizando…", de: "Prüfen…", fr: "Analyse…", tr: "Taranıyor…", tw: "正在掃描…", ko: "검사 중…", uk: "Сканування…")
}

pub fn boost_title() -> &'static str {
    t!("Ускорение ПК", "PC boost", ar: "تعزيز الكمبيوتر", cs: "Zrychlení PC", ja: "PC ブースト", pt: "Acelerar PC", zh: "电脑加速", es: "Acelerar PC", de: "PC-Boost", fr: "Boost du PC", tr: "PC hızlandırma", tw: "電腦加速", ko: "PC 부스트", uk: "Прискорення ПК")
}

pub fn boost_word() -> &'static str {
    t!("Ускорить", "Boost", ar: "تعزيز", cs: "Zrychlit", ja: "ブースト", pt: "Acelerar", zh: "加速", es: "Acelerar", de: "Beschleunigen", fr: "Booster", tr: "Hızlandır", tw: "加速", ko: "부스트", uk: "Прискорити")
}

pub fn set_smart_boost() -> &'static str {
    t!("Настроить Smart boost", "Set Smart boost", ar: "إعداد Smart boost", cs: "Nastavit Smart boost", ja: "Smart boost を設定", pt: "Configurar Smart boost", zh: "设置 Smart boost", es: "Configurar Smart boost", de: "Smart boost einrichten", fr: "Configurer Smart boost", tr: "Smart boost'u ayarla", tw: "設定 Smart boost", ko: "Smart boost 설정", uk: "Налаштувати Smart boost")
}

pub fn set_smart_boost_tiny() -> &'static str {
    t!("Настр.", "Set", ar: "إعداد", cs: "Nast.", ja: "設定", pt: "Config.", zh: "设置", es: "Config.", de: "Einr.", fr: "Régler", tr: "Ayarla", tw: "設定", ko: "설정", uk: "Налашт.")
}

pub fn smart_subtitle() -> &'static str {
    t!("Автоускорение ПК с помощью Smart Boost", "Auto speed up your PC with Smart Boost", ar: "تسريع الكمبيوتر تلقائيًا مع Smart Boost", cs: "Automatické zrychlení PC pomocí Smart Boost", ja: "Smart Boost で PC を自動的に高速化", pt: "Acelere o PC automaticamente com Smart Boost", zh: "使用 Smart Boost 自动加速电脑", es: "Acelera el PC automáticamente con Smart Boost", de: "PC mit Smart Boost automatisch beschleunigen", fr: "Accélérez automatiquement le PC avec Smart Boost", tr: "Smart Boost ile PC'nizi otomatik hızlandırın", tw: "使用 Smart Boost 自動加速電腦", ko: "Smart Boost로 PC 자동 최적화", uk: "Автоприскорення ПК за допомогою Smart Boost")
}

pub fn boost_helper() -> &'static str {
    t!("Освободите ресурсы, чтобы ПК работал быстрее", "Free up resources to help your PC run faster", ar: "حرّر الموارد لمساعدة الكمبيوتر على العمل بشكل أسرع", cs: "Uvolněte prostředky, aby PC běžel rychleji", ja: "リソースを解放して PC を快適に", pt: "Libere recursos para o PC ficar mais rápido", zh: "释放资源，让电脑运行更快", es: "Libera recursos para que el PC funcione más rápido", de: "Ressourcen freigeben, damit der PC schneller läuft", fr: "Libérez des ressources pour accélérer le PC", tr: "PC'nin daha hızlı çalışması için kaynakları boşaltın", tw: "釋放資源讓電腦運行更快", ko: "리소스를 확보해 PC 속도를 높이세요", uk: "Звільніть ресурси, щоб ПК працював швидше")
}

pub fn memory_word(size: Size) -> &'static str {
    if size == Size::One {
        t!("Память", "Memory", ar: "الذاكرة", cs: "Paměť", ja: "メモリ", pt: "Memória", zh: "内存", es: "Memoria", de: "Speicher", fr: "Mémoire", tr: "Bellek", tw: "記憶體", ko: "메모리", uk: "Пам'ять")
    } else {
        t!("Память", "Memory usage", ar: "استخدام الذاكرة", cs: "Využití paměti", ja: "メモリ使用量", pt: "Uso de memória", zh: "内存使用率", es: "Uso de memoria", de: "Speichernutzung", fr: "Mémoire", tr: "Bellek", tw: "記憶體使用量", ko: "메모리 사용량", uk: "Пам'ять")
    }
}

pub fn temp_word(size: Size) -> &'static str {
    if size == Size::One {
        t!("Врем.", "Temp", ar: "مؤقت", cs: "Dočas.", ja: "一時", pt: "Temp.", zh: "临时", es: "Temp.", de: "Temp.", fr: "Temp.", tr: "Geçici", tw: "暫存", ko: "임시", uk: "Тимч.")
    } else {
        t!("Временные файлы", "Temporary files", ar: "الملفات المؤقتة", cs: "Dočasné soubory", ja: "一時ファイル", pt: "Arquivos temp.", zh: "临时文件", es: "Archivos temp.", de: "Temp. Dateien", fr: "Fichiers temp.", tr: "Geçici dosyalar", tw: "暫存檔案", ko: "임시 파일", uk: "Тимчасові файли")
    }
}

/// Dynamic Smart Boost headline based on live memory use and eligible temp-file size.
pub fn smart_title(mem_pct: f32, temp_bytes: u64, threshold_mb: u32) -> &'static str {
    let limit = threshold_mb as u64 * 1024 * 1024;
    if mem_pct >= 85.0 || temp_bytes >= limit {
        t!("ПК замедляется после долгой работы?", "PC slowing down after long use?", ar: "هل يتباطأ الكمبيوتر بعد الاستخدام الطويل؟", cs: "Počítač se po dlouhém používání zpomaluje?", ja: "長時間の使用で PC が遅くなっていませんか？", pt: "PC desacelerando após uso prolongado?", zh: "长时间使用后电脑变慢了吗？", es: "¿El PC se ralentiza tras un uso prolongado?", de: "PC wird nach langer Nutzung langsamer?", fr: "Le PC ralentit-il après un long usage ?", tr: "Uzun kullanımdan sonra PC yavaşladı mı?", tw: "長時間使用後電腦變慢了嗎？", ko: "오래 사용한 후 PC가 느려졌나요?", uk: "ПК сповільнюється після тривалої роботи?")
    } else {
        t!("ПК работает плавно", "PC running smoothly", ar: "الكمبيوتر يعمل بسلاسة", cs: "Počítač běží plynule", ja: "PC は快適に動作中", pt: "PC funcionando sem problemas", zh: "电脑运行流畅", es: "El PC funciona sin problemas", de: "PC läuft reibungslos", fr: "Le PC fonctionne bien", tr: "PC sorunsuz çalışıyor", tw: "電腦運作順暢", ko: "PC가 원활하게 실행 중", uk: "ПК працює плавно")
    }
}

/// Shorter 1x1 Smart Boost headline that fits the narrow banner.
pub fn smart_title_short(mem_pct: f32, temp_bytes: u64, threshold_mb: u32) -> &'static str {
    let limit = threshold_mb as u64 * 1024 * 1024;
    if mem_pct >= 85.0 || temp_bytes >= limit {
        t!("ПК замедлился?", "PC slowing down?", ar: "الكمبيوتر يتباطأ؟", cs: "PC se zpomaluje?", ja: "PC が遅い？", pt: "PC lento?", zh: "电脑变慢了？", es: "¿PC lento?", de: "PC langsam?", fr: "PC ralenti ?", tr: "PC yavaş mı?", tw: "電腦變慢了？", ko: "PC가 느린가요?", uk: "ПК гальмує?")
    } else {
        t!("ПК в порядке", "PC runs smoothly", ar: "الكمبيوتر سريع", cs: "PC jede hladce", ja: "PC は快適", pt: "PC fluido", zh: "运行流畅", es: "PC fluido", de: "PC läuft rund", fr: "PC fluide", tr: "PC akıcı", tw: "運作順暢", ko: "PC 원활", uk: "ПК працює")
    }
}

/// Compact 1x1 temporary-file subtext; keeps only the comma-grouped count.
pub fn temp_sub_compact(snap: &cleanup::Snap) -> String {
    cleanup::fmt_count(snap.files)
}

/// Eligible-file subtext such as `15,405 files`.
pub fn temp_sub(snap: &cleanup::Snap) -> String {
    let count = cleanup::fmt_count(snap.files);
    tf!(
        "{0} файлов",
        "{0} files",
        ar: "{0} ملفات",
        cs: "{0} souborů",
        ja: "{0} 件",
        pt: "{0} arquivos",
        zh: "{0} 个文件",
        es: "{0} archivos",
        de: "{0} Dateien",
        fr: "{0} fichiers",
        tr: "{0} dosya",
        tw: "{0} 個檔案",
        ko: "파일 {0}개",
        uk: "{0} файлів",
        count
    )
}

fn freed_word(bytes: u64) -> String {
    tf!(
        "Освобождено {0}",
        "Freed {0}",
        ar: "تم تحرير {0}",
        cs: "Uvolněno {0}",
        ja: "{0} を解放",
        pt: "Liberado {0}",
        zh: "已释放 {0}",
        es: "Liberado {0}",
        de: "Freigegeben: {0}",
        fr: "Libéré : {0}",
        tr: "Boşaltılan {0}",
        tw: "已釋放 {0}",
        ko: "확보 {0}",
        uk: "Звільнено {0}",
        cleanup::fmt_bytes(bytes)
    )
}

fn memory_after(before: Option<u32>, after: Option<u32>) -> Option<String> {
    match (before, after) {
        (Some(a), Some(b)) if a != b => Some(tf!(
            "Память {0}% → {1}%",
            "Memory {0}% → {1}%",
            ar: "الذاكرة {0}% ← {1}%",
            cs: "Paměť {0}% → {1}%",
            ja: "メモリ {0}% → {1}%",
            pt: "Memória {0}% → {1}%",
            zh: "内存 {0}% → {1}%",
            es: "Memoria {0}% → {1}%",
            de: "Speicher {0}% → {1}%",
            fr: "Mémoire {0}% → {1}%",
            tr: "Bellek %{0} → %{1}",
            tw: "記憶體 {0}% → {1}%",
            ko: "메모리 {0}% → {1}%",
            uk: "Пам'ять {0}% → {1}%",
            a,
            b
        )),
        (_, Some(b)) => Some(tf!(
            "Память {0}%",
            "Memory {0}%",
            ar: "الذاكرة {0}%",
            cs: "Paměť {0}%",
            ja: "メモリ {0}%",
            pt: "Memória {0}%",
            zh: "内存 {0}%",
            es: "Memoria {0}%",
            de: "Speicher {0}%",
            fr: "Mémoire {0}%",
            tr: "Bellek %{0}",
            tw: "記憶體 {0}%",
            ko: "메모리 {0}%",
            uk: "Пам'ять {0}%",
            b
        )),
        (Some(a), None) => Some(tf!(
            "Память {0}%",
            "Memory {0}%",
            ar: "الذاكرة {0}%",
            cs: "Paměť {0}%",
            ja: "メモリ {0}%",
            pt: "Memória {0}%",
            zh: "内存 {0}%",
            es: "Memoria {0}%",
            de: "Speicher {0}%",
            fr: "Mémoire {0}%",
            tr: "Bellek %{0}",
            tw: "記憶體 {0}%",
            ko: "메모리 {0}%",
            uk: "Пам'ять {0}%",
            a
        )),
        (None, None) => None,
    }
}

/// Status/feedback line: scanning state, post-Boost `Freed … · Memory …`, or empty.
pub fn feedback_line(snap: &cleanup::Snap) -> String {
    if snap.scanning {
        return scanning_word().to_string();
    }
    if let Some(bytes) = snap.freed {
        let freed = freed_word(bytes);
        return match memory_after(snap.mem_before, snap.mem_after) {
            Some(mem) => format!("{freed} · {mem}"),
            None => freed,
        };
    }
    String::new()
}

/// Shorter 1x1 feedback: scanning or the freed size (memory transition stays on larger cards).
pub fn compact_feedback_line(snap: &cleanup::Snap) -> String {
    if snap.scanning {
        return scanning_word().to_string();
    }
    snap.freed.map_or_else(String::new, freed_word)
}

/// Body of the opt-in Smart Boost notification.
pub fn notify_text(bytes: u64, files: u32) -> String {
    tf!(
        "{0} временных файлов ({1}) можно очистить.",
        "{0} temp files ({1}) can be cleaned.",
        ar: "يمكن تنظيف {0} من الملفات المؤقتة ({1}).",
        cs: "Lze vyčistit {0} dočasných souborů ({1}).",
        ja: "{0} 件の一時ファイル ({1}) を整理できます。",
        pt: "{0} arquivos temporários ({1}) podem ser limpos.",
        zh: "可以清理 {0} 个临时文件（{1}）。",
        es: "Se pueden limpiar {0} archivos temporales ({1}).",
        de: "{0} temporäre Dateien ({1}) können bereinigt werden.",
        fr: "{0} fichiers temporaires ({1}) peuvent être nettoyés.",
        tr: "{0} geçici dosya ({1}) temizlenebilir.",
        tw: "可以清理 {0} 個暫存檔案（{1}）。",
        ko: "임시 파일 {0}개({1})를 정리할 수 있습니다.",
        uk: "Можна очистити {0} тимчасових файлів ({1}).",
        cleanup::fmt_count(files),
        cleanup::fmt_bytes(bytes)
    )
}

/// Memory subtext such as `16.4 / 31.9 GB`, or a compact form on the 1x1 card.
pub fn mem_summary_values(used: u64, total: u64, compact: bool) -> String {
    if compact {
        let gb = 1024.0 * 1024.0 * 1024.0;
        let (u, t) = (used as f64 / gb, total as f64 / gb);
        if t >= 1000.0 {
            format!("{:.1}/{:.1}T", u / 1024.0, t / 1024.0)
        } else {
            format!("{u:.0}/{t:.0}G")
        }
    } else {
        let used = fmt_size(used).replace(" GB", "").replace(" TB", "");
        format!("{used} / {}", fmt_size(total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_memory_summary_keeps_units_short() {
        assert_eq!(mem_summary_values(13_314_398_208, 34_255_641_344, true), "12/32G");
        assert_eq!(mem_summary_values(13_314_398_208, 34_255_641_344, false), "12.4 / 31.9 GB");
        assert_eq!(mem_summary_values(1_300_000_000_000, 2_200_000_000_000, true), "1.2/2.0T");
    }

    #[test]
    fn smart_boost_titles_follow_thresholds() {
        assert_eq!(smart_title(40.0, 100 << 20, 512), "ПК работает плавно");
        assert_eq!(smart_title(90.0, 0, 512), "ПК замедляется после долгой работы?");
        assert_eq!(smart_title(40.0, 600 << 20, 512), "ПК замедляется после долгой работы?");
        assert_eq!(temp_sub(&cleanup::Snap { files: 15_405, ..Default::default() }), "15,405 файлов");
    }

    #[test]
    fn feedback_reports_freed_size_and_memory_transition() {
        assert_eq!(feedback_line(&cleanup::Snap { scanning: true, ..Default::default() }), "Сканирование…");
        assert_eq!(feedback_line(&cleanup::Snap { freed: Some(512), ..Default::default() }), "Освобождено 512 B");
        let snap = cleanup::Snap { freed: Some(913 << 20), mem_before: Some(51), mem_after: Some(42), ..Default::default() };
        assert_eq!(feedback_line(&snap), "Освобождено 913 MB · Память 51% → 42%");
        assert_eq!(notify_text(913 << 20, 15_405), "15,405 временных файлов (913 MB) можно очистить.");
    }
}
