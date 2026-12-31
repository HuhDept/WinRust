fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // mfplat.dll only on first use: a Windows Server without all of the desktop has none, and a missing import stopped the
    // exe with a system error window while Settings was being installed (#5142). main() asks for it first.
    // /DELAYLOAD is an MSVC linker flag: the GNU toolchain has no delayimp, so there the DLL is an ordinary import.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:mfplat.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
}
