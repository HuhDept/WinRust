fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=oxid.ico");
    println!("cargo:rerun-if-changed=../../winrust_version.h");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().unwrap();
}
