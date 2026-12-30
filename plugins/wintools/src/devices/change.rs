//! Everything that changes a device: enable and disable, Windows' own driver update, rollback and removal, the rescan.
use super::{
    SET,
    guard::{Guard, PROTECTED, removal},
    list::load,
    selected_dev,
};
use crate::gui::*;
use std::{cell::Cell, ptr::null};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use winrust_common::{t, tf};

thread_local!(static BUSY: Cell<bool> = const { Cell::new(false) });

/// While it lives the list is not read again by itself: the device in hand belongs to the set that `load` replaces.
struct Busy;

impl Busy {
    fn new() -> Self {
        BUSY.set(true);
        Busy
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

pub(super) fn busy() -> bool {
    BUSY.get()
}

pub(super) fn change(h: HWND, enable: bool) {
    let _busy = Busy::new();
    let Some(d) = selected_dev() else { return };
    if !enable {
        if PROTECTED.contains(&d.class.to_lowercase().as_str()) {
            return info(h, t!("Это устройство нужно самой системе, отключать его здесь нельзя", "Windows needs this device; it cannot be disabled here", ar: "يحتاج Windows إلى هذا الجهاز؛ لا يمكن تعطيله هنا", zh: "Windows 需要此设备，无法在此处禁用", tw: "Windows 需要此裝置，無法在此停用", uk: "Цей пристрій потрібен самій системі, вимикати його тут не можна", es: "Windows necesita este dispositivo; no se puede deshabilitar aquí", fr: "Windows a besoin de ce périphérique ; il ne peut pas être désactivé ici", de: "Windows braucht dieses Gerät; es kann hier nicht deaktiviert werden", tr: "Windows'un bu aygıta ihtiyacı var; burada devre dışı bırakılamaz", pl: "Windows potrzebuje tego urządzenia; nie można go tu wyłączyć"));
        }
        if !confirm(h, &tf!("Отключить «{}»?", "Disable '{}'?", ar: "تعطيل '{}'؟", zh: "要禁用“{}”吗？", tw: "要停用「{}」嗎？", uk: "Вимкнути «{}»?", es: "¿Deshabilitar «{}»?", fr: "Désactiver « {} » ?", de: "„{}“ deaktivieren?", tr: "\"{}\" devre dışı bırakılsın mı?", pl: "Wyłączyć „{}”?", d.name)) {
            return;
        }
    }
    let mut p: SP_PROPCHANGE_PARAMS = unsafe { std::mem::zeroed() };
    p.ClassInstallHeader = SP_CLASSINSTALL_HEADER { cbSize: size_of::<SP_CLASSINSTALL_HEADER>() as u32, InstallFunction: DIF_PROPERTYCHANGE };
    p.StateChange = if enable { DICS_ENABLE } else { DICS_DISABLE };
    p.Scope = DICS_FLAG_GLOBAL;
    let ok = unsafe {
        SetupDiSetClassInstallParamsW(SET.get(), &d.data, &p.ClassInstallHeader, size_of::<SP_PROPCHANGE_PARAMS>() as u32) != 0 && SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, SET.get(), &d.data) != 0
    };
    if ok {
        load();
    } else {
        let code = std::io::Error::last_os_error();
        info(h, &format!("{code}\n\n{}", t!("Нужны права администратора: меню «Действие».", "Administrator rights are needed: see the Action menu.", zh: "需要管理员权限：请使用“操作”菜单。", tw: "需要系統管理員權限：請見「動作」選單。", uk: "Потрібні права адміністратора: меню «Дія».", ar: "حقوق المسؤول مطلوبة: راجع قائمة الإجراء.", es: "Se necesitan derechos de administrador: consulte el menú Acción.", fr: "Il faut les droits d’administrateur : voir le menu Action.", de: "Administratorrechte sind erforderlich: siehe Menü „Aktion“.", tr: "Yönetici hakları gerekiyor: Eylem menüsüne bakın.", pl: "Wymagane są uprawnienia administratora: zobacz menu Akcja.")));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Driver {
    Update,
    Rollback,
    Uninstall,
}

/// Windows' own driver calls (newdev.dll), so its wizard, checks and restore points apply.
pub(super) fn driver(h: HWND, what: Driver) {
    let _busy = Busy::new();
    let Some(d) = selected_dev() else { return };
    let guard = if what == Driver::Uninstall { removal(&d.class, d.absent) } else { Guard::Free };
    if guard == Guard::Refuse {
        return info(h, t!("Это устройство нужно самой системе, удалять его здесь нельзя", "Windows needs this device; it cannot be removed here", ar: "يحتاج Windows إلى هذا الجهاز؛ لا يمكن إزالته هنا", zh: "Windows 需要此设备，无法在此处卸载", tw: "Windows 需要此裝置，無法在此移除", uk: "Цей пристрій потрібен самій системі, видаляти його тут не можна", es: "Windows necesita este dispositivo; no se puede quitar aquí", fr: "Windows a besoin de ce périphérique ; il ne peut pas être supprimé ici", de: "Windows braucht dieses Gerät; es kann hier nicht entfernt werden", tr: "Windows'un bu aygıta ihtiyacı var; buradan kaldırılamaz", pl: "Windows potrzebuje tego urządzenia; nie można go tu usunąć"));
    }
    let ask = match what {
        Driver::Update => None,
        Driver::Rollback => Some(tf!("Откатить драйвер «{}» к предыдущему?", "Roll '{}' back to its previous driver?", ar: "استرجاع '{}' إلى برنامج تشغيله السابق؟", zh: "要将“{}”回退到以前的驱动程序吗？", tw: "要將「{}」回復至先前的驅動程式嗎？", uk: "Відкотити драйвер «{}» до попередньої версії?", es: "¿Volver «{}» a su controlador anterior?", fr: "Restaurer le pilote précédent de « {} » ?", de: "Den vorherigen Treiber von „{}“ wiederherstellen?", tr: "\"{}\" önceki sürücüsüne döndürülsün mü?", pl: "Przywrócić poprzedni sterownik urządzenia „{}”?", d.name)),
        Driver::Uninstall => Some(tf!("Удалить устройство «{}»?", "Remove the device '{}'?", ar: "إزالة الجهاز '{}'؟", zh: "要卸载设备“{}”吗？", tw: "要移除裝置「{}」嗎？", uk: "Видалити пристрій «{}»?", es: "¿Quitar el dispositivo «{}»?", fr: "Supprimer le périphérique « {} » ?", de: "Das Gerät „{}“ entfernen?", tr: "\"{}\" aygıtı kaldırılsın mı?", pl: "Usunąć urządzenie „{}”?", d.name)),
    };
    if ask.is_some_and(|q| !confirm(h, &q)) {
        return;
    }
    if guard == Guard::Warn && !confirm(h, &tf!("«{}» — видеокарта. Экран может погаснуть или перейти в низкое разрешение и остаться таким до перезагрузки. Драйвер остаётся в Windows, поэтому после перезагрузки видеокарта вернётся.\n\nСохраните свою работу. Всё равно удалить?", "'{}' is a graphics card. The screen may go black or drop to a low resolution and stay so until a restart. Windows keeps the driver, so the card is back after a restart.\n\nSave your work first. Remove it anyway?", ar: "'{}' بطاقة رسومات. قد تصبح الشاشة سوداء أو تنخفض إلى دقة منخفضة وتبقى كذلك حتى إعادة التشغيل. يحتفظ Windows ببرنامج التشغيل، لذا تعود البطاقة بعد إعادة التشغيل.\n\nاحفظ عملك أولًا. إزالتها على أي حال؟", ja: "「{}」はグラフィックス カードです。画面が真っ暗になるか低い解像度になり、再起動するまでそのままになることがあります。ドライバーは Windows に残るため、再起動するとカードは元に戻ります。\n\n先に作業を保存してください。それでも削除しますか？", pt: "'{}' é uma placa de vídeo. A tela pode ficar preta ou cair para uma resolução baixa e continuar assim até reiniciar. O Windows mantém o driver, então a placa volta após reiniciar.\n\nSalve seu trabalho antes. Remover mesmo assim?", zh: "“{}”是显卡。屏幕可能会变黑或降到低分辨率，直到重新启动。Windows 会保留驱动程序，因此重新启动后显卡会恢复。\n\n请先保存您的工作。仍要卸载吗？", es: "«{}» es una tarjeta gráfica. La pantalla puede quedarse en negro o bajar a una resolución baja hasta reiniciar. Windows conserva el controlador, así que la tarjeta vuelve tras reiniciar.\n\nGuarde antes su trabajo. ¿Quitarla de todos modos?", de: "„{}“ ist eine Grafikkarte. Der Bildschirm kann schwarz werden oder auf eine niedrige Auflösung wechseln und bis zum Neustart so bleiben. Windows behält den Treiber, nach einem Neustart ist die Karte wieder da.\n\nSpeichern Sie zuerst Ihre Arbeit. Trotzdem entfernen?", fr: "« {} » est une carte graphique. L'écran peut devenir noir ou passer en basse résolution et le rester jusqu'au redémarrage. Windows conserve le pilote : la carte revient après un redémarrage.\n\nEnregistrez d'abord votre travail. La supprimer quand même ?", tr: "'{}' bir ekran kartı. Ekran kararabilir veya düşük çözünürlüğe geçebilir ve yeniden başlatana kadar öyle kalabilir. Windows sürücüyü saklar, bu yüzden kart yeniden başlatınca geri gelir.\n\nÖnce çalışmanızı kaydedin. Yine de kaldırılsın mı?", tw: "「{}」是顯示卡。螢幕可能會變黑或降為低解析度，直到重新啟動為止。Windows 會保留驅動程式，因此重新啟動後顯示卡會恢復。\n\n請先儲存您的工作。仍要移除嗎？", ko: "'{}'은(는) 그래픽 카드입니다. 화면이 검게 변하거나 낮은 해상도로 바뀌어 다시 시작할 때까지 그대로일 수 있습니다. Windows가 드라이버를 보관하므로 다시 시작하면 카드가 돌아옵니다.\n\n먼저 작업을 저장하세요. 그래도 제거할까요?", uk: "«{}» — відеокарта. Екран може згаснути або перейти в низьку роздільну здатність і залишитися таким до перезавантаження. Драйвер залишається у Windows, тому після перезавантаження відеокарта повернеться.\n\nСпершу збережіть свою роботу. Усе одно видалити?", pl: "„{}” to karta graficzna. Ekran może zgasnąć lub przejść na niską rozdzielczość i pozostać taki do ponownego uruchomienia. Windows zachowuje sterownik, więc karta wróci po ponownym uruchomieniu.\n\nNajpierw zapisz swoją pracę. Usunąć mimo to?", d.name)) {
        return;
    }
    let mut reboot = 0;
    let ok = unsafe {
        match what {
            Driver::Update => DiShowUpdateDevice(h, SET.get(), &d.data, 0, &mut reboot),
            Driver::Rollback => DiRollbackDriver(SET.get(), &d.data, h, 0, &mut reboot),
            Driver::Uninstall => DiUninstallDevice(h, SET.get(), &d.data, 0, &mut reboot),
        }
    } != 0;
    if !ok {
        let code = std::io::Error::last_os_error();
        // the wizard reports "cancelled" when it is just closed
        if code.raw_os_error() != Some(ERROR_CANCELLED as i32) {
            info(h, &format!("{code}\n\n{}", t!("Нужны права администратора: меню «Действие».", "Administrator rights are needed: see the Action menu.", zh: "需要管理员权限：请使用“操作”菜单。", tw: "需要系統管理員權限：請見「動作」選單。", uk: "Потрібні права адміністратора: меню «Дія».", ar: "حقوق المسؤول مطلوبة: راجع قائمة الإجراء.", es: "Se necesitan derechos de administrador: consulte el menú Acción.", fr: "Il faut les droits d’administrateur : voir le menu Action.", de: "Administratorrechte sind erforderlich: siehe Menü „Aktion“.", tr: "Yönetici hakları gerekiyor: Eylem menüsüne bakın.", pl: "Wymagane są uprawnienia administratora: zobacz menu Akcja.")));
        }
        return;
    }
    if reboot != 0 {
        info(h, t!("Изменения вступят в силу после перезагрузки", "The change takes effect after a restart", ar: "يسري التغيير بعد إعادة التشغيل", zh: "更改将在重新启动后生效", tw: "變更將於重新啟動後生效", uk: "Зміни набудуть чинності після перезавантаження", es: "El cambio surte efecto tras reiniciar", fr: "Le changement prendra effet après un redémarrage", de: "Die Änderung wird nach einem Neustart wirksam", tr: "Değişiklik yeniden başlatınca geçerli olur", pl: "Zmiana zadziała po ponownym uruchomieniu"));
    }
    load();
}

pub(super) fn rescan() {
    let mut root = 0;
    unsafe {
        if CM_Locate_DevNodeW(&mut root, null(), 0) == 0 {
            CM_Reenumerate_DevNode(root, CM_REENUMERATE_SYNCHRONOUS);
        }
    }
    load();
}

#[cfg(test)]
mod tests {
    use super::{Guard, removal};

    #[test]
    fn a_graphics_card_goes_after_a_warning_the_rest_of_the_system_stays() {
        assert_eq!(removal("Display", false), Guard::Warn);
        for class in ["USB", "System", "DiskDrive", "Keyboard", "Mouse", "HIDClass", "Processor"] {
            assert_eq!(removal(class, false), Guard::Refuse, "{class}");
            assert_eq!(removal(class, true), Guard::Free, "{class}");
        }
        assert_eq!(removal("Display", true), Guard::Free);
        assert_eq!(removal("Bluetooth", false), Guard::Free);
    }
}
