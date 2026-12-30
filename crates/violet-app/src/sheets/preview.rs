//! The native schema view never starts an interpreter. A separately
//! confirmed preview uses a fixed script, an absolute tool, isolated imports,
//! a private working directory, bounded output, cancellation and a timeout.
use super::*;
use anyhow::{Context as _, Result, ensure};
use std::process::Command;

pub(super) type Output = (Arc<Sheet>, Option<Vec<String>>);

#[derive(Deserialize)]
struct Header {
    names: Vec<String>,
    rows: u64,
    columns: u64,
    header: bool,
    partial: bool,
}

pub(super) fn load(path: &Path, book: &Workbook, index: usize, stop: &Cancel) -> Result<Output> {
    let exe = if cfg!(windows) {
        ["python", "python3"]
    } else {
        ["python3", "python"]
    };
    let exe = exe
        .iter()
        .find_map(|s| ws::utility::executable(s).ok())
        .context("Install Python 3 and add it to PATH")?;
    ensure!(
        path.is_absolute()
            && !ws::remote(path)
            && path.symlink_metadata()?.is_file()
            && path.metadata()?.len() == book.len,
        "File changed. Reopen it to refresh the preview."
    );
    let mut cmd = Command::new(exe);
    #[cfg(target_os = "linux")]
    graphics::restore(&mut cmd);
    cmd.args([
        "-I",
        "-B",
        "-X",
        "utf8",
        "-c",
        include_str!("preview.py"),
        book.format,
    ])
    .arg(path)
    .arg((index - 1).to_string())
    .env("OPENBLAS_NUM_THREADS", "1")
    .env("OMP_NUM_THREADS", "1")
    .env("MKL_NUM_THREADS", "1")
    .env("NUMEXPR_NUM_THREADS", "1");
    let bytes = ws::utility::run_tool(cmd, None, 3 << 20, stop)?;
    let raw = std::str::from_utf8(&bytes)?;
    ensure!(
        raw.trim() != "missing",
        if book.format == "XLS" {
            "Install xlrd in your Python 3 environment"
        } else {
            "Install PyArrow 21+ in your Python 3 environment"
        }
    );
    let (meta, csv) = raw.split_once('\n').context("Data preview failed")?;
    ensure!(meta.len() <= 256 << 10, "Data preview failed");
    let h: Header = serde_json::from_str(meta).context("Data preview failed")?;
    ensure!(
        (1..=2048).contains(&h.names.len()) && index <= h.names.len(),
        "Data preview failed"
    );
    let mut names = vec![book.names[0].clone()];
    names.extend(h.names);
    let dim = format!("{} × {}", h.rows, h.columns);
    let sheet = Sheet::preview(csv, h.header, h.partial, dim, &|| stop.stopped())?;
    Ok((Arc::new(sheet), Some(names)))
}
