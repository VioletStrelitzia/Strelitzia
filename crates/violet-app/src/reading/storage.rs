//! Versioned, local sidecars. A position update never rewrites a notebook.
//! Serialize against other windows and reject stale snapshots before replacing.
use super::*;
use anyhow::{Context as _, Result, ensure};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};

const MAX_BYTES: u64 = 4 << 20;
const MAX_NOTES: usize = 4096;
pub(crate) const COMMENT_LIMIT: usize = 16 << 10;
pub(crate) const MAX_BOXES: usize = 4096;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) enum Anchor {
    Text(Range<usize>),
    Image { at: usize, rect: [f32; 4] },
    Pdf(Vec<[f32; 4]>),
    Page,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Note {
    pub id: u64,
    pub unit: usize,
    pub anchor: Anchor,
    pub quote: String,
    pub comment: String,
    pub color: u8,
}

impl Note {
    pub fn valid(&self) -> bool {
        let normalized =
            |b: &[f32; 4]| b.iter().all(|c| (0.0..=1.0).contains(c)) && b[0] < b[2] && b[1] < b[3];
        self.unit < 1_000_000
            && self.id != 0
            && self.color < 4
            && self.quote.len() <= 2048
            && self.comment.len() <= COMMENT_LIMIT
            && match &self.anchor {
                Anchor::Page => true,
                Anchor::Image { at, rect } => *at <= 16 << 20 && normalized(rect),
                Anchor::Text(r) => !r.is_empty() && r.end <= 16 << 20,
                Anchor::Pdf(boxes) => {
                    (1..=MAX_BOXES).contains(&boxes.len()) && boxes.iter().all(normalized)
                }
            }
    }
    pub fn tint(&self) -> u32 {
        [0xe6b633, 0x53bc93, 0x719fe8, 0xe97e95][self.color as usize % 4]
    }
    pub(super) fn start(&self) -> usize {
        match &self.anchor {
            Anchor::Image { at, .. } => *at,
            Anchor::Text(r) => r.start,
            Anchor::Pdf(boxes) => (boxes[0][1] * 100_000.0) as usize,
            Anchor::Page => 0,
        }
    }
    fn order(&self) -> (usize, usize, u64) {
        (self.unit, self.start(), self.id)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Notes {
    pub entries: Vec<Note>,
    #[serde(skip)]
    pub bytes: usize,
    #[serde(skip)]
    digest: Option<blake3::Hash>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct Position {
    pub unit: usize,
    pub byte: usize,
    pub offset: f32,
}

fn directory() -> PathBuf {
    ws::state_dir().join("reading-v1")
}

impl Position {
    pub fn load(name: &str) -> Self {
        let path = directory().join(format!("{name}.position"));
        fs::File::open(path)
            .ok()
            .and_then(|file| serde_json::from_reader::<_, Self>(file.take(512)).ok())
            .filter(|p| p.unit < 1_000_000 && p.offset.is_finite() && p.offset.abs() <= 100_000.)
            .unwrap_or_default()
    }
    pub fn save(self, name: &str) -> Result<()> {
        let dir = directory();
        ensure!(dir.is_absolute(), "Invalid reading state directory");
        session::save_state(
            &dir,
            &format!("{name}.position"),
            &serde_json::to_string(&self)?,
        )
    }
}

#[derive(Clone)]
pub(crate) enum Change {
    Upsert(Note),
    Delete(u64),
}

impl Notes {
    pub fn read(name: &str) -> Result<Self> {
        Self::load(&directory().join(format!("{name}.json")))
    }
    fn load(path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "Invalid reading state directory");
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let mut data = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 <= MAX_BYTES, "Annotation file too large");
        let mut notes: Self = serde_json::from_slice(&data)?;
        let mut ids = HashSet::new();
        ensure!(
            notes.entries.len() <= MAX_NOTES
                && notes.entries.iter().all(|n| n.valid() && ids.insert(n.id)),
            "Invalid annotations"
        );
        notes.entries.sort_unstable_by_key(Note::order);
        notes.digest = Some(blake3::hash(&data));
        notes.bytes = data.len() + notes.entries.capacity() * size_of::<Note>();
        Ok(notes)
    }
    /// Keep untrusted book passages as text. In particular, a quote must
    /// not turn into an image, link or executable diagram in the new note.
    pub(super) fn markdown(&self, title: &str, unit: &str) -> Rope {
        fn plain(value: &str) -> String {
            let mut out = String::with_capacity(value.len());
            for c in value.chars() {
                if "\\[]#*_!-$>+~`|<".contains(c) {
                    out.push('\\')
                }
                out.push(if c.is_control() { ' ' } else { c });
            }
            out
        }
        let mut body = violet_core::RopeBuilder::new();
        body.append(&format!("# {}\n", plain(title)));
        let mut last = None;
        for note in &self.entries {
            if last != Some(note.unit) {
                body.append(&format!("\n## {unit} {}\n", note.unit + 1));
                last = Some(note.unit);
            }
            if !note.quote.is_empty() {
                body.append("\n> ");
                body.append(&plain(&note.quote));
                body.append("\n");
            }
            if !note.comment.is_empty() {
                body.append("\n");
                for line in note.comment.lines() {
                    body.append(&plain(line));
                    body.append("\n");
                }
            }
        }
        body.finish()
    }
    pub fn on(&self, unit: usize) -> &[Note] {
        let first = self.entries.partition_point(|n| n.unit < unit);
        let end = self.entries.partition_point(|n| n.unit <= unit);
        &self.entries[first..end]
    }
    pub fn write(&self, name: &str, change: Change) -> Result<Self> {
        self.write_to(&directory(), name, change)
    }
    fn write_to(&self, dir: &Path, name: &str, change: Change) -> Result<Self> {
        ensure!(dir.is_absolute(), "Invalid reading state directory");
        ws::private_dir(dir)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("edit.lock"))?;
        lock.try_lock()
            .context("Another window is saving annotations")?;
        let filename = format!("{name}.json");
        let mut next = Self::load(&dir.join(&filename))?;
        ensure!(
            next.digest == self.digest,
            "Annotations changed in another window. Reopen this book."
        );
        match change {
            Change::Upsert(mut note) => {
                if note.id == 0 {
                    ensure!(next.entries.len() < MAX_NOTES, "Annotation limit reached");
                    note.id = next
                        .entries
                        .iter()
                        .map(|n| n.id)
                        .max()
                        .unwrap_or(0)
                        .checked_add(1)
                        .context("Annotation limit reached")?;
                    ensure!(note.valid(), "Invalid annotation");
                    next.entries.push(note);
                } else {
                    ensure!(note.valid(), "Invalid annotation");
                    let old = next
                        .entries
                        .iter_mut()
                        .find(|n| n.id == note.id)
                        .context("Annotation no longer exists")?;
                    *old = note;
                }
                next.entries.sort_unstable_by_key(Note::order);
            }
            Change::Delete(id) => {
                let index = next
                    .entries
                    .iter()
                    .position(|n| n.id == id)
                    .context("Annotation no longer exists")?;
                next.entries.remove(index);
            }
        }
        let json = serde_json::to_string(&next)?;
        ensure!(json.len() as u64 <= MAX_BYTES, "Annotation file too large");
        session::save_state(dir, &filename, &json)?;
        next.digest = Some(blake3::hash(json.as_bytes()));
        next.bytes = json.len() + next.entries.capacity() * size_of::<Note>();
        Ok(next)
    }
}

/// Reading a PDF should not require scanning a multi-gigabyte file. Use the
/// actual bytes for small files and include mtime + three samples otherwise.
pub(super) fn pdf_key(path: &Path) -> Result<[u8; 32]> {
    let mut file = fs::File::open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "Select a local PDF");
    let mut hash = blake3::Hasher::new();
    hash.update(b"PDF-v1").update(&meta.len().to_le_bytes());
    const SAMPLE: u64 = 32 << 10;
    if meta.len() <= 3 * SAMPLE {
        hash.update_reader(file.take(3 * SAMPLE))?;
    } else {
        if let Ok(time) = meta.modified()
            && let Ok(elapsed) = time.duration_since(std::time::UNIX_EPOCH)
        {
            hash.update(&elapsed.as_nanos().to_le_bytes());
        }
        let mut buf = [0; SAMPLE as usize];
        for start in [0, (meta.len() - SAMPLE) / 2, meta.len() - SAMPLE] {
            file.seek(SeekFrom::Start(start))?;
            file.read_exact(&mut buf)?;
            hash.update(&buf);
        }
    }
    Ok(*hash.finalize().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_groups_notes_and_keeps_embedded_content_inert() {
        let mut notes = Notes::default();
        notes.entries.push(Note {
            id: 1,
            unit: 4,
            anchor: Anchor::Text(0..4),
            quote: "![A](file.png)\n# chapter".into(),
            comment: "第一行\n**hello** 🌷".into(),
            color: 1,
        });
        let text = notes.markdown("my *book*", "Chapter").to_string();
        assert!(text.contains("## Chapter 5"));
        assert!(text.contains(r"\!\[A\](file.png) \# chapter"));
        assert!(text.contains(r"\*\*hello\*\* 🌷"));
        assert!(!text.contains("!["));
    }

    #[test]
    fn preserve_source_reject_stale_and_invalid_writes_reopen_normally() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let file = dir.join("book.json");
        let old = Notes::load(&file)?;
        let note = Note {
            id: 0,
            unit: 3,
            anchor: Anchor::Text(6..10),
            quote: "🍊".into(),
            comment: "一段批注\nSecond line".into(),
            color: 2,
        };
        let v1 = old.write_to(dir, "book", Change::Upsert(note.clone()))?;
        assert!(
            old.write_to(dir, "book", Change::Upsert(note.clone()))
                .is_err()
        );
        let mut changed = v1.entries[0].clone();
        changed.comment = "修改".into();
        v1.write_to(dir, "book", Change::Upsert(changed))?;
        let v2 = Notes::load(&file)?;
        assert_eq!(v2.on(3)[0].comment, "修改");
        assert!(v2.on(4).is_empty());
        let mut rect = note;
        rect.anchor = Anchor::Pdf(vec![[0.1, 0.2, 0.3, f32::NAN]]);
        let before = fs::read(&file)?;
        assert!(
            v2.write_to(dir, "book", Change::Upsert(rect.clone()))
                .is_err()
        );
        assert_eq!(fs::read(&file)?, before);
        rect.anchor = Anchor::Pdf(vec![[0.1, 0.2, 0.3, 0.4]]);
        let v3 = v2.write_to(dir, "book", Change::Upsert(rect))?;
        v3.write_to(dir, "book", Change::Delete(1))?;
        assert_eq!(Notes::load(&file)?.entries.len(), 1);
        fs::write(&file, b"corrupt")?;
        assert!(Notes::load(&file).is_err());
        assert!(v3.write_to(dir, "book", Change::Delete(2)).is_err());
        assert_eq!(fs::read(&file)?, b"corrupt");
        Ok(())
    }
}
