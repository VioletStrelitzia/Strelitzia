//! A compressed transcript opens as a text snapshot. It can only be saved
//! under a new uncompressed name. No extraction directory or helper daemon.
use super::{File, Loaded, Path, PathBuf, Read, Result, Rope, Seek, TRACE_LIMIT, UTF8_BOM, ensure};
use anyhow::Context;
use std::io::BufReader;
#[cfg(unix)]
use std::process::{Command, Stdio};

#[cfg(unix)]
const ZSTD: &str = "/usr/bin/zstd";

/// Return only the suggested output name, never a path supplied by the archive.
pub fn archive_name(path: &Path) -> Option<&Path> {
    let ext = path.extension()?.to_str()?;
    if !ext.eq_ignore_ascii_case("zst") && !ext.eq_ignore_ascii_case("zstd") {
        return None;
    }
    let unpacked = Path::new(path.file_stem()?);
    let inner = unpacked.extension()?.to_str()?;
    (inner.eq_ignore_ascii_case("jsonl") || inner.eq_ignore_ascii_case("ndjson"))
        .then_some(unpacked)
}

#[cfg(windows)]
fn read_archive(file: File, limit: u64) -> Result<Rope> {
    let mut stream = zstd::stream::read::Decoder::new(file)?;
    stream.window_log_max(26)?;
    Ok(Rope::from_reader(BufReader::with_capacity(
        super::IO_BUFFER,
        stream.take(limit + 1),
    ))?)
}

#[cfg(unix)]
fn read_archive(file: File, limit: u64) -> Result<Rope> {
    // The executable is fixed. Neither PATH nor an attacker-controlled file
    // name is an input to the decoder. Limit the history window and output.
    let mut child = Command::new(ZSTD)
        .env_clear()
        .args(["-qdc", "--memory=64MB"])
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot open compressed JSONL without /usr/bin/zstd")?;
    let stream = child.stdout.take().expect("piped output");
    let result = Rope::from_reader(BufReader::with_capacity(
        super::IO_BUFFER,
        stream.take(limit + 1),
    ));
    if !result.as_ref().is_ok_and(|t| t.len_bytes() as u64 <= limit) {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let text = result.context("Expected a UTF-8 transcript")?;
    ensure!(
        status.success() || text.len_bytes() as u64 > limit,
        "Invalid or unsupported Zstandard transcript"
    );
    Ok(text)
}

fn decompress(file: File, limit: u64) -> Result<Rope> {
    let text = read_archive(file, limit).context("Could not decode Zstandard transcript")?;
    ensure!(
        text.len_bytes() as u64 <= limit,
        "Decompressed transcript too large"
    );
    ensure!(
        !text
            .chunks()
            .any(|s| memchr::memchr(0, s.as_bytes()).is_some()),
        "Expected a text transcript"
    );
    Ok(text)
}

pub(super) fn load(path: PathBuf, mut file: File, size: u64) -> Result<Loaded> {
    ensure!(size <= TRACE_LIMIT, "Compressed transcript too large");
    let hash = super::digest(&mut file)?;
    file.rewind()?;
    let mut rope = decompress(file, TRACE_LIMIT)?;
    let len = rope.len_bytes() as u64;
    let bom = rope
        .chunks()
        .next()
        .is_some_and(|s| s.as_bytes().starts_with(UTF8_BOM));
    if bom {
        rope.remove(0..1);
    }
    Ok(Loaded {
        path,
        rope,
        hash,
        readonly: false,
        paged: false,
        offset: 0,
        len,
        bom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_nested_json_lines_filenames_are_imported() {
        assert_eq!(
            archive_name(Path::new("/a/b.v4.jsonl.zstd")),
            Some(Path::new("b.v4.jsonl"))
        );
        assert!(archive_name(Path::new("a.NDJSON.ZST")).is_some());
        for name in ["a.zst", "x.jsonl.zst.bak", "foo.tar.zstd", "x.json.gz"] {
            assert!(archive_name(Path::new(name)).is_none());
        }
    }

    #[test]
    #[cfg_attr(unix, ignore = "requires /usr/bin/zstd")]
    fn archives_are_bounded_and_save_as_only() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("session.jsonl.zst");
        let record = "\u{feff}{\"role\":\"user\",\"content\":\"测试\"}\r\n";
        // A single uncompressed block in a Zstandard frame.
        let mut data = vec![0x28, 0xb5, 0x2f, 0xfd, 0x20, record.len() as u8];
        data.extend_from_slice(&((record.len() as u32) << 3 | 1).to_le_bytes()[..3]);
        data.extend_from_slice(record.as_bytes());
        fs::write(&path, &data)?;
        let loaded = crate::load_document(&path, &|_, _| false)?;
        assert_eq!(loaded.rope, &record[3..]);
        assert!(loaded.bom && !loaded.paged && !loaded.readonly);
        assert_eq!(loaded.hash, crate::fingerprint(&path)?);
        assert!(crate::save(&path, &loaded.rope, true, Some(loaded.hash)).is_err());
        assert_eq!(fs::read(&path)?, data);
        assert!(decompress(File::open(&path)?, 8).is_err());
        let copy = d.path().join(archive_name(&path).unwrap());
        crate::save(&copy, &loaded.rope, true, None)?;
        assert_eq!(fs::read_to_string(copy)?, record);
        fs::write(&path, &data[..data.len() - 1])?;
        assert!(crate::load_document(&path, &|_, _| false).is_err());
        Ok(())
    }
}
