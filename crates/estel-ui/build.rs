//! Puts the program's icon into the Windows program.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources/estel.rc");
    println!("cargo:rerun-if-changed=resources/estel.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("resources/estel.rc", ["estel"], embed_resource::NONE)
            .manifest_optional()
            .expect("the icon resource compiles");
    }
}
