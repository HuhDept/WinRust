fn main() {
    // wlanapi.dll only on first use: Windows Server without the Wireless LAN Service has none, and a missing import
    // would stop the exe before main (#390). Every Wlan* call asks winrust_common::wlan_api() first.
    // /DELAYLOAD is an MSVC linker option; GNU builds (cross-checks) link it normally.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:wlanapi.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
}
