//! Linux fontdb catalog. Cache font metadata only. Paths always come from
//! the current fontconfig scan, never from this file.
use super::{Database, FaceInfo, Language, Source, Stretch, Style, Weight, ID};
use std::convert::TryFrom;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 4 << 20;
const MAX_FACES: usize = 16_384;

fn path() -> Option<PathBuf> {
    let root = match std::env::var_os("VIOLET_FONT_CACHE") {
        Some(value) if value == "0" => return None,
        Some(value) => PathBuf::from(value),
        None => std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?,
    };
    root.is_absolute()
        .then(|| root.join("violet/font-catalog-v1"))
}

// A new, removed, replaced, relinked or modified file invalidates the catalog.
// The order matters: equal faces must retain fontdb's original tie-breaking.
fn stamp(files: &[PathBuf]) -> Option<u64> {
    let mut h = DefaultHasher::new();
    for path in files {
        let m = path.metadata().ok()?;
        path.hash(&mut h);
        (
            m.dev(),
            m.ino(),
            m.len(),
            m.ctime(),
            m.ctime_nsec(),
            m.mtime(),
            m.mtime_nsec(),
        )
            .hash(&mut h);
    }
    Some(h.finish())
}

fn checksum(stamp: u64, data: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    h.write_u64(stamp);
    h.write(data);
    h.finish()
}

// Round-trip language through ttf-parser's public Windows name-record API,
// never by interpreting a cached integer as an enum discriminant.
fn language(id: u16) -> Language {
    ttf_parser::name::Name {
        platform_id: ttf_parser::PlatformId::Windows,
        encoding_id: 1,
        language_id: id,
        name_id: 1,
        name: &[],
    }
    .language()
}

fn language_id(face: &FaceInfo, lang: Language) -> Option<u16> {
    match lang {
        Language::Unknown => Some(0),
        Language::English_UnitedStates => Some(0x409),
        _ => face.source.with_data(|data| {
            let f = ttf_parser::RawFace::parse(data, face.index).ok()?;
            let names =
                ttf_parser::name::Table::parse(f.table(ttf_parser::Tag::from_bytes(b"name"))?)?
                    .names;
            names
                .into_iter()
                .find(|n| n.platform_id == ttf_parser::PlatformId::Windows && n.language() == lang)
                .map(|n| n.language_id)
        })?,
    }
}

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn number(&mut self) -> Option<u16> {
        let (n, rest) = self.0.split_first_chunk::<2>()?;
        self.0 = rest;
        Some(u16::from_le_bytes(*n))
    }
    fn string(&mut self) -> Option<String> {
        let n = self.number()? as usize;
        let (s, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(std::str::from_utf8(s).ok()?.into())
    }
}

fn load(file: &Path, stamp: u64, files: &[PathBuf]) -> Option<Database> {
    let mut raw = Vec::new();
    let f = fs::File::open(file).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    f.take((MAX_BYTES + 1) as u64).read_to_end(&mut raw).ok()?;
    let (saved, data) = raw.split_first_chunk::<8>()?;
    if raw.len() > MAX_BYTES || u64::from_le_bytes(*saved) != checksum(stamp, data) {
        return None;
    }
    let mut input = Reader(data);
    let mut db = Database::new();
    let mut names = 0;
    while !input.0.is_empty() {
        if db.len() >= MAX_FACES {
            return None;
        }
        let path = files.get(input.number()? as usize)?;
        let index = u32::from(input.number()?);
        let weight = Weight(input.number()?);
        let stretch = match input.number()? {
            1 => Stretch::UltraCondensed,
            2 => Stretch::ExtraCondensed,
            3 => Stretch::Condensed,
            4 => Stretch::SemiCondensed,
            5 => Stretch::Normal,
            6 => Stretch::SemiExpanded,
            7 => Stretch::Expanded,
            8 => Stretch::ExtraExpanded,
            9 => Stretch::UltraExpanded,
            _ => return None,
        };
        let flags = input.number()?;
        let style = match flags >> 2 {
            0 => Style::Normal,
            1 => Style::Italic,
            2 => Style::Oblique,
            _ => return None,
        };
        let post_script_name = input.string()?;
        let count = input.number()? as usize;
        names += count;
        if count == 0 || names > MAX_FACES * 8 {
            return None;
        }
        let mut families = Vec::with_capacity(count);
        for _ in 0..count {
            families.push((input.string()?, language(input.number()?)));
        }
        let id = db.push_face_info(FaceInfo {
            id: ID::dummy(),
            source: Source::File(path.clone()),
            index,
            families,
            post_script_name,
            weight,
            stretch,
            style,
            monospaced: flags & 1 != 0,
        });
        if flags & 2 != 0 {
            db.static_faces.insert(id.0, ());
        }
    }
    (!db.is_empty()).then_some(db)
}

