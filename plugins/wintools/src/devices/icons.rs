//! The sign of a class of devices, from Segoe MDL2 Assets (`draw::ICONS`), which lacks some codes of Segoe Fluent Icons.

/// By Windows' own name of the class, which is the same in every language.
pub(super) fn glyph(class: &str) -> &'static str {
    match class.to_ascii_lowercase().as_str() {
        "bluetooth" => "\u{E702}",
        "audioendpoint" => "\u{E7F5}", // speakers
        "media" | "audioprocessingobject" => "\u{E767}", // volume
        "battery" => "\u{E83F}",
        "display" => "\u{E964}", // a board with contacts
        "monitor" => "\u{E7F4}",
        "camera" | "image" => "\u{E722}",
        "keyboard" => "\u{E765}",
        "mouse" => "\u{E962}",
        "xnacomposite" => "\u{E7FC}", // game controller
        "hidclass" => "\u{E961}", // input
        "net" | "nettrans" | "netservice" => "\u{E968}",
        "printer" | "printqueue" => "\u{E749}",
        "usb" | "usbdevice" | "ucm" | "ucmtcpciclient" => "\u{E88E}",
        "diskdrive" | "volume" | "volumesnapshot" | "hdc" | "scsiadapter" | "cdrom" | "wpd" => "\u{EDA2}",
        "processor" | "firmware" => "\u{E950}", // chip
        "computer" => "\u{E977}",
        "securitydevices" | "biometric" => "\u{E72E}", // lock
        "softwaredevice" | "softwarecomponent" | "extension" => "\u{EA86}", // puzzle
        "system" => "\u{E713}", // settings
        _ => "\u{E772}", // devices
    }
}

pub(super) const COMPUTER: &str = "\u{E977}";
