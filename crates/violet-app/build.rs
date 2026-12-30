fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=VIOLET_MODULES");
    if std::env::var_os("CARGO_FEATURE_FULL").is_none()
        && let Some(path) = std::env::var_os("VIOLET_MODULES")
    {
        for name in ["trajectory", "ssh"] {
            let file = std::path::Path::new(&path).join(format!("{name}.vmod"));
            println!("cargo:rerun-if-changed={}", file.display());
            let bytes = std::fs::read(file).expect("Build the matching offline modules first");
            let hash = blake3::hash(&bytes);
            println!(
                "cargo:rustc-env=VIOLET_{}_HASH={hash}",
                name.to_ascii_uppercase()
            );
        }
    }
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
