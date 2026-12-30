//! topbar: macOS dock welcome page, user avatar, and update-aware power helpers.

use super::*;

/// The bar's corner radius for a bar `h` px tall (the roundness setting: nearly square .. capsule).
pub(crate) fn radius(h: i32) -> i32 {
    if !crate::mac_dock() {
        return 0;
    }
    let k = i18n::style::glass_cfg().round as f32 / 100.0;
    ((h as f32 / 2.0) * (0.12 + 0.88 * k)) as i32
}

/// A 32-bit top-down DIB section (a glass window's back buffer), and its pixels.
pub(crate) unsafe fn dib(wdc: HDC, w: i32, h: i32) -> (HBITMAP, *mut u32) {
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w.max(1), biHeight: -h.max(1), biPlanes: 1, biBitCount: 32, biCompression: 0, ..zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(wdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    (bmp, bits as *mut u32)
}

/// A first install: opens the welcome page of Oxid's settings, once. The mark is written before the page opens, so a
/// bar that starts again in the meantime does not open a second one. The page runs as the user, not as the
/// administrator the bar is: the settings it writes have to stay the user's own files.
pub(crate) unsafe fn welcome() {
    if !crate::mac() || !i18n::style::welcome_due() {
        return;
    }
    let Some(app) = std::env::current_exe().ok().map(|p| p.with_file_name("oxid-settings.exe")).filter(|p| p.exists()) else { return };
    i18n::style::welcome_seen();
    if first_look(&crate::options::appdata_file("")) {
        PostMessageW(BAR.load(Relaxed) as HWND, RELOAD_OPTS_MSG.get(), 0, 0);
    }
    i18n::launch::executable_args(&app, &["--welcome"]);
}

/// What Oxid starts with next to `GLASS_DEFAULT`: the top bar with the network speed in it, more room around the icons,
/// windows that stop above the dock, Start as a grid. Files and not defaults in the code: `set_opt` deletes the file of a
/// switch that is turned off, so "no file" has to stay "off". A file that is there is the user's choice and is kept.
const FIRST_LOOK: [(Opt, u32); 5] = [(Opt::MenuBar, 1), (Opt::BarSpeed, 1), (Opt::Spacing, 2), (Opt::DockSpace, 1), (Opt::StartGrid, 1)];

/// Writes `FIRST_LOOK` into `dir`; true when something was written.
fn first_look(dir: &std::path::Path) -> bool {
    FIRST_LOOK.iter().fold(false, |any, &(o, v)| {
        let f = dir.join(OPTS[o as usize].1);
        any | (!f.exists() && winrust_common::user_fs::write(f, v.to_string()).is_ok())
    })
}

#[test]
fn the_first_look_keeps_what_the_user_chose() {
    let dir = std::env::temp_dir().join(format!("winrust-first-look-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("topbar-spacing.txt"), "4").unwrap();
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    assert!(first_look(&dir));
    assert_eq!((read("topbar-spacing.txt"), read("topbar-menu-bar.txt"), read("topbar-start-grid.txt")), ("4".into(), "1".into(), "1".into()));
    assert!(!first_look(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The name of the account the bar runs as, as Windows shows it ("Ada Lovelace"); a local account has only its user
/// name. Asked once.
pub(crate) fn user_name() -> String {
    #[link(name = "secur32")]
    unsafe extern "system" {
        fn GetUserNameExW(format: i32, name: *mut u16, len: *mut u32) -> u8;
    }
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let mut b = [0u16; 256];
        let mut n = b.len() as u32;
        let full = if unsafe { GetUserNameExW(3 /* NameDisplay */, b.as_mut_ptr(), &mut n) } != 0 { String::from_utf16_lossy(&b[..(n as usize).min(b.len())]).trim().to_string() } else { String::new() };
        if full.is_empty() { std::env::var("USERNAME").unwrap_or_default() } else { full }
    })
    .clone()
}

/// The picture of that account, or null when it has none: Windows keeps the sizes it made of it listed under
/// HKLM\...\AccountPicture\Users\<the account's SID>. Loaded once.
unsafe fn account_picture() -> *mut GpImage {
    use windows_sys::Win32::{
        Graphics::GdiPlus::GdipLoadImageFromFile,
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::{Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW}, Threading::{GetCurrentProcess, OpenProcessToken}},
    };
    thread_local! { static PICTURE: Cell<Option<isize>> = const { Cell::new(None) }; }
    if let Some(p) = PICTURE.get() {
        return p as *mut GpImage;
    }
    let mut img: *mut GpImage = null_mut();
    let mut tok = null_mut();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) != 0 {
        let mut buf = [0u64; 64];
        let mut need = 0;
        let mut sid = null_mut();
        if GetTokenInformation(tok, TokenUser, buf.as_mut_ptr() as _, size_of_val(&buf) as u32, &mut need) != 0 && ConvertSidToStringSidW((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid, &mut sid) != 0 {
            let len = (0..).take_while(|&i| *sid.add(i) != 0).count();
            let key = wide(&format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{}", String::from_utf16_lossy(std::slice::from_raw_parts(sid, len))));
            windows_sys::Win32::Foundation::LocalFree(sid as _);
            // 96 px is enough for the small round picture at any scale; the others in case that one is missing
            for size in ["Image96", "Image192", "Image64", "Image48"] {
                let mut path = [0u16; 520];
                let mut n = (path.len() * 2) as u32;
                if RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), wide(size).as_ptr(), RRF_RT_REG_SZ, null_mut(), path.as_mut_ptr().cast(), &mut n) == 0 && GdipLoadImageFromFile(path.as_ptr(), &mut img) == 0 && !img.is_null() {
                    break;
                }
                img = null_mut();
            }
        }
        CloseHandle(tok);
    }
    PICTURE.set(Some(img as isize));
    img
}

/// The account's picture as a disc `s` px across at (x, y). false = the account has none (nothing is drawn).
pub(crate) unsafe fn draw_avatar(dc: HDC, x: f32, y: f32, s: f32) -> bool {
    use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateTexture, GdipDeleteBrush, GdipFillEllipse, GdipGetImageHeight, GdipGetImageWidth, GdipScaleTextureTransform, GdipTranslateTextureTransform, GpBrush, GpTexture, MatrixOrderAppend, WrapModeClamp};
    let img = account_picture();
    let g = if img.is_null() { null_mut() } else { canvas(dc) };
    if g.is_null() {
        return false;
    }
    let (mut iw, mut ih) = (0u32, 0u32);
    GdipGetImageWidth(img, &mut iw);
    GdipGetImageHeight(img, &mut ih);
    let mut brush: *mut GpTexture = null_mut();
    let ok = iw > 0 && ih > 0 && GdipCreateTexture(img, WrapModeClamp, &mut brush) == 0 && !brush.is_null();
    if ok {
        // the picture fills the disc: scaled by its shorter side and centred, then moved to where the disc is
        let k = s / iw.min(ih) as f32;
        GdipScaleTextureTransform(brush, k, k, MatrixOrderAppend);
        GdipTranslateTextureTransform(brush, x - (iw as f32 * k - s) / 2.0, y - (ih as f32 * k - s) / 2.0, MatrixOrderAppend);
        GdipFillEllipse(g, brush as *mut GpBrush, x, y, s, s);
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
    ok
}

/// Windows has an update waiting for a restart (Settings, Windows Update: "Restart required"): it leaves this key
/// until the restart is done. Asked of the registry every ten seconds at most.
pub(crate) fn update_waits() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, RegCloseKey, RegOpenKeyExW};
    thread_local! { static LAST: Cell<(u64, bool)> = const { Cell::new((0, false)) }; }
    let now = unsafe { now_ms() }.max(1);
    let (at, was) = LAST.get();
    if at != 0 && now.saturating_sub(at) < 10_000 {
        return was;
    }
    let mut key = null_mut();
    let waits = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired").as_ptr(), 0, KEY_QUERY_VALUE, &mut key) } == 0;
    if waits {
        unsafe { RegCloseKey(key) };
    }
    LAST.set((now, waits));
    waits
}

