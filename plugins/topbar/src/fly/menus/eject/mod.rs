//! "Safely remove hardware" of the bar's menu: the removable disks, each removed by a click. Windows' old dialog
//! (hotplug.dll through Control_RunDLL) opens, but refuses every device since Windows 10 (#4707).
use super::*;

mod devices;
use devices::Device;

fn title() -> String {
    winrust_common::barmenu::label(crate::barmenu::Item::Hardware, 0)
}

fn row(d: &Device) -> MItem {
    let label = tf!("Извлечь {}", "Eject {}", id: "Keluarkan {}", ar: "إخراج {}", ja: "{} の取り出し", pt: "Ejetar {}", zh: "弹出 {}", cs: "Vysunout {}", es: "Expulsar {}", de: "{} auswerfen", fr: "Éjecter {}", tr: "{} aygıtını çıkar", tw: "退出 {}", ko: "{} 꺼내기", uk: "Вийняти {}", pl: "Wysuń {}", d.name);
    let drives = d.drives.iter().map(|c| format!("{c}:")).collect::<Vec<_>>().join(" ");
    MItem::new(label).hint(drives)
}

pub(super) unsafe fn open_menu(x: i32) {
    let bar = PICK_BAR.get();
    let list = devices::list();
    if list.is_empty() {
        let msg = t!("Нет устройств для безопасного извлечения", "No devices to remove safely", id: "Tidak ada perangkat yang perlu dikeluarkan dengan aman", ar: "لا توجد أجهزة لإزالتها بأمان", ja: "安全に取り外せるデバイスはありません", pt: "Nenhum dispositivo para remover com segurança", zh: "没有可安全删除的设备", cs: "Nejsou žádná zařízení k bezpečnému odebrání", es: "No hay dispositivos para quitar de forma segura", de: "Keine Geräte zum sicheren Entfernen", fr: "Aucun périphérique à retirer en toute sécurité", tr: "Güvenle kaldırılabilecek aygıt yok", tw: "沒有可安全移除的裝置", ko: "안전하게 제거할 장치가 없습니다", uk: "Немає пристроїв для безпечного виймання", pl: "Brak urządzeń do bezpiecznego usunięcia");
        MessageBoxW(null_mut(), wide(msg).as_ptr(), wide(&title()).as_ptr(), MB_OK | MB_ICONINFORMATION);
        return;
    }
    let rows = list.iter().map(row).collect();
    widen_next_menu(80);
    menu(x, Some((null_mut(), "\u{E88E}", title(), String::new())), rows, move |i| {
        if let Some(d) = list.into_iter().nth(i) {
            crate::shared::spawn(move || remove(&d));
        }
    });
    if let Some(bar) = bar {
        move_menu(x, bar, crate::at_top());
    }
}

