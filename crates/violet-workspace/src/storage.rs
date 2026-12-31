use crate::platform;
use anyhow::{Context, Result, ensure};
use std::{
    borrow::Cow,
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use violet_core::{Rope, RopeBuilder};
mod archive;
pub use archive::archive_name;
mod pipeline;
pub use pipeline::decoder_threads;
const IO_BUFFER: usize = 64 << 10;
pub(crate) const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";
pub const EDIT_LIMIT: u64 = 100 << 20;
/// Only a positively identified local trace can opt out of paging up to here.
pub const TRACE_LIMIT: u64 = 256 << 20;
pub const PAGE: u64 = 1 << 20;
pub type Digest = [u8; 32];
pub struct Loaded {
    pub path: PathBuf,
    pub rope: Rope,
    pub hash: Digest,
    pub readonly: bool,
    pub paged: bool,
    pub offset: u64,
    pub len: u64,
    pub bom: bool,
}

/// Validate whole input blocks with runtime CPU dispatch. Only malformed
/// input needs replacement characters. The callers also use ownership as
/// the lossless flag, so never allocate a copy for valid text.
pub(crate) fn decode_text(bytes: &[u8]) -> Cow<'_, str> {
    match simdutf8::basic::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => String::from_utf8_lossy(bytes),
    }
}

// At most three continuation bytes belong to a UTF-8 scalar. Bound the
// lookbehind even on malformed or binary input.
pub(super) fn utf8_boundary(bytes: &[u8], index: usize) -> usize {
    let mut boundary = index;
    while boundary > index.saturating_sub(3)
        && bytes.get(boundary).is_some_and(|byte| byte & 0xc0 == 0x80)
    {
        boundary -= 1;
    }
    boundary
}

pub fn load(path: &Path, offset: u64) -> Result<Loaded> {
    open(path, offset, None, &mut |_, _| {})
}

/// Only probe the first page when the file would normally be paged. Rewind
/// the same descriptor on a match so replacing a path cannot swap in a
/// different, unbounded file between detection and decoding.
pub fn load_document(path: &Path, trace: &dyn Fn(&Path, &Rope) -> bool) -> Result<Loaded> {
    open(path, 0, Some(trace), &mut |_, _| {})
}

type Probe<'a> = &'a dyn Fn(&Path, &Rope) -> bool;

/// Observe completed, append-only UTF-8 prefixes on the parallel, local
/// decoder path. The consumer must still validate the final source identity.
pub fn load_progress(
    path: &Path,
    trace: &dyn Fn(&Path, &Rope) -> bool,
    mut progress: impl FnMut(u64, &Rope),
) -> Result<Loaded> {
    open(path, 0, Some(trace), &mut progress)
}
fn open(
    path: &Path,
    offset: u64,
    trace: Option<Probe<'_>>,
    progress: &mut dyn FnMut(u64, &Rope),
) -> Result<Loaded> {
    let path = platform::canonicalize(path)?;
    ensure!(path.is_file(), "Not a regular file");
    let mut file = File::open(&path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "Not a regular file");
    let len = meta.len();
    let protected = meta.permissions().readonly();
    if trace.is_some() && archive_name(&path).is_some() {
        return archive::load(path, file, len);
    }
    if len > EDIT_LIMIT {
        file.seek(SeekFrom::Start(read_range(len, offset).start))?;
        let page = decode(path, len, offset, protected, &mut file)?;
        if len > TRACE_LIMIT || !trace.is_some_and(|probe| probe(&page.path, &page.rope)) {
            return Ok(page);
        }
        file.rewind()?;
        return whole(page.path, len, protected, file, progress);
    }
    whole(path, len, protected, file, progress)
}

fn whole(
    path: PathBuf,
    len: u64,
    protected: bool,
    mut file: File,
    progress: &mut dyn FnMut(u64, &Rope),
) -> Result<Loaded> {
    if let Some(result) = pipeline::load(&path, len, protected, &mut file, progress) {
        return result;
    }
    decode_range(path, len, None, protected, file)
}

pub(crate) fn read_range(len: u64, offset: u64) -> std::ops::Range<u64> {
    if len <= EDIT_LIMIT {
        return 0..len;
    }
    let offset = offset.min(len - 1);
    offset.saturating_sub(3)..offset.saturating_add(PAGE + 1).min(len)
}