/// Restarts (or shuts down) letting Windows finish its update on the way, as its own "Update and restart" and
/// "Update and shut down" do; a plain restart leaves the update waiting. false = Windows refused, nothing happens.
pub(crate) unsafe fn power_with_update(restart: bool) -> bool {
    use windows_sys::Win32::{
        Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY},
        System::{
            Shutdown::{InitiateShutdownW, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OPERATINGSYSTEM, SHTDN_REASON_MINOR_UPGRADE, SHUTDOWN_HYBRID, SHUTDOWN_INSTALL_UPDATES, SHUTDOWN_POWEROFF, SHUTDOWN_RESTART},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };
    // the right to shut down is in every user's token, switched off until asked for
    let mut tok = null_mut();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut tok) != 0 {
        let mut tp: TOKEN_PRIVILEGES = zeroed();
        tp.PrivilegeCount = 1;
        tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(null(), wide("SeShutdownPrivilege").as_ptr(), &mut tp.Privileges[0].Luid) != 0 {
            AdjustTokenPrivileges(tok, 0, &tp, 0, null_mut(), null_mut());
        }
        CloseHandle(tok);
    }
    let how = if restart { SHUTDOWN_RESTART } else { SHUTDOWN_POWEROFF | if winrust_common::power::fast_startup() { SHUTDOWN_HYBRID } else { 0 } };
    // nobody is logged off by force: with someone else signed in Windows refuses, and the plain restart is used
    InitiateShutdownW(null_mut(), null_mut(), 0, how | SHUTDOWN_INSTALL_UPDATES, SHTDN_REASON_MAJOR_OPERATINGSYSTEM | SHTDN_REASON_MINOR_UPGRADE | SHTDN_REASON_FLAG_PLANNED) == 0
}
