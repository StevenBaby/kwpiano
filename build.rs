//! Embed the application icon (and version metadata from Cargo.toml) into the exe resource table.

fn main() {
    println!("cargo:rerun-if-changed=assets/favicon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/favicon.ico");
        res.set("ProductName", "kwpiano");
        res.set("FileDescription", "kwpiano");
        res.compile().expect("failed to embed Windows resources");
        // Export the hybrid-GPU preference markers (see main.rs).
        println!("cargo:rustc-link-arg-bins=/EXPORT:NvOptimusEnablement,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:AmdPowerXpressRequestHighPerformance,DATA");
    }
}
