//! A small smoke test for Poppler output and the editor's real pixel conversion.
//! This time excludes page-count discovery, UI scheduling, upload and display.
#![cfg(target_os = "linux")]
use violet_reader::pixels;

#[test]
#[ignore = "one local Poppler page, via sh tools/quick-pdf"]
fn one_page() -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    use std::time::Instant;
    let file = std::fs::canonicalize(std::env::var_os("VIOLET_SAMPLE_PDF").unwrap())?;
    assert!(file.is_file());
    let number = std::env::var("VIOLET_SAMPLE_PAGE")
        .unwrap()
        .parse::<u32>()
        .expect("invalid page number");
    assert!(number > 0, "pages start at one");
    let page = number.to_string();
    let start = Instant::now();
    let mut child = Command::new("timeout")
        .args([
            "-k",
            "1",
            "8",
            "prlimit",
            "--cpu=6",
            "--as=2147483648",
            "--fsize=134217728",
            "--",
            "pdftoppm",
            "-q",
            "-f",
            &page,
            "-l",
            &page,
            "-singlefile",
            "-scale-to",
            "1200",
        ])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let frame = pixels::decode(child.stdout.take().unwrap(), None, true);
    assert!(child.wait()?.success(), "pdftoppm failed");
    let frame = frame?;
    let elapsed = start.elapsed();
    let retained = frame.pixels.bytes();
    let bytes = frame.pixels.into_bgra();
    assert_eq!(
        bytes.len(),
        4 * frame.width as usize * frame.height as usize
    );
    assert!(bytes.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    eprintln!(
        "Page {number}, {} × {}. Cache {retained} bytes. Raster and conversion {elapsed:.2?}",
        frame.width, frame.height
    );
    Ok(())
}
