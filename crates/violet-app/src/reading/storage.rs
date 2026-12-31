//! Versioned, local sidecars. A position update never rewrites a notebook.
//! Serialize against other windows and reject stale snapshots before replacing.
use super::*;
use anyhow::{Context as _, Result, ensure};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};

pub(crate) use violet_reader::{Anchor, COMMENT_LIMIT, MAX_BOXES, Note};
use violet_reader::{MAX_NOTES, NOTE_BYTES as MAX_BYTES};

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Notes {
    pub entries: Vec<Note>,
    /// Never reuse the last deleted mark. Old sidecars start at their maximum live ID.
    #[serde(default)]
    high_water: u64,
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

/// Release the lock explicitly on all return paths. On Unix, a concurrently
/// spawned tool can briefly share this open file description until exec.
struct EditLock(fs::File);
impl Drop for EditLock {
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!(%error,"Cannot unlock annotation store");
        }
    }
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
        notes.high_water = notes
            .high_water
            .max(notes.entries.iter().map(|n| n.id).max().unwrap_or(0));
        notes.digest = Some(blake3::hash(&data));
        notes.bytes = data.len() + notes.entries.capacity() * size_of::<Note>();
        Ok(notes)
    }
    /// Keep untrusted book passages as text. In particular, a quote must
    /// not turn into an image, link or executable diagram in the new note.
    pub(super) fn markdown(&self, title: &str, unit: &str) -> Rope {
        use violet_workbench::citation::plain;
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
        let _held = EditLock(lock);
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
                    next.high_water = next
                        .high_water
                        .checked_add(1)
                        .context("Annotation limit reached")?;
                    note.id = next.high_water;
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
    fn concurrent_tool_handle_does_not_keep_a_released_lock() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("edit.lock");
        let lock = fs::File::create(&path)?;
        lock.try_lock()?;
        let inherited = lock.try_clone()?;
        let held = EditLock(lock);
        let other = fs::OpenOptions::new().read(true).write(true).open(path)?;
        assert!(other.try_lock().is_err());
        drop(held);
        other.try_lock()?;
        drop(inherited);
        Ok(())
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
        let current = Notes::load(&file)?;
        let mut new = current.entries[0].clone();
        let old_id = new.id;
        new.id = 0;
        let empty = current.write_to(dir, "book", Change::Delete(old_id))?;
        let added = empty.write_to(dir, "book", Change::Upsert(new))?;
        assert!(added.entries[0].id > old_id);
        fs::write(&file, b"corrupt")?;
        assert!(Notes::load(&file).is_err());
        assert!(v3.write_to(dir, "book", Change::Delete(2)).is_err());
        assert_eq!(fs::read(&file)?, b"corrupt");
        Ok(())
    }
}
