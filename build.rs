// Gives the Windows program its icon and version details.
fn main() {
    println!("cargo:rerun-if-changed=assets/grampad.res");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={dir}/assets/grampad.res");
    }
}