pub(crate) fn decode(
    path: PathBuf,
    len: u64,
    offset: u64,
    protected: bool,
    file: impl Read,
) -> Result<Loaded> {
    decode_range(
        path,
        len,
        (len > EDIT_LIMIT).then_some(offset),
        protected,
        file,
    )
}

fn decode_range(
    path: PathBuf,
    len: u64,
    page: Option<u64>,
    protected: bool,
    file: impl Read,
) -> Result<Loaded> {
    let mut builder = RopeBuilder::new();
    let mut invalid = false;
    let mut result = read_blocks(
        path,
        len,
        page,
        protected,
        file,
        IO_BUFFER,
        |bytes, range| {
            let text = decode_text(&bytes[range]);
            invalid |= matches!(text, Cow::Owned(_));
            builder.append(&text);
            Ok(())
        },
    )?;
    result.readonly |= invalid;
    result.rope = builder.finish();
    Ok(result)
}

// Both the synchronous reader and local pipeline use the exact same page,
// fingerprint and UTF-8 boundary logic. The consumer may swap the buffer.
fn read_blocks(
    path: PathBuf,
    len: u64,
    page: Option<u64>,
    protected: bool,
    mut file: impl Read,
    capacity: usize,
    mut push: impl FnMut(&mut Vec<u8>, std::ops::Range<usize>) -> Result<()>,
) -> Result<Loaded> {
    let chunked = page.is_some();
    let offset = page.unwrap_or_default().min(len.saturating_sub(1));
    let range = if chunked {
        read_range(len, offset)
    } else {
        0..len
    };
    let (start, read_end) = (range.start, range.end);
    let end = if chunked {
        offset.saturating_add(PAGE).min(len)
    } else {
        len
    };
    let mut buffer = vec![0; capacity.min((read_end - start) as usize)];
    let mut hash = blake3::Hasher::new();
    let mut readonly = chunked || protected;
    let mut bom = false;
    let mut position = start;
    let mut carry = 0;
    while position < end {
        let filled = buffer.len().min((read_end - position) as usize);
        file.read_exact(&mut buffer[carry..filled])?;
        hash.update(&buffer[carry..filled]);
        let bytes = &buffer[..filled];
        let begin = if position == start {
            bom = offset == 0 && bytes.starts_with(UTF8_BOM);
            if bom {
                UTF8_BOM.len()
            } else {
                utf8_boundary(bytes, (offset - start) as usize)
            }
        } else {
            0
        };
        // One byte of lookahead makes both page and block boundaries exact.
        let last = position + filled as u64 == read_end;
        let limit = if last {
            (end - position) as usize
        } else {
            filled - 1
        };
        let split = utf8_boundary(bytes, limit);
        let take = begin..split.max(begin);
        readonly = readonly || memchr::memchr(0, &bytes[take.clone()]).is_some();
        let mut tail = [0u8; 4];
        carry = filled - split;
        if !last {
            tail[..carry].copy_from_slice(&bytes[split..filled]);
        }
        push(&mut buffer, take)?;
        if last {
            break;
        }
        buffer[..carry].copy_from_slice(&tail[..carry]);
        position += split as u64;
    }
    Ok(Loaded {
        path,
        rope: Rope::new(),
        hash: *hash.finalize().as_bytes(),
        readonly,
        paged: chunked,
        offset,
        len,
        bom,
    })
}
pub fn fingerprint(path: &Path) -> Result<Digest> {
    let mut f = File::open(path)?;
    ensure!(f.metadata()?.is_file(), "Expected regular file");
    digest(&mut f)
}

fn digest(f: &mut File) -> Result<Digest> {
    let mut h = blake3::Hasher::new();
    h.update_reader(f.take(TRACE_LIMIT + 1))?;
    Ok(*h.finalize().as_bytes())
}

// Hash the actual coalesced writes rather than dispatching the hasher once
// per small rope leaf. The digest still covers exactly the persisted bytes.
struct Hashed<'a>(&'a mut File, &'a mut blake3::Hasher);

impl Write for Hashed<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.0.write(bytes)?;
        self.1.update(&bytes[..written]);
        Ok(written)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

