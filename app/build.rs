//! Gives the Windows program its icon and description. `packaging/pack.sh` makes the file.
fn main() {
    println!("cargo:rerun-if-env-changed=RESPOOL_RES");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Ok(f) = std::env::var("RESPOOL_RES")
    {
        println!("cargo:rerun-if-changed={f}");
        println!("cargo:rustc-link-arg-bins={f}");
    }
}
