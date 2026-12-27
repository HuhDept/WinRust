//! What it says.

pub(super) fn window() -> &'static str {
    t!("Окно", "Window", ar: "نافذة", ja: "ウィンドウ", pt: "Janela", zh: "窗口", es: "Ventana", de: "Fenster", fr: "Fenêtre", tr: "Pencere", tw: "視窗", uk: "Вікно", pl: "Okno")
}

pub(super) fn minimize() -> &'static str {
    t!("Свернуть", "Minimize", ar: "تصغير", ja: "最小化", pt: "Minimizar", zh: "最小化", es: "Minimizar", de: "Minimieren", fr: "Réduire", tr: "Simge durumuna küçült", tw: "最小化", uk: "Згорнути", pl: "Minimalizuj")
}

pub(super) fn restore() -> &'static str {
    t!("Обычный размер", "Restore", ar: "استعادة", ja: "元のサイズに戻す", pt: "Restaurar", zh: "还原", es: "Restaurar", de: "Wiederherstellen", fr: "Restaurer", tr: "Önceki boyut", tw: "還原", uk: "Звичайний розмір", pl: "Przywróć")
}

pub(super) fn monitor() -> &'static str {
    t!("На следующий монитор", "Move to the next monitor", ar: "نقل إلى الشاشة التالية", ja: "次のモニターへ移動", pt: "Mover para o próximo monitor", zh: "移到下一个显示器", es: "Mover al siguiente monitor", de: "Auf den nächsten Monitor", fr: "Déplacer vers l’écran suivant", tr: "Sonraki ekrana taşı", tw: "移至下一個顯示器", uk: "На наступний монітор", pl: "Przenieś na następny monitor")
}

/// The choice per app, on its name.
pub(super) fn hide_row() -> &'static str {
    t!("Скрывать верхнюю строку приложения", "Hide its top row", ar: "إخفاء الصف العلوي للتطبيق", ja: "アプリの最上部の行を隠す", pt: "Ocultar a linha superior do app", zh: "隐藏此应用的顶部行", es: "Ocultar su fila superior", de: "Oberste Zeile der App ausblenden", fr: "Masquer sa ligne supérieure", tr: "Uygulamanın üst satırını gizle", tw: "隱藏此應用程式的頂端列", uk: "Приховувати верхній рядок програми", pl: "Ukryj górny wiersz aplikacji")
}

/// The setting: its name and what it does.
pub(in crate::menubar) fn setting_words() -> (&'static str, &'static str) {
    (
        t!("Заголовки окон в панели вверху", "Title bars in the top bar", ar: "أشرطة العناوين في الشريط العلوي", ja: "タイトルバーを上部バーに表示", pt: "Barras de título na barra superior", zh: "标题栏并入顶部栏", es: "Barras de título en la barra superior", de: "Titelleisten in der oberen Leiste", fr: "Barres de titre dans la barre supérieure", tr: "Başlık çubukları üst çubukta", tw: "標題列併入頂端列", uk: "Заголовки вікон у верхній панелі", pl: "Paski tytułu na górnym pasku"),
        t!("Меню и кнопки развёрнутого окна видны там", "Shows the menus and buttons of a maximized app there", ar: "تظهر هناك قوائم التطبيق المكبّر وأزراره", ja: "最大化したアプリのメニューとボタンをそこに表示します", pt: "Mostra ali os menus e botões de um app maximizado", zh: "在那里显示最大化应用的菜单和按钮", es: "Muestra allí los menús y botones de una app maximizada", de: "Zeigt dort Menüs und Schaltflächen einer maximierten App", fr: "Y affiche les menus et boutons d’une app agrandie", tr: "Ekranı kaplayan uygulamanın menülerini ve düğmelerini orada gösterir", tw: "在那裡顯示最大化應用程式的選單和按鈕", uk: "Там видно меню й кнопки розгорнутого вікна", pl: "Pokazuje tam menu i przyciski zmaksymalizowanej aplikacji"),
    )
}
