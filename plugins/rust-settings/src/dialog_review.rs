//! Interactive visual regression fixture. Never dispatch the returned action.
use super::*;
use winrust_common::dev_updates as dev;
use windows_sys::Win32::Graphics::GdiPlus::*;

#[test]
#[ignore = "opens one real dialog, never writes a preference or starts an operation"]
fn review_modal() {
    let _ = winrust_common::dpi::per_monitor_aware_v2();
    let name = std::env::var("WINRUST_REVIEW_DIALOG").unwrap_or_else(|_| "color".to_string());
    unsafe {
        let mut token = 0;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        GdiplusStartup(&mut token,&input,null_mut());
        let h = null_mut();
        match name.as_str() {
            "color" => { println!("Color result {:?}",sys::pick_color(h,rgb(64,136,214))); }
            "font" => { font_picker::choose(h,"Google Sans"); }
            "uninstall" => { confirm::uninstall(h,"Example Application"); }
            "cleanup" => { confirm::cleanup(h,"Disk cleanup","Permanently delete the items in the Recycle Bin?"); }
            "saved" => { confirm::saved_network(h,"“Office” is already saved."); }
            "pair" => { confirm::pin_matches("Does the device show the same PIN?\n\n123456"); }
            "license" => { confirm::license("Windows Update","Accept the license terms and install?", &"Sample terms for this update.\r\n".repeat(100)); }
            "notice" => confirm::notice("WinRust","The command was canceled or could not start."),
            "dev" => { confirm::show_spec(h,&dev::enable_dev_spec()); }
            "restore" => { confirm::show_spec(h,&dev::stable_restore_spec("v1.0.0")); }
            "signin" => { confirm::show_spec(h,&dev::gcm_signin_spec()); }
            "missing" | "git" => { confirm::show_spec(h,&dev::gcm_missing_spec(name=="git")); }
            _ => panic!("Unknown review dialog"),
        }
        if token != 0 { GdiplusShutdown(token); }
    }
}
