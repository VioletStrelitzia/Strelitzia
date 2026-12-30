//! A real, disposable directory tree for the native first-frame benchmark.
use std::{
    fs::{self, File},
    process::Command,
};
fn main() -> anyhow::Result<()> {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .canonicalize()?;
    let temp = tempfile::Builder::new()
        .prefix("million-")
        .tempdir_in(target)?;
    for n in 0..30 {
        fs::create_dir(temp.path().join(format!("group-{n:02}")))?;
    }
    for n in 0..1000 {
        let path = temp
            .path()
            .join(format!("group-{:02}/module-{n:04}", n % 30));
        fs::create_dir(&path)?;
        for i in 0..1000 {
            File::create_new(path.join(format!("item-{i:04}.txt")))?;
        }
    }
    let now = std::time::Instant::now();
    let mut count = 0;
    violet_workspace::children(temp.path(), &Default::default(), |rows| count += rows.len())?;
    assert_eq!(count, 30);
    println!("Root directory, {count} entries in {:?}", now.elapsed());
    let status = Command::new("sh")
        .arg("tools/wayland")
        .env("VIOLET_MILLION", temp.path())
        .env("VIOLET_GL", "1")
        .status()?;
    anyhow::ensure!(status.success(), "Wayland test failed");
    Ok(())
}
