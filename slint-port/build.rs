fn main() {
    slint_build::compile_with_config(
        "ui/main.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent-dark".into())
            .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles),
    )
    .expect("Failed to compile ImageXar software UI");
    println!("cargo:rerun-if-changed=../assets/xar.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("../assets/xar.ico");
        resource.set("ProductName", "ImageXar - Slint development");
        resource.set("FileDescription", "ImageXar software renderer candidate");
        resource.set("CompanyName", "RendoXar");
        resource.compile().expect("Failed to embed Windows resources");
    }
}