pub fn save(path: &Path, rope: &Rope, bom: bool, expected: Option<Digest>) -> Result<Digest> {
    ensure!(
        archive_name(path).is_none(),
        "Save a JSONL copy instead of overwriting an archive"
    );
    let parent = path.parent().context("No parent")?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    let mut hash = blake3::Hasher::new();
    {
        let mut writer = BufWriter::with_capacity(IO_BUFFER, Hashed(tmp.as_file_mut(), &mut hash));
        if bom {
            writer.write_all(UTF8_BOM)?;
        }
        rope.write_to(&mut writer)?;
        writer.flush()?;
    }
    if let Some(old) = expected {
        let meta = path.symlink_metadata()?;
        ensure!(
            meta.is_file() && !meta.permissions().readonly(),
            "File is linked or protected. Use Save As."
        );
        tmp.as_file().set_permissions(meta.permissions())?;
        tmp.as_file().sync_all()?;
        let mut original = File::open(path)?;
        ensure!(
            platform::info(&original, &meta)?.links == 1,
            "File is linked or protected. Use Save As."
        );
        ensure!(digest(&mut original)? == old, "File changed on disk");
        drop(original);
        platform::replace(tmp, path)?;
    } else {
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(path)?;
    }
    platform::sync_dir(parent)?;
    Ok(*hash.finalize().as_bytes())
}
pub fn journal_path(dir: &Path, path: &Path) -> PathBuf {
    dir.join(format!(
        "{}.draft",
        blake3::hash(path.as_os_str().as_encoded_bytes())
    ))
}
pub fn journal(dir: &Path, path: &Path, draft: Option<(&Rope, Digest)>) -> Result<()> {
    let dest = journal_path(dir, path);
    let Some((text, base)) = draft else {
        if let Err(e) = fs::remove_file(dest)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
        return Ok(());
    };
    platform::private_dir(dir)?;
    let mut f = NamedTempFile::new_in(dir)?;
    #[cfg(unix)]
    let name = path.as_os_str().as_encoded_bytes();
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    #[cfg(unix)]
    f.write_all(b"VIOLET01")?;
    #[cfg(windows)]
    f.write_all(b"VIOLETW1")?;
    f.write_all(&(name.len() as u32).to_le_bytes())?;
    f.write_all(name.as_ref())?;
    f.write_all(&base)?;
    let mut writer = BufWriter::with_capacity(IO_BUFFER, &mut f);
    text.write_to(&mut writer)?;
    writer.flush()?;
    drop(writer);
    f.as_file().sync_all()?;
    f.persist(dest)?;
    platform::sync_dir(dir)?;
    Ok(())
}
fn draft_name(f: &mut File) -> Result<Option<PathBuf>> {
    let mut header = [0; 8];
    f.read_exact(&mut header)?;
    if &header != b"VIOLET01" && &header != b"VIOLETW1" {
        f.rewind()?;
        return Ok(None);
    }
    let mut size = [0; 4];
    f.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    ensure!(size <= 65536, "Invalid recovery path");
    let mut name = vec![0; size];
    f.read_exact(&mut name)?;
    if &header == b"VIOLETW1" {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            ensure!(size.is_multiple_of(2), "Invalid recovery path");
            let units: Vec<_> = name
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect();
            return Ok(Some(std::ffi::OsString::from_wide(&units).into()));
        }
        #[cfg(not(windows))]
        anyhow::bail!("Windows recovery path on another platform");
    }
    Ok(Some(platform::os_name(name)?.into()))
}
pub fn drafts(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !e.file_type().ok()?.is_file() || p.extension()? != "draft" {
                return None;
            }
            let name = draft_name(&mut File::open(&p).ok()?).ok()??;
            if journal_path(dir, &name) == p {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}
/// Recovery is keyed on native path bytes. A Windows temp/user directory can
/// have a short name while the loaded document has the long canonical name.
/// Prefer the exact key (including legacy drafts) and only fall back on a miss.
pub fn restore(dir: &Path, path: &Path) -> Result<Option<(Rope, Digest)>> {
    let direct = restore_exact(dir, path)?;
    if direct.is_some() || !path.is_absolute() || crate::remote(path) {
        return Ok(direct);
    }
    if let Ok(full) = platform::canonicalize(path)
        && full.as_os_str() != path.as_os_str()
    {
        return restore_exact(dir, &full);
    }
    Ok(None)
}

/// A draft enumerated by drafts(), or a freshly loaded document, already
/// carries its filesystem identity. Do not issue an extra lookup on each open.
pub fn restore_exact(dir: &Path, path: &Path) -> Result<Option<(Rope, Digest)>> {
    let mut f = match File::open(journal_path(dir, path)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if let Some(name) = draft_name(&mut f)? {
        ensure!(name == path, "Recovery file mismatch")
    }
    let mut base = [0u8; 32];
    f.read_exact(&mut base)?;
    Ok(Some((
        Rope::from_reader(BufReader::with_capacity(IO_BUFFER, f))?,
        base,
    )))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_validation_preserves_text_and_lossless_status() {
        // Straddle the typical SIMD boundaries and exercise unaligned input,
        // including incomplete sequences, overlong forms and UTF-16 surrogates.
        for leading in 0..=65 {
            for suffix in [
                "中𠀀é\r\n".as_bytes(),
                b"\0",
                b"\x80",
                b"\xc0\xaf",
                b"\xe0\x80\x80",
                b"\xed\xa0\x80",
                b"\xf4\x90\x80\x80",
                b"\xf0\x9f\x8c",
            ] {
                let mut src = vec![b'a'; 128 + leading];
                src.extend_from_slice(suffix);
                for offset in [0, 1, 3, 17, 64, 112] {
                    let bytes = &src[offset..];
                    let text = decode_text(bytes);
                    assert_eq!(text, String::from_utf8_lossy(bytes));
                    assert_eq!(
                        matches!(text, Cow::Borrowed(_)),
                        std::str::from_utf8(bytes).is_ok()
                    );
                }
            }
        }
    }

    #[test]
    fn a_single_zero_or_invalid_byte_keeps_the_entire_file_readonly() -> Result<()> {
        let path = PathBuf::from("text");
        let mut data = vec![b'x'; IO_BUFFER * 3 + 7];
        data[..3].copy_from_slice(UTF8_BOM);
        for index in [3, IO_BUFFER - 1, IO_BUFFER, IO_BUFFER + 1, data.len() - 1] {
            for value in [0, 0x80, 0xff, b'x'] {
                data[index] = value;
                let f = decode(path.clone(), data.len() as u64, 0, false, &data[..])?;
                assert!(f.bom);
                assert_eq!(f.readonly, value != b'x');
                assert_eq!(f.hash, *blake3::hash(&data).as_bytes());
                assert_eq!(f.rope, String::from_utf8_lossy(&data[3..]));
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "writes a 101 MiB local transcript"]
    fn large_trace_rechecks_the_tail_and_honours_the_paging_ceiling() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.jsonl");
        let mut out = File::create(&path)?;
        out.write_all(UTF8_BOM)?;
        let row = b"{\"role\":\"user\",\"content\":\"ok\"}\r\n";
        let mut page = vec![b' '; PAGE as usize];
        page[..row.len()].copy_from_slice(row);
        for _ in 0..101 {
            out.write_all(&page)?;
        }
        drop(out);
        assert!(load(&path, 0)?.paged);
        assert!(load_document(&path, &|_, _| false)?.paged);
        let f = load_document(&path, &|_, head| head.len_bytes() <= PAGE as usize)?;
        assert!(!f.readonly && !f.paged && f.bom);
        assert_eq!(f.rope.len_bytes() as u64 + 3, f.len);
        assert_eq!(fingerprint(&path)?, f.hash);
        assert_eq!(save(&path, &f.rope, true, Some(f.hash))?, f.hash);
        let mut out = fs::OpenOptions::new().write(true).open(&path)?;
        out.seek(SeekFrom::End(-2))?;
        out.write_all(b"\r\n")?;
        assert!(save(&path, &Rope::from_str("replacement"), false, Some(f.hash)).is_err());
        assert_eq!(path.metadata()?.len(), f.len);
        out.set_len(TRACE_LIMIT + 1)?;
        assert!(load_document(&path, &|_, _| true)?.paged);
        Ok(())
    }
    #[test]
    fn unnamed_recovery_survives_restart() -> Result<()> {
        let d = tempfile::tempdir()?;
        let name = Path::new("\0violet-untitled-3");
        let text = Rope::from_str("草稿");
        journal(d.path(), name, Some((&text, [0; 32])))?;
        assert_eq!(drafts(d.path()), [name]);
        assert_eq!(restore(d.path(), name)?.unwrap().0, text);
        journal(d.path(), name, None)?;
        assert!(drafts(d.path()).is_empty());
        Ok(())
    }
    #[test]
    fn restore_accepts_a_native_alias_without_weakening_header_checks() -> Result<()> {
        let d = tempfile::tempdir()?;
        let canonical = platform::canonicalize(d.path())?;
        let file = canonical.join("work.md");
        fs::write(&file, "base")?;
        let alias = canonical.join(".").join("work.md");
        let saved = load(&file, 0)?;
        let text = Rope::from_str("草稿 🌱");
        journal(d.path(), &saved.path, Some((&text, saved.hash)))?;
        assert_ne!(
            journal_path(d.path(), &alias),
            journal_path(d.path(), &saved.path)
        );
        assert_eq!(restore(d.path(), &alias)?.unwrap().0, text);
        let unrelated = canonical.join("other.md");
        journal(d.path(), &unrelated, Some((&text, [1; 32])))?;
        fs::copy(
            journal_path(d.path(), &unrelated),
            journal_path(d.path(), &alias),
        )?;
        assert!(restore(d.path(), &alias).is_err());
        assert_eq!(fs::read(&file)?, b"base");
        Ok(())
    }

    #[test]
    fn safe_save_and_restore() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = d.path().join("f");
        fs::write(&p, "\u{feff}a\r\n")?;
        #[cfg(unix)]
        let f = {
            let link = d.path().join("shortcut");
            std::os::unix::fs::symlink(&p, &link)?;
            load(&link, 0)?
        };
        #[cfg(windows)]
        let f = load(&p, 0)?;
        assert!(f.bom);
        let text = Rope::from_str("改\r\n");
        journal(d.path(), &f.path, Some((&text, f.hash)))?;
        assert_eq!(restore(d.path(), &p)?.unwrap().0, text);
        let hash = save(&f.path, &text, f.bom, Some(f.hash))?;
        #[cfg(unix)]
        assert!(d.path().join("shortcut").is_symlink());
        assert_eq!(fs::read_to_string(&p)?, "\u{feff}改\r\n");
        fs::write(&p, "external")?;
        assert!(save(&f.path, &text, false, Some(hash)).is_err());
        assert!(save(&p, &text, false, None).is_err());
        assert_eq!(fs::read_to_string(&p)?, "external");
        fs::hard_link(&p, d.path().join("hard"))?;
        assert!(save(&p, &text, false, Some(fingerprint(&p)?)).is_err());
        Ok(())
    }
    #[test]
    #[cfg(windows)]
    fn windows_recovery_preserves_wide_paths_and_locked_originals() -> Result<()> {
        use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt};
        let d = tempfile::tempdir()?;
        let path = d.path().join("资料 🪻.md");
        fs::write(&path, b"original\r\n")?;
        let f = load(&path, 0)?;
        let text = Rope::from_str("换行\r\n");
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)?;
        assert!(save(&path, &text, false, Some(f.hash)).is_err());
        assert_eq!(fs::read(&path)?, b"original\r\n");
        drop(held);
        save(&path, &text, false, Some(f.hash))?;
        assert_eq!(fs::read_to_string(&path)?, "换行\r\n");
        let raw = d
            .path()
            .join(std::ffi::OsString::from_wide(&[0x41, 0xd822, 0x42]));
        journal(d.path(), &raw, Some((&text, f.hash)))?;
        assert_eq!(drafts(d.path()), std::slice::from_ref(&raw));
        assert_eq!(restore(d.path(), &raw)?.unwrap().0, text);
        Ok(())
    }
    #[test]
    fn paged_and_protected() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = d.path().join("data");
        let content = format!("{}𠮷\r\n尾", "x".repeat(IO_BUFFER - 2));
        fs::write(&p, &content)?;
        let loaded = load(&p, 0)?;
        assert!(!loaded.readonly);
        assert_eq!(loaded.rope, content);
        assert_eq!(loaded.hash, fingerprint(&p)?);
        for byte in [0, 255] {
            fs::write(&p, [byte])?;
            assert!(load(&p, 0)?.readonly);
        }
        let mut file = File::create(&p)?;
        file.set_len(2 << 30)?;
        file.seek(SeekFrom::Start(PAGE - 2))?;
        file.write_all("𠮷".as_bytes())?;
        assert_eq!(load(&p, 0)?.rope.len_bytes(), PAGE as usize - 2);
        assert_eq!(load(&p, PAGE)?.rope.char(0), '𠮷');
        let f = load(&p, PAGE * 20)?;
        assert!(f.readonly);
        assert_eq!(f.rope.len_bytes(), PAGE as usize);
        Ok(())
    }
}
