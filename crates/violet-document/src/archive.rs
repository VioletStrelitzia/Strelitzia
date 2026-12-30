//! Read only explicitly requested members, using positional reads on one
//! descriptor. No extraction, filesystem joins, archive recursion or helpers.
use anyhow::{Context, Result, bail, ensure};
use flate2::read::DeflateDecoder;
use rawzip::{CompressionMethod, FileReader, ZipArchive, ZipArchiveEntryWayfinder};
use std::{collections::HashMap, fs::File, io::Read, sync::Arc};

const MAX_FILES: usize = 32_768;
const MAX_NAMES: usize = 4 << 20;
const MAX_NAME: usize = 2048;

struct Member {
    name: Arc<str>,
    location: ZipArchiveEntryWayfinder,
    method: CompressionMethod,
    protected: bool,
}

pub struct Archive {
    zip: ZipArchive<FileReader>,
    items: Vec<Member>,
    by_name: HashMap<Arc<str>, usize>,
    pub id: [u8; 32],
}

impl Archive {
    pub fn open(file: File) -> Result<Self> {
        let mut scratch = vec![0; rawzip::RECOMMENDED_BUFFER_SIZE];
        let zip = ZipArchive::from_file(file, &mut scratch).context("Invalid book archive")?;
        ensure!(
            zip.entries_hint() <= MAX_FILES as u64,
            "Too many entries in book"
        );
        let mut hash = blake3::Hasher::new();
        let mut items = Vec::new();
        let mut by_name = HashMap::new();
        let mut records = zip.entries(&mut scratch);
        let mut count = 0;
        let mut names = 0;
        while let Some(record) = records.next_entry()? {
            count += 1;
            ensure!(count <= MAX_FILES, "Too many entries in book");
            if record.is_dir() {
                continue;
            }
            let raw = record.file_path();
            let name = std::str::from_utf8(raw.as_ref()).context("Invalid book path encoding")?;
            names += name.len();
            ensure!(
                name.len() <= MAX_NAME && names <= MAX_NAMES,
                "Book index too large"
            );
            ensure!(
                !name.contains(['\\', ':', '\0'])
                    && name.split('/').all(|p| !matches!(p, "" | "." | "..")),
                "Unsafe path in book"
            );
            let path = Arc::<str>::from(name);
            ensure!(
                by_name.insert(path.clone(), items.len()).is_none(),
                "Duplicate path in book"
            );
            // Stable across moves and compression levels. Fingerprint the index without
            // reading the cover and all other images on the opening path.
            hash.update(name.as_bytes()).update(&[0]);
            hash.update(&record.crc32().to_le_bytes());
            hash.update(&record.uncompressed_size_hint().to_le_bytes());
            items.push(Member {
                name: path,
                location: record.wayfinder(),
                method: record.compression_method(),
                protected: record.flags().is_encrypted() || record.flags().has_strong_encryption(),
            });
        }
        ensure!(
            count as u64 == zip.entries_hint(),
            "Incomplete book archive"
        );
        Ok(Self {
            zip,
            items,
            by_name,
            id: *hash.finalize().as_bytes(),
        })
    }

    pub fn storage_bytes(&self) -> usize {
        self.items.capacity() * size_of::<Member>()
            + self.by_name.capacity() * size_of::<(Arc<str>, usize)>()
            + self
                .items
                .iter()
                .map(|m| m.name.len() + 2 * size_of::<usize>())
                .sum::<usize>()
    }
    pub fn name(&self, index: usize) -> &str {
        &self.items[index].name
    }
    pub fn names(&self) -> impl Iterator<Item = (usize, &str)> {
        self.items
            .iter()
            .enumerate()
            .map(|(i, item)| (i, item.name.as_ref()))
    }
    pub fn index(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }
    pub fn length(&self, index: usize) -> u64 {
        self.items[index].location.uncompressed_size_hint()
    }

    pub fn read(&self, index: usize, limit: u64) -> Result<Vec<u8>> {
        self.stream(index, limit, |input, len| {
            let mut data = Vec::with_capacity(len.min(128 << 10) as usize);
            input.read_to_end(&mut data)?;
            ensure!(data.len() as u64 == len, "Invalid book resource size");
            Ok(data)
        })
    }

    /// A sheet or array may stop after a bounded preview. A complete
    /// member is CRC checked by rawzip. A prefix is never used as a package.
    pub(crate) fn stream<T>(
        &self,
        index: usize,
        limit: u64,
        read: impl FnOnce(&mut dyn Read, u64) -> Result<T>,
    ) -> Result<T> {
        let m = self.items.get(index).context("Missing resource in book")?;
        ensure!(!m.protected, "Encrypted books are not supported");
        let len = m.location.uncompressed_size_hint();
        let packed = m.location.compressed_size_hint();
        ensure!(
            len <= limit
                && packed <= limit.saturating_add(128 << 10)
                && len
                    <= (64u64 << 10).saturating_add(packed.saturating_mul(if limit > 128 << 20 {
                        1024
                    } else {
                        512
                    })),
            "Book resource too large"
        );
        let entry = self.zip.get_entry(m.location)?;
        let decode = |reader: &mut dyn Read| -> Result<T> {
            read(&mut entry.verifying_reader(reader).take(len + 1), len)
        };
        match m.method {
            CompressionMethod::STORE => decode(&mut entry.reader()),
            CompressionMethod::DEFLATE => decode(&mut DeflateDecoder::new(entry.reader())),
            _ => bail!("Unsupported book compression"),
        }
    }
}

pub(super) fn decode(s: &str) -> Option<std::borrow::Cow<'_, str>> {
    percent_encoding::percent_decode_str(s).decode_utf8().ok()
}

/// An IRI is relative to the containing XML *member*. Absolute addresses,
/// schemes, encoded traversal above the root and Windows paths are rejected.
pub(super) fn resolve(base: &str, href: &str) -> Option<String> {
    if href.is_empty() || href.len() > MAX_NAME {
        return None;
    }
    let href = decode(href.split(['?', '#']).next()?)?;
    if href.starts_with('/') || href.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut parts = base.split('/').collect::<Vec<_>>();
    parts.pop();
    for part in href.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    let path = parts.join("/");
    (path.len() <= MAX_NAME && !path.is_empty()).then_some(path)
}

#[cfg(test)]
pub(crate) fn zipped(ext: &str, members: &[(&str, &[u8])]) -> Result<tempfile::NamedTempFile> {
    use std::io::Write;
    let mut file = tempfile::Builder::new().suffix(ext).tempfile()?;
    let mut zip = rawzip::ZipArchiveWriter::new(&mut file);
    for &(name, data) in members {
        let (mut entry, config) = zip
            .new_file(name)
            .compression_method(rawzip::CompressionMethod::DEFLATE)
            .start()?;
        let encoder = flate2::write::DeflateEncoder::new(&mut entry, flate2::Compression::fast());
        let mut writer = config.wrap(encoder);
        writer.write_all(data)?;
        let (encoder, descriptor) = writer.finish()?;
        encoder.finish()?;
        entry.finish(descriptor)?;
    }
    zip.finish()?;
    Ok(file)
}
