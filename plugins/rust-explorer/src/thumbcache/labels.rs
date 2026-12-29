//! Localized labels for the thumbnail cache editor.
use super::Cache;
use crate::t;

pub(super) fn title() -> &'static str {
    t!("Кэши миниатюр", "Thumbnail caches", pl: "Pamięć podręczna miniatur", ar: "ذاكرة الصور المصغرة المؤقتة", ja: "サムネイルキャッシュ", pt: "Caches de miniaturas",
        zh: "缩略图缓存", cs: "Mezipaměti náhledů", es: "Cachés de miniaturas", de: "Vorschaubildspeicher",
        fr: "Caches des miniatures", tr: "Küçük resim önbellekleri", tw: "縮圖快取", ko: "미리 보기 캐시", uk: "Кеші ескізів")
}

pub(super) fn category(cache: Cache) -> &'static str {
    match cache {
        Cache::Media => t!("Фото и видео", "Images and videos", pl: "Obrazy i filmy", ar: "الصور والفيديو", ja: "画像と動画", pt: "Imagens e vídeos", zh: "图片和视频", cs: "Obrázky a videa",
            es: "Imágenes y vídeos", de: "Bilder und Videos", fr: "Images et vidéos", tr: "Resimler ve videolar", tw: "圖片和影片", ko: "이미지 및 동영상", uk: "Зображення та відео"),
        Cache::Models => t!("3D-файлы", "3D files", pl: "Pliki 3D", ar: "ملفات ثلاثية الأبعاد", ja: "3Dファイル", pt: "Arquivos 3D", zh: "3D 文件", cs: "3D soubory",
            es: "Archivos 3D", de: "3D-Dateien", fr: "Fichiers 3D", tr: "3B dosyalar", tw: "3D 檔案", ko: "3D 파일", uk: "3D-файли"),
    }
}

pub(super) fn file_type() -> &'static str {
    t!("Тип файла", "File type", pl: "Typ pliku", ar: "نوع الملف", ja: "ファイルの種類", pt: "Tipo de arquivo", zh: "文件类型", cs: "Typ souboru", es: "Tipo de archivo",
        de: "Dateityp", fr: "Type de fichier", tr: "Dosya türü", tw: "檔案類型", ko: "파일 형식", uk: "Тип файлу")
}

pub(super) fn used() -> &'static str {
    t!("Занято", "Used", pl: "Zajęte", ar: "المستخدم", ja: "使用中", pt: "Em uso", zh: "已用", cs: "Využito", es: "En uso", de: "Belegt", fr: "Utilisé",
        tr: "Kullanılan", tw: "已使用", ko: "사용 중", uk: "Зайнято")
}

pub(super) fn loading() -> &'static str {
    t!("Подсчёт…", "Calculating…", pl: "Obliczanie…", ar: "جارٍ الحساب…", ja: "計算中…", pt: "Calculando…", zh: "正在计算…", cs: "Výpočet…", es: "Calculando…",
        de: "Berechnung…", fr: "Calcul…", tr: "Hesaplanıyor…", tw: "正在計算…", ko: "계산 중…", uk: "Обчислення…")
}

pub(super) fn size_title() -> &'static str {
    t!("Лимит", "Limit", pl: "Limit", ar: "الحد", ja: "上限", pt: "Limite", zh: "上限", cs: "Limit", es: "Límite", de: "Limit", fr: "Limite",
        tr: "Sınır", tw: "上限", ko: "한도", uk: "Ліміт")
}

pub(super) fn unit_title() -> &'static str {
    t!("Единица", "Unit", pl: "Jednostka", ar: "الوحدة", ja: "単位", pt: "Unidade", zh: "单位", cs: "Jednotka", es: "Unidad", de: "Einheit", fr: "Unité",
        tr: "Birim", tw: "單位", ko: "단위", uk: "Одиниця")
}

pub(super) fn save() -> &'static str {
    t!("Сохранить", "Save", pl: "Zapisz", ar: "حفظ", ja: "保存", pt: "Salvar", zh: "保存", cs: "Uložit", es: "Guardar", de: "Speichern", fr: "Enregistrer",
        tr: "Kaydet", tw: "儲存", ko: "저장", uk: "Зберегти")
}

pub(super) fn cancel() -> &'static str {
    t!("Отмена", "Cancel", pl: "Anuluj", ar: "إلغاء", ja: "キャンセル", pt: "Cancelar", zh: "取消", cs: "Zrušit", es: "Cancelar", de: "Abbrechen", fr: "Annuler",
        tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати")
}
