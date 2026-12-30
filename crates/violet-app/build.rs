fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo:rerun-if-changed=windows.rc");
    println!("cargo:rerun-if-changed=../../assets/violet.ico");
    let version = [
        concat!("VIOLET_MAJOR=", env!("CARGO_PKG_VERSION_MAJOR")),
        concat!("VIOLET_MINOR=", env!("CARGO_PKG_VERSION_MINOR")),
        concat!("VIOLET_PATCH=", env!("CARGO_PKG_VERSION_PATCH")),
    ];
    embed_resource::compile(
        "windows.rc",
        embed_resource::ParamsMacrosAndIncludeDirs(version, ["../../assets"]),
    )
    .manifest_required()
    .expect("failed to embed Violet's Windows resources");
}
