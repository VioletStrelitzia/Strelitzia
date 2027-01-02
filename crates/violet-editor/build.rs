fn main() {
    println!("cargo:rustc-check-cfg=cfg(violet_gray_images)");
    println!("cargo:rerun-if-env-changed=VIOLET_GRAY_IMAGES");
    if std::env::var("VIOLET_GRAY_IMAGES").as_deref() == Ok("1") {
        println!("cargo:rustc-cfg=violet_gray_images");
    }
    println!("cargo:rustc-check-cfg=cfg(violet_text_layers)");
    println!("cargo:rerun-if-env-changed=VIOLET_TEXT_LAYERS");
    // Set by the pinned GPUI override. Stock gpui builds stay independent.
    if std::env::var("VIOLET_TEXT_LAYERS").as_deref() == Ok("1") {
        println!("cargo:rustc-cfg=violet_text_layers");
    }
}
