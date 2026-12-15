fn main() {
    println!("cargo:rerun-if-changed=assets/xar.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("assets/xar.ico");
        resource.set("ProductName", "ImageXar");
        resource.set("FileDescription", "ImageXar - Local image conversion");
        resource.set("CompanyName", "RendoXar");
        resource
            .compile()
            .expect("Failed to embed ImageXar Windows resources");
    }
}