fn store(file: &Path, id: u64, files: &[PathBuf], db: &Database) -> Option<()> {
    if db.is_empty() || db.len() > MAX_FACES {
        return None;
    }
    let mut raw = vec![0; 8];
    let mut i = 0;
    let push = |v: &mut Vec<u8>, s: &str| -> Option<()> {
        v.extend(u16::try_from(s.len()).ok()?.to_le_bytes());
        v.extend(s.as_bytes());
        Some(())
    };
    for face in db.faces() {
        let Source::File(path) = &face.source else {
            return None;
        };
        while files.get(i)? != path {
            i += 1;
        }
        let style = match face.style {
            Style::Normal => 0,
            Style::Italic => 1,
            Style::Oblique => 2,
        };
        let flags =
            u16::from(face.monospaced) + 2 * u16::from(db.is_static_face(face.id)) + 4 * style;
        for n in [
            u16::try_from(i).ok()?,
            u16::try_from(face.index).ok()?,
            face.weight.0,
            face.stretch.to_number(),
            flags,
        ] {
            raw.extend(n.to_le_bytes());
        }
        push(&mut raw, &face.post_script_name)?;
        raw.extend(u16::try_from(face.families.len()).ok()?.to_le_bytes());
        for (s, lang) in &face.families {
            push(&mut raw, s)?;
            raw.extend(language_id(face, *lang)?.to_le_bytes());
            if raw.len() > MAX_BYTES {
                return None;
            }
        }
    }
    let sum = checksum(id, &raw[8..]);
    raw[..8].copy_from_slice(&sum.to_le_bytes());
    fs::create_dir_all(file.parent()?).ok()?;
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .ok()?;
    if out
        .write_all(&raw)
        .and_then(|_| fs::rename(&temp, file))
        .is_err()
    {
        let _ = fs::remove_file(&temp);
    }
    Some(())
}

pub(super) fn discover(db: &mut Database, files: &[PathBuf]) {
    let key = path()
        .filter(|_| db.is_empty() && files.len() >= 64 && files.len() <= MAX_FACES)
        .and_then(|p| Some((p, stamp(files)?)));
    if let Some(cache) = key
        .as_ref()
        .and_then(|(path, hash)| load(path, *hash, files))
    {
        db.faces = cache.faces;
        db.static_faces = cache.static_faces;
        return;
    }
    // Only split large cold scans on machines with spare cores. Keep each
    // batch contiguous and merge in discovery order for identical tie breaks.
    let parallel =
        files.len() >= 384 && std::thread::available_parallelism().is_ok_and(|n| n.get() >= 10);
    let complete = if parallel {
        std::thread::scope(|scope| {
            let (left, right) = files.split_at(files.len() / 2);
            let worker = std::thread::Builder::new()
                .name("violet-faces".into())
                .spawn_scoped(scope, move || {
                    let mut part = Database::new();
                    let ok = scan(&mut part, right);
                    (part, ok)
                });
            let first = scan(db, left);
            let Some((part, second)) = worker.ok().and_then(|w| w.join().ok()) else {
                return first & scan(db, right);
            };
            for (old, face) in part.faces {
                let new = db.push_face_info(face);
                if part.static_faces.contains_key(old) {
                    db.static_faces.insert(new.0, ());
                }
            }
            first && second
        })
    } else {
        scan(db, files)
    };
    if let Some((p, s)) = key.filter(|_| complete) {
        // The UI already has all faces. Leave verification and the optional
        // atomic cache write off the first paint path for normal-sized catalogs.
        if parallel && db.len() <= 2048 {
            let faces = db.clone();
            let paths = files.to_vec();
            let _ = std::thread::Builder::new()
                .name("violet-catalog".into())
                .spawn(move || {
                    if stamp(&paths) == Some(s) {
                        let _ = store(&p, s, &paths, &faces);
                    }
                });
        } else if stamp(files) == Some(s) {
            let _ = store(&p, s, files, db);
        }
    }
}

fn scan(db: &mut Database, files: &[PathBuf]) -> bool {
    let mut complete = true;
    let mut scratch = Vec::new();
    for path in files {
        if let Some((face, fixed)) = metadata(path, &mut scratch) {
            let id = db.push_face_info(face);
            if fixed {
                db.static_faces.insert(id.0, ());
            }
        } else if let Err(err) = db.load_font_file(path) {
            log::warn!("Failed to load '{}' cause {}.", path.display(), err);
            complete = false;
        }
    }
    complete
}

// Build only the metadata view used by parse_face_info. Avoid a process-wide
// mmap/munmap pair for every single-face system font. Collections, large
// tables and unfamiliar layouts go through the original fontdb reader.
fn metadata(path: &Path, scratch: &mut Vec<u8>) -> Option<(FaceInfo, bool)> {
    use std::os::unix::fs::FileExt;
    let mut fd = fs::File::open(path).ok()?;
    let mut block = [0u8; 1024];
    let size = fd.read(&mut block).ok()?;
    let head = &block[..size];
    if head.starts_with(b"ttcf") {
        return None;
    }
    let face = ttf_parser::RawFace::parse(head, 0).ok()?;
    let records = face.table_records;
    let len = 12 + 16 * records.len() as usize;
    scratch.clear();
    scratch.extend_from_slice(head.get(..len)?);
    for (i, record) in records.into_iter().enumerate() {
        let start = scratch.len();
        let offset = 12 + i * 16 + 8;
        if !matches!(
            &record.tag.to_bytes(),
            b"OS/2" | b"name" | b"post" | b"fvar"
        ) {
            scratch[offset..offset + 4].fill(0xff);
            continue;
        }
        let size = record.length as usize;
        let end = start.checked_add(size)?;
        if size == 0 || end > 128 << 10 {
            return None;
        }
        let pos = record.offset as usize;
        if let Some(bytes) = head.get(pos..pos.checked_add(size)?) {
            scratch.extend_from_slice(bytes);
        } else {
            scratch.resize(end, 0);
            fd.read_exact_at(&mut scratch[start..end], record.offset.into())
                .ok()?;
        }
        scratch[offset..offset + 4].copy_from_slice(&(start as u32).to_be_bytes());
    }
    super::parse_face_info(Source::File(path.to_owned()), scratch, 0).ok()
}
