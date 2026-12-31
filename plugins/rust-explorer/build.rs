fn main() {
    build_explorer_compat();
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
}

fn build_explorer_compat() {
    let source = "src/desktop/explorer_compat/idle.rs";
    println!("cargo:rerun-if-changed={source}");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("explorer-compat.exe");
    let status = std::process::Command::new(std::env::var_os("RUSTC").unwrap())
        .args([source, "--edition=2024", "--crate-name=winrust_explorer_compat", "--crate-type=bin", "--target"])
        .arg(std::env::var("TARGET").unwrap())
        .args(["-C", "opt-level=z", "-C", "panic=abort", "-C", "target-feature=+crt-static", "-C", "strip=symbols", "-o"])
        .arg(output).status().expect("compile the idle Explorer compatibility helper");
    assert!(status.success(), "could not compile the idle Explorer compatibility helper");
}