fn remove(d: &Device) {
    if devices::eject(&d.id) {
        if !crate::toast_enabled(opt(Opt::NoToasts)) || !crate::notif::welcome() { return; }
        let head = t!("Оборудование может быть извлечено", "Safe to remove hardware", id: "Perangkat aman dilepas", ar: "يمكن إزالة الجهاز بأمان", ja: "ハードウェアの取り外し", pt: "O hardware pode ser removido com segurança", zh: "安全地移除硬件", cs: "Hardware lze bezpečně odebrat", es: "Es seguro quitar el hardware", de: "Hardware kann jetzt entfernt werden", fr: "Le matériel peut être retiré en toute sécurité", tr: "Donanım güvenle kaldırılabilir", tw: "可以放心移除硬體", ko: "하드웨어 안전 제거", uk: "Обладнання можна вийняти", pl: "Sprzęt może być bezpiecznie usunięty");
        let body = tf!("Устройство «{}» можно безопасно отключить от компьютера.", "'{}' can now be safely removed from the computer.", id: "'{}' sekarang aman dilepas dari komputer.", ar: "يمكن الآن إزالة '{}' بأمان من الكمبيوتر.", ja: "'{}' はコンピューターから安全に取り外すことができます。", pt: "'{}' já pode ser removido do computador com segurança.", zh: "现在可以安全地从计算机中移除“{}”。", cs: "Zařízení „{}“ lze nyní bezpečně odebrat z počítače.", es: "Ya se puede quitar '{}' del equipo de forma segura.", de: "'{}' kann jetzt sicher vom Computer entfernt werden.", fr: "« {} » peut maintenant être retiré de l’ordinateur en toute sécurité.", tr: "'{}' artık bilgisayardan güvenle çıkarılabilir.", tw: "現在可以安全地從電腦移除「{}」。", ko: "이제 '{}' 장치를 컴퓨터에서 안전하게 제거할 수 있습니다.", uk: "Пристрій «{}» можна безпечно від’єднати від комп’ютера.", pl: "Urządzenie „{}” można teraz bezpiecznie odłączyć od komputera.", d.name);
        let card = crate::notify_ui::ToastCard::new(crate::notify_ui::ToastSource::TrayBalloon, title(), head.into(), body, crate::clock::short_time_now(), crate::notify_ui::model::DEFAULT_TIMEOUT_MS);
        crate::notify_ui::enqueue(card);
        unsafe { PostMessageW(BAR.load(Relaxed) as HWND, TOAST, 0, 0) };
        return;
    }
    let msg = tf!("Не удалось извлечь «{}». Закройте программы и окна, которые могут его использовать, и повторите попытку.", "Could not eject '{}'. Close any programs or windows that might be using it, then try again.", id: "Tidak dapat mengeluarkan '{}'. Tutup program atau jendela yang mungkin memakainya, lalu coba lagi.", ar: "تعذر إخراج '{}'. أغلق البرامج أو النوافذ التي قد تستخدمه ثم حاول مرة أخرى.", ja: "'{}' を取り出せませんでした。使用中のプログラムやウィンドウを閉じてから、もう一度お試しください。", pt: "Não foi possível ejetar '{}'. Feche os programas ou janelas que possam estar usando o dispositivo e tente novamente.", zh: "无法弹出“{}”。请关闭可能正在使用该设备的程序或窗口，然后重试。", cs: "Zařízení „{}“ nelze vysunout. Zavřete programy nebo okna, která ho mohou používat, a zkuste to znovu.", es: "No se pudo expulsar '{}'. Cierra los programas o ventanas que puedan estar usándolo e inténtalo de nuevo.", de: "'{}' konnte nicht ausgeworfen werden. Schließen Sie alle Programme oder Fenster, die das Gerät verwenden könnten, und versuchen Sie es erneut.", fr: "Impossible d’éjecter « {} ». Fermez les programmes ou fenêtres qui pourraient l’utiliser, puis réessayez.", tr: "'{}' çıkarılamadı. Aygıtı kullanıyor olabilecek programları veya pencereleri kapatıp yeniden deneyin.", tw: "無法退出「{}」。請關閉可能正在使用該裝置的程式或視窗，然後再試一次。", ko: "'{}' 장치를 꺼낼 수 없습니다. 장치를 사용 중일 수 있는 프로그램이나 창을 닫고 다시 시도하세요.", uk: "Не вдалося вийняти «{}». Закрийте програми або вікна, які можуть його використовувати, і повторіть спробу.", pl: "Nie można wysunąć urządzenia „{}”. Zamknij programy lub okna, które mogą go używać, i spróbuj ponownie.", d.name);
    unsafe { MessageBoxW(null_mut(), wide(&msg).as_ptr(), wide(&title()).as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND) };
}

#[test]
fn a_row_names_the_device_and_its_drives() {
    let r = row(&Device { id: "x".into(), name: "SanDisk".into(), drives: vec!['E', 'F'] });
    assert!(r.label.contains("SanDisk"));
    assert_eq!(r.hint, "E: F:");
}
