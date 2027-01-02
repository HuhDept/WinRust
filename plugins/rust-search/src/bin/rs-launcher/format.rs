pub(crate) fn launcher_title() -> &'static str {
    winrust_common::tr!("rust_search.winrust_search")
}

pub(crate) fn size_text(b: u64) -> String {
    #[allow(clippy::match_overlapping_arm)] // first match wins
    let (v, u) = match b {
        0..1024 => return format!("{b} B"),
        ..1_048_576 => (b as f64 / 1024.0, "KB"),
        ..1_073_741_824 => (b as f64 / 1_048_576.0, "MB"),
        _ => (b as f64 / 1_073_741_824.0, "GB"),
    };
    format!("{v:.1} {u}")
}

/// "3 файла", "3 files", "3 ファイル", "3 arquivos", "3 个文件": Russian needs three forms, the others one or two.
pub(crate) fn count_text(n: usize, ru: (&str, &str, &str), en: &str, ja: &str, zh: &str) -> String {
    use winrust_common::plural::{PluralForm, category};
    let lang = winrust_common::lang!();
    let form = category(lang, n as u64);
    match lang {
        winrust_common::Lang::Ru => format!("{n} {}", match form {
            PluralForm::One => ru.0,
            PluralForm::Few => ru.1,
            _ => ru.2,
        }),
        winrust_common::Lang::Uk => {
            let forms = match en {
                "file" => ("файл", "файли", "файлів"),
                "item" => ("елемент", "елементи", "елементів"),
                "registry entry" => ("запис", "записи", "записів"),
                _ => ("результат", "результати", "результатів"),
            };
            format!("{n} {}", match form {
                PluralForm::One => forms.0,
                PluralForm::Few => forms.1,
                _ => forms.2,
            })
        }
        winrust_common::Lang::Pl => {
            let forms = match en {
                "file" => ("plik", "pliki", "plików"),
                "item" => ("element", "elementy", "elementów"),
                "registry entry" => ("wpis rejestru", "wpisy rejestru", "wpisów rejestru"),
                _ => ("wynik", "wyniki", "wyników"),
            };
            format!("{n} {}", match form {
                PluralForm::One => forms.0,
                PluralForm::Few => forms.1,
                _ => forms.2,
            })
        }
        winrust_common::Lang::Ca => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "fitxer",
            ("file", false) => "fitxers",
            ("item", true) => "element",
            ("item", false) => "elements",
            ("registry entry", true) => "entrada del registre",
            ("registry entry", false) => "entrades del registre",
            (_, true) => "resultat",
            _ => "resultats",
        }),
        winrust_common::Lang::Es => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "archivo",
            ("file", false) => "archivos",
            ("item", true) => "elemento",
            ("item", false) => "elementos",
            ("registry entry", true) => "entrada del registro",
            ("registry entry", false) => "entradas del registro",
            (_, true) => "resultado",
            _ => "resultados",
        }),
        winrust_common::Lang::De => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "Datei",
            ("file", false) => "Dateien",
            ("item", true) => "Element",
            ("item", false) => "Elemente",
            ("registry entry", true) => "Registrierungseintrag",
            ("registry entry", false) => "Registrierungseinträge",
            (_, true) => "Ergebnis",
            _ => "Ergebnisse",
        }),
        winrust_common::Lang::Fr => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "fichier",
            ("file", false) => "fichiers",
            ("item", true) => "élément",
            ("item", false) => "éléments",
            ("registry entry", true) => "entrée du registre",
            ("registry entry", false) => "entrées du registre",
            (_, true) => "résultat",
            _ => "résultats",
        }),
        winrust_common::Lang::Tr => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "dosya",
            ("file", false) => "dosya",
            ("item", true) => "öğe",
            ("item", false) => "öğe",
            ("registry entry", true) => "kayıt defteri girdisi",
            ("registry entry", false) => "kayıt defteri girdisi",
            (_, true) => "sonuç",
            _ => "sonuç",
        }),
        winrust_common::Lang::ZhTw => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "個檔案",
            ("file", false) => "個檔案",
            ("item", true) => "個項目",
            ("item", false) => "個項目",
            ("registry entry", true) => "個登錄檔項目",
            ("registry entry", false) => "個登錄檔項目",
            (_, true) => "筆結果",
            _ => "筆結果",
        }),
        winrust_common::Lang::Ko => format!("{n}{}", match en {
            "file" => "개 파일",
            "item" => "개 항목",
            "registry entry" => "개 레지스트리 항목",
            _ => "개 결과",
        }),
        winrust_common::Lang::Ja => format!("{n} {ja}"),
        winrust_common::Lang::Pt => count_pt(n, en),
        winrust_common::Lang::Zh => format!("{n} {zh}"),
        winrust_common::Lang::Ar => count_ar(n, en),
        winrust_common::Lang::Id => format!("{n} {}", match en {
            "file" => "file",
            "item" => "item",
            "registry entry" => "entri registry",
            _ => "hasil",
        }),
        winrust_common::Lang::Nl => format!("{n} {}", match (en, n == 1) {
            ("file", true) => "bestand",
            ("file", false) => "bestanden",
            ("item", true) => "item",
            ("item", false) => "items",
            ("registry entry", true) => "registervermelding",
            ("registry entry", false) => "registervermeldingen",
            (_, true) => "resultaat",
            _ => "resultaten",
        }),
        winrust_common::Lang::It => format!("{n} {}", match (en, n == 1) {
            ("file", _) => "file",
            ("item", true) => "elemento",
            ("item", false) => "elementi",
            ("registry entry", true) => "voce del Registro di sistema",
            ("registry entry", false) => "voci del Registro di sistema",
            (_, true) => "risultato",
            _ => "risultati",
        }),
        winrust_common::Lang::Lo => format!("{n} {}", match en {
            "file" => "ໄຟລ໌",
            "item" => "ລາຍການ",
            "registry entry" => "ລາຍການ registry",
            _ => "ຜົນລັບ",
        }),
        winrust_common::Lang::En | winrust_common::Lang::Cs => count_en(n, en),
    }
}

