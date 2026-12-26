//! Embed the kwpiano icon and metadata into the 32-bit VST2 helper exe so the
//! plug-in editor window gets the same icon as the main application.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/favicon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../../assets/favicon.ico");
        res.set("ProductName", "kwpiano VST2 host");
        res.set("FileDescription", "kwpiano 32-bit VST2 host helper");
        res.compile().expect("failed to embed Windows resources");
    }
}
