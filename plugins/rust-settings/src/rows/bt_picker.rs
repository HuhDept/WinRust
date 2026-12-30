//! The Bluetooth picker uses the page's normal rows, keyboard navigation and Back button.
use super::*;

pub(super) fn find_row() -> Row {
    let label = t!("Найти устройства", "Find devices", ar: "البحث عن الأجهزة", ja: "デバイスを検索", pt: "Procurar dispositivos", zh: "查找设备", cs: "Najít zařízení", es: "Buscar dispositivos", de: "Geräte suchen", fr: "Rechercher des appareils", tr: "Aygıtları bul", tw: "尋找裝置", ko: "장치 찾기", uk: "Знайти пристрої", pl: "Znajdź urządzenia");
    let hint = t!("Сначала включите на устройстве режим сопряжения", "Put the device in pairing mode first", ar: "ضع الجهاز في وضع الاقتران أولاً", ja: "先にデバイスをペアリング モードにしてください", pt: "Primeiro coloque o dispositivo no modo de pareamento", zh: "请先让设备进入配对模式", cs: "Nejprve přepněte zařízení do režimu párování", es: "Primero pon el dispositivo en modo de emparejamiento", de: "Versetzen Sie das Gerät zuerst in den Kopplungsmodus", fr: "Mettez d’abord l’appareil en mode association", tr: "Önce aygıtı eşleştirme moduna alın", tw: "請先讓裝置進入配對模式", ko: "먼저 장치를 페어링 모드로 전환하세요", uk: "Спершу увімкніть на пристрої режим сполучення", pl: "Najpierw włącz w urządzeniu tryb parowania");
    Row::Hint(Box::new(Row::Item(label.into(), String::new(), Cmd::BtScan)), hint.into())
}

