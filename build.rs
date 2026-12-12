fn main() {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=ui/space.ico");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("ui/space.ico");
        resource.set("ProductName", "Space Cleaner");
        resource.set("FileDescription", "Space Cleaner");
        resource.compile().expect("Windows resource compiler");
    }
}