fn count_en(n: usize, en: &str) -> String {
    match en.strip_suffix('y') {
        _ if n == 1 => format!("1 {en}"),
        Some(stem) => format!("{n} {stem}ies"), // registry entries
        None => format!("{n} {en}s"),
    }
}

fn count_pt(n: usize, en: &str) -> String {
    format!("{n} {}", match (en, n == 1) {
        ("file", true) => "arquivo",
        ("file", false) => "arquivos",
        ("item", true) => "item",
        ("item", false) => "itens",
        ("registry entry", true) => "entrada",
        ("registry entry", false) => "entradas",
        (_, true) => "resultado",
        _ => "resultados",
    })
}

fn count_ar(n: usize, en: &str) -> String {
    use winrust_common::{Lang, plural::{PluralForm, category}};
    // one, two, 3..=10, 11..=99, the rest; one and two are said by the noun itself, so they take no digit
    let (one, two, few, many, bare) = match en {
        "file" => ("ملف واحد", "ملفان", "ملفات", "ملفًا", "ملف"),
        "item" => ("عنصر واحد", "عنصران", "عناصر", "عنصرًا", "عنصر"),
        "registry entry" => ("إدخال واحد في السجل", "إدخالان في السجل", "إدخالات في السجل", "إدخالًا في السجل", "إدخال في السجل"),
        _ => ("نتيجة واحدة", "نتيجتان", "نتائج", "نتيجةً", "نتيجة"),
    };
    match category(Lang::Ar, n as u64) {
        PluralForm::One => one.into(),
        PluralForm::Two => two.into(),
        PluralForm::Few => format!("{n} {few}"),
        PluralForm::Many => format!("{n} {many}"),
        PluralForm::Zero | PluralForm::Other => format!("{n} {bare}"),
    }
}

pub(crate) fn files_text(n: usize) -> String {
    count_text(n, ("файл", "файла", "файлов"), "file", "ファイル", "个文件")
}

pub(crate) fn items_text(n: usize) -> String {
    count_text(n, ("элемент", "элемента", "элементов"), "item", "項目", "个项目")
}

pub(crate) fn entries_text(n: usize) -> String {
    count_text(n, ("запись", "записи", "записей"), "registry entry", "エントリ", "个注册表项")
}

pub(crate) fn results_text(n: usize) -> String {
    count_text(n, ("результат", "результата", "результатов"), "result", "件", "个结果")
}


pub(crate) fn purge_working_hint(open: winrust_common::shortcuts::Shortcut, alt: winrust_common::shortcuts::Shortcut) -> String {
    let sc = if !open.is_none() { open } else { alt };
    if sc.is_none() {
        winrust_common::tr!("rust_search.esc_hides_this_card_the").into()
    } else {
        winrust_common::trf!("rust_search.esc_hides_this_card_the_2", sc.format())
    }
}

#[cfg(test)]
mod tests {
    use super::{count_ar, count_en, count_pt};

    #[test]
    fn english_and_portuguese_counts_have_their_plurals() {
        for (name, en, pt) in [("file", "files", "arquivos"), ("item", "items", "itens"), ("registry entry", "registry entries", "entradas"), ("result", "results", "resultados")] {
            assert_eq!((count_en(1, name), count_en(3, name)), (format!("1 {name}"), format!("3 {en}")));
            assert_eq!(count_pt(3, name), format!("3 {pt}"));
        }
        assert_eq!((count_pt(1, "file"), count_pt(0, "file")), ("1 arquivo".into(), "0 arquivos".into()));
    }

    #[test]
    fn arabic_one_and_two_have_no_digit() {
        assert_eq!(count_ar(1, "file"), "ملف واحد");
        assert_eq!(count_ar(2, "file"), "ملفان");
        assert_eq!(count_ar(1, "item"), "عنصر واحد");
        assert_eq!(count_ar(1, "registry entry"), "إدخال واحد في السجل");
        assert_eq!(count_ar(2, "registry entry"), "إدخالان في السجل");
        assert_eq!(count_ar(1, "result"), "نتيجة واحدة");
        assert_eq!(count_ar(2, "result"), "نتيجتان");
        assert_eq!(count_ar(3, "file"), "3 ملفات");
        assert_eq!(count_ar(11, "file"), "11 ملفًا");
        assert_eq!(count_ar(100, "file"), "100 ملف");
    }
}
