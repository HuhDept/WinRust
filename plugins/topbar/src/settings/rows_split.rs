//! Bar settings: the dock in two pieces and its show-desktop corner.
use super::*;

pub(super) unsafe fn push(rows: &mut Vec<Row>) {
    if crate::mac() {
        return;
    }
    rows.push(toggle(t!("Трей и часы отдельной плашкой", "Tray and clock in a pill of their own", ar: "منطقة الإعلام والساعة في كبسولة منفصلة", ja: "トレイと時計を別のピルに分ける", pt: "Bandeja e relógio em uma pílula separada", zh: "托盘和时钟使用单独的胶囊", cs: "Oznamovací oblast a hodiny v samostatné liště", es: "Bandeja y reloj en una píldora aparte", de: "Infobereich und Uhr in eigener Leiste", fr: "Zone de notification et horloge dans une pastille à part", tr: "Tepsi ve saat ayrı bir hapta", tw: "系統匣和時鐘使用單獨的膠囊", ko: "트레이와 시계를 별도 영역으로", uk: "Трей і годинник окремою плашкою", pl: "Zasobnik i zegar w osobnej kapsule"), crate::opt(Opt::SplitDock) != 0, || {
        flip(Opt::SplitDock);
        relook(true);
    }).hint(t!("Справа, а на боковой панели снизу", "On the right; at the bottom of a side bar", ar: "على اليمين، وفي أسفل الشريط الجانبي", ja: "右側に、縦のバーでは下側に", pt: "À direita; embaixo em uma barra lateral", zh: "位于右侧；侧边任务栏则位于底部", cs: "Vpravo, na boční liště dole", es: "A la derecha; abajo en una barra lateral", de: "Rechts, bei einer seitlichen Leiste unten", fr: "À droite, ou en bas d’une barre latérale", tr: "Sağda; yan çubukta altta", tw: "位於右側；側邊工作列則位於底部", ko: "오른쪽에, 세로 표시줄에서는 아래쪽에", uk: "Праворуч, а на бічній панелі внизу", pl: "Po prawej, a na pasku bocznym na dole")));
    if crate::split_dock() {
        rows.push(toggle(t!("«Свернуть всё» в углу экрана", "Show desktop in the screen corner", ar: "إظهار سطح المكتب في زاوية الشاشة", ja: "画面の隅でデスクトップを表示", pt: "Mostrar a área de trabalho no canto da tela", zh: "屏幕角落显示桌面", cs: "Zobrazit plochu v rohu obrazovky", es: "Mostrar el escritorio en la esquina", de: "Desktop anzeigen in der Bildschirmecke", fr: "Afficher le Bureau dans le coin de l’écran", tr: "Ekran köşesinde masaüstünü göster", tw: "螢幕角落顯示桌面", ko: "화면 모서리에서 바탕 화면 보기", uk: "«Згорнути все» в куті екрана", pl: "Pokaż pulpit w rogu ekranu"), crate::opt(Opt::NoSplitDesk) == 0, || {
            flip(Opt::NoSplitDesk);
            relook(true);
        }));
    }
}
