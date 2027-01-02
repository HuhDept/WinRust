fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=launcher.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=../../winrust_version.h");
    embed_resource::compile_for("app.rc", ["rs"], embed_resource::NONE).manifest_optional().unwrap();
    embed_resource::compile_for("launcher.rc", ["rs-launcher"], embed_resource::NONE).manifest_optional().unwrap();
}