pub(super) fn rows(s: &bt::State, radio: Row) -> Vec<Row> {
    use bt::Search;
    let title = t!("Устройства поблизости", "Nearby devices", ar: "الأجهزة القريبة", ja: "近くのデバイス", pt: "Dispositivos próximos", zh: "附近的设备", cs: "Zařízení v okolí", es: "Dispositivos cercanos", de: "Geräte in der Nähe", fr: "Appareils à proximité", tr: "Yakındaki aygıtlar", tw: "附近的裝置", ko: "주변 장치", uk: "Пристрої поблизу", pl: "Urządzenia w pobliżu");
    let mut rows = vec![Row::Header(title.into())];
    if s.bt != Some(true) {
        let hint = t!("Включите Bluetooth для поиска устройств", "Turn on Bluetooth to find devices", ar: "شغّل Bluetooth للبحث عن الأجهزة", ja: "Bluetooth をオンにしてデバイスを検索します", pt: "Ative o Bluetooth para procurar dispositivos", zh: "打开蓝牙以查找设备", cs: "Chcete-li hledat zařízení, zapněte Bluetooth", es: "Activa Bluetooth para buscar dispositivos", de: "Bluetooth einschalten, um Geräte zu suchen", fr: "Activez le Bluetooth pour rechercher des appareils", tr: "Aygıt bulmak için Bluetooth’u açın", tw: "開啟藍牙以尋找裝置", ko: "장치를 찾으려면 Bluetooth를 켜세요", uk: "Увімкніть Bluetooth для пошуку пристроїв", pl: "Włącz Bluetooth, aby wyszukać urządzenia");
        rows.push(Row::Hint(Box::new(radio), hint.into()));
        return rows;
    }
    if let Some(d) = s.nearby.iter().find(|d| s.doing(&d.id) == Some(bt::Doing::Pairing)) {
        rows.push(Row::State(d.name.clone(), super::devices::doing_text(bt::Doing::Pairing).into(), Tone::Todo));
        return rows;
    }
    let mut nearby = bt::unpaired(&s.nearby, &s.paired).peekable();
    let action = if matches!(s.search, Search::Running | Search::Waiting) {
        let looking = t!("Поиск устройств…", "Searching for devices…", ar: "جارٍ البحث عن الأجهزة…", ja: "デバイスを検索中…", pt: "Procurando dispositivos…", zh: "正在搜索设备…", cs: "Hledání zařízení…", es: "Buscando dispositivos…", de: "Geräte werden gesucht…", fr: "Recherche d’appareils…", tr: "Aygıtlar aranıyor…", tw: "正在搜尋裝置…", ko: "장치 검색 중…", uk: "Пошук пристроїв…", pl: "Wyszukiwanie urządzeń…");
        let stop = t!("Остановить", "Stop", ar: "إيقاف", ja: "停止", pt: "Parar", zh: "停止", cs: "Zastavit", es: "Detener", de: "Anhalten", fr: "Arrêter", tr: "Durdur", tw: "停止", ko: "중지", uk: "Зупинити", pl: "Zatrzymaj");
        Row::Item(looking.into(), stop.into(), Cmd::BtStop)
    } else {
        let retry = t!("Искать снова", "Search again", ar: "البحث مجددًا", ja: "再検索", pt: "Procurar novamente", zh: "重新搜索", cs: "Hledat znovu", es: "Volver a buscar", de: "Erneut suchen", fr: "Relancer la recherche", tr: "Yeniden ara", tw: "重新搜尋", ko: "다시 검색", uk: "Шукати знову", pl: "Wyszukaj ponownie");
        let status = match s.search {
            Search::Incomplete => t!("Поиск не завершён", "Search incomplete", ar: "لم يكتمل البحث", ja: "検索が完了しませんでした", pt: "Busca incompleta", zh: "搜索未完成", cs: "Hledání nebylo dokončeno", es: "Búsqueda incompleta", de: "Suche unvollständig", fr: "Recherche incomplète", tr: "Arama tamamlanamadı", tw: "搜尋未完成", ko: "검색 미완료", uk: "Пошук не завершено", pl: "Wyszukiwanie niepełne"),
            Search::Ended if nearby.peek().is_none() => t!("Устройства не найдены", "No devices found", ar: "لم يُعثر على أجهزة", ja: "デバイスが見つかりません", pt: "Nenhum dispositivo encontrado", zh: "未找到设备", cs: "Nenalezena žádná zařízení", es: "No se encontraron dispositivos", de: "Keine Geräte gefunden", fr: "Aucun appareil trouvé", tr: "Aygıt bulunamadı", tw: "找不到裝置", ko: "장치를 찾지 못했습니다", uk: "Пристроїв не знайдено", pl: "Nie znaleziono urządzeń"),
            _ => "",
        };
        Row::Item(retry.into(), status.into(), Cmd::BtScan)
    };
    let hint = t!("DualSense: отсоедините USB и удерживайте Create + PS до мигания индикатора", "DualSense: unplug USB and hold Create + PS until the light flashes", ar: "DualSense: افصل USB واضغط مطولاً على Create + PS حتى يومض الضوء", ja: "DualSense: USB を抜き、ライトが点滅するまで Create + PS を長押しします", pt: "DualSense: desconecte o USB e segure Create + PS até a luz piscar", zh: "DualSense：拔下 USB 线，按住 Create + PS 直到指示灯闪烁", cs: "DualSense: odpojte USB a držte Create + PS, dokud kontrolka nezačne blikat", es: "DualSense: desconecta el USB y mantén Create + PS hasta que parpadee la luz", de: "DualSense: USB trennen und Create + PS halten, bis das Licht blinkt", fr: "DualSense : débranchez l’USB et maintenez Create + PS jusqu’au clignotement", tr: "DualSense: USB’yi çıkarıp ışık yanıp sönene kadar Create + PS’ye basın", tw: "DualSense：拔掉 USB 線，按住 Create + PS 直到指示燈閃爍", ko: "DualSense: USB를 빼고 표시등이 깜박일 때까지 Create + PS를 누르세요", uk: "DualSense: від’єднайте USB й утримуйте Create + PS, доки індикатор не заблимає", pl: "DualSense: odłącz USB i przytrzymaj Create + PS, aż lampka zacznie migać");
    rows.push(Row::Hint(Box::new(action), hint.into()));
    let pair = t!("Сопрячь", "Pair", ar: "إقران", ja: "ペアリング", pt: "Parear", zh: "配对", cs: "Spárovat", es: "Emparejar", de: "Koppeln", fr: "Associer", tr: "Eşleştir", tw: "配對", ko: "페어링", uk: "Сполучити", pl: "Sparuj");
    rows.extend(nearby.map(|d| Row::Item(d.name.clone(), pair.into(), Cmd::BtPair(d.id.clone()))));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_is_visible_before_the_first_result_and_only_offers_unpaired_devices() {
        let mut s = bt::State::default();
        s.bt = Some(true);
        s.search = bt::Search::Running;
        let view = |s: &bt::State| rows(s, Row::Switch("Bluetooth".into(), bt_on, Op::Bt));
        assert!(matches!(&view(&s)[1], Row::Hint(row, _) if matches!(**row, Row::Item(_, _, Cmd::BtStop))));
        let dev = |id: &str| bt::Dev { id: id.into(), name: "Wireless Controller".into(), ..Default::default() };
        s.nearby = vec![dev("old"), dev("new")];
        s.paired.push(dev("old"));
        let v = view(&s);
        assert!(matches!(&v[2..], [Row::Item(_, _, Cmd::BtPair(id))] if id == "new"));
        s.nearby.clear();
        s.search = bt::Search::Ended;
        let retry = |s: &bt::State| match &view(s)[1] {
            Row::Hint(row, _) => match row.as_ref() { Row::Item(_, label, Cmd::BtScan) => label.clone(), _ => panic!() },
            _ => panic!(),
        };
        let empty = retry(&s);
        s.search = bt::Search::Incomplete;
        assert_ne!(retry(&s), empty, "a failed scan is not an empty room");
        s.bt = Some(false);
        assert!(matches!(&view(&s)[1], Row::Hint(row, _) if matches!(**row, Row::Switch(_, _, Op::Bt))));
    }
}
