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

/// Independent of the window. Report counts only, never a local file name or a quotation.
#[test]
#[ignore = "compare a single pdftotext page, via sh tools/quick-pdf --text"]
fn word_gaps() -> anyhow::Result<()> {
    use anyhow::ensure;
    use std::collections::BTreeSet;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use violet_reader::text::{SearchText, pages};

    fn triples(text: &str) -> BTreeSet<String> {
        let mut chars = [' '; 3];
        let mut result = BTreeSet::new();
        for ch in text.chars() {
            chars = [chars[1], chars[2], ch];
            if chars.iter().all(|c| ('\u{3400}'..='\u{9fff}').contains(c)) {
                result.insert(chars.iter().collect());
            }
        }
        result
    }

    let file = std::fs::canonicalize(std::env::var_os("VIOLET_SAMPLE_PDF").unwrap())?;
    let n = std::env::var("VIOLET_SAMPLE_PAGE")?.parse::<u32>()?;
    ensure!(file.is_file() && n > 0);
    let page = n.to_string();
    let extract = |mode: &[&str]| -> anyhow::Result<String> {
        let mut child = Command::new("timeout")
            .args([
                "-k",
                "1",
                "8",
                "prlimit",
                "--cpu=6",
                "--as=2147483648",
                "--",
                "pdftotext",
                "-q",
                "-f",
                &page,
                "-l",
                &page,
            ])
            .args(mode)
            .arg(&file)
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut bytes = Vec::new();
        let cap = 8 << 20;
        let r = child
            .stdout
            .take()
            .unwrap()
            .take(cap + 1)
            .read_to_end(&mut bytes);
        let success = child.wait()?.success();
        ensure!(
            r? <= cap as usize && success,
            "Text extraction failed or exceeded limit"
        );
        Ok(String::from_utf8(bytes)?)
    };
    let plain = extract(&[])?;
    ensure!(
        plain.len() <= 256 << 10,
        "Page too large for the short text probe"
    );
    let layers = pages(&extract(&["-bbox"])?)?;
    ensure!(layers.len() == 1);
    let words = &layers[0];
    let old = words
        .iter()
        .map(|w| w.label.as_ref())
        .collect::<Vec<_>>()
        .join(" ");
    let reference = triples(&plain);
    let old_set = triples(&old);
    let mut index = SearchText::default();
    index.rebuild(words);
    let mut misses = 0;
    let mut recovered = 0;
    for needle in reference.difference(&old_set) {
        misses += 1;
        ensure!(misses <= 512, "Too many candidates for a short comparison");
        if let Some(range) = index.matches(needle).next() {
            ensure!(
                range.len() >= 2 && range.end <= words.len(),
                "Invalid word mapping"
            );
            recovered += 1;
        }
    }
    eprintln!(
        "Page {n} · {} word boxes · {} distinct Han triples · {misses} absent with spaces · {recovered} found with mapped boxes",
        words.len(),
        reference.len()
    );
    Ok(())
}
