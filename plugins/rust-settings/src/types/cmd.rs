//! Row command actions (`Cmd`) dispatched by rust-settings.

use crate::{ext, live, wifi, wu};

#[derive(Clone)]
pub(crate) enum Cmd {
    Vpn(ext::Vpn),
    CleanTemp,
    EmptyBin,
    WinRustUpdate, // check for a newer WinRust without admin rights
    WinRustApply(String), // apply a detected WinRust update in-place inside Settings (asks UAC)
    WinRustRestart(&'static str), // restart one stale updated component in-place
    WinRustRestartAll, // restart all stale updated components in-place
    WinRustDevRetry, // retry local plugin refresh without downloading
    WinRustDevDownload, // interactive unelevated GCM download + verification
    WinRustDevOpenUrl(String), // open allowlisted GitHub commit or Git download URL
    WinRustDevOpenFolder(String), // open verified dev download directory
    WinRustDevInstallSigned(String, u64), // install verified signed rolling dev build
    WinRustDevInstallUnsigned, // explicit per-build confirmed install of downloaded unsigned artifact
    WinRustDevReturnStable, // switch back to Stable from Developer section
    /// The uninstall command and the program's icon (file, index).
    Uninstall(String, Option<(String, i32)>),
    /// A Store app's package family and its icon.
    RemoveStoreApp(String, Option<(String, i32)>),
    BtPair(String),
    BtDevice(String), // a paired device: click connects or disconnects, right click offers both and to remove it
    BtRemove(String), // its trash button: removes after a second click
    BtScan,
    BtStop,
    Portal,
    DisconnectWifi(wifi::Net), // drops the active WLAN connection of the network's adapter
    AppsSort,
    BtFiles(&'static str), // fsquirt.exe -send / -receive
    Check,
    Install(wu::Which),
    PickUpdate(String),
    PickAllUpdates, // every optional update
    Wallpaper, LockWallpaper, LockFromDesktop,
    /// Opens a site with free wallpapers in the browser.
    WallpaperSite(&'static str),
    OpenShortcuts(Option<&'static str>),
    /// A live wallpaper (a video of the user's own, or one of Wallpaper Engine's): a click plays it.
    Video(live::Video),
    LiveOff,
    /// Wallpaper Engine's own window.
    Engine, MoreWalls, // MoreWalls: every wallpaper, or only the first ones again
    /// Asks for a video of the user's own and plays it.
    AddVideo,
    /// Removes one of the user's own videos after a second click on its trash button.
    RemoveVideo(String),
    ResetColors,
    OpenPage(usize),
    BarAction(u8),
    CtxMenuAction(u8),
    UiFont,
    ResetUiFont,
    /// Opens Windows Settings > Default apps on the page of this registered app; `true`: it is already the default.
    DefaultApps(String, bool),
    /// Defender's command line tool with these arguments.
    Defender(&'static [&'static str]),
    /// Opens a Windows Security (`windowsdefender://`) page directly.
    DefenderUri(&'static str), ThemesPage, // Themes: Windows Settings' Themes page
    /// Asks for a folder and scans it.
    ScanFolder,
    /// Takes this file out of quarantine.
    Restore(String),
    /// Toggles a Defender setting (or opens Windows Security when Tamper Protection locks it).
    SecToggle(&'static str),
    /// Asks for a folder and adds it as a Defender exclusion.
    AddExclusion,
    /// Removes a Defender path exclusion after a second click.
    RemoveExclusion(String),
    Reveal(String),
    /// Opens a Windows Control Panel applet (e.g. `mmsys.cpl`) via `winrust_common::launch::program`.
    ControlApplet(&'static str),
    /// Opens Windows' own Settings at `uri`, bypassing the `rust-settings` redirect.
    NativeSettings(&'static str),
    /// Opens the Windows Network Connection Status (when `up`) or Properties dialog for an adapter GUID.
    AdapterStatus(String, bool),
    /// Copies only the visible Windows edition, version and build from About.
    CopyWindowsInfo(String),
    /// Copies only the displayed processor and memory from About.
    CopyHardwareInfo(String),
}
