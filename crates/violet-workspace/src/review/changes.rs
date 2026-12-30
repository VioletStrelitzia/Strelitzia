//! Preflight all selected documents before the host may change any buffer.
use super::{OUTPUT_LIMIT, OpenText, SearchHit, Source, Version, identity};
use crate::{Cancel, Loaded, canonicalize, fingerprint, load, remote, restore};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
use violet_core::{Buffer, Edit, Prepared, Transaction, find::LIMIT};

const MAX_FILES: usize = 256;
const MAX_NEW_BYTES: u64 = 100 << 20;
struct Group {
    source: Arc<Source>,
    edits: Vec<(Range<usize>, String)>,
}

pub struct ChangeSet(BTreeMap<PathBuf, Group>);
pub struct Staged {
    pub path: PathBuf,
    pub loaded: Option<Loaded>,
    disk: Option<(u64, u64)>,
    pub hash: crate::Digest,
    pub version: Option<Version>,
    pub edit: Prepared,
    pub count: usize,
}

impl ChangeSet {
    pub fn selected(hits: &[SearchHit]) -> Result<Self> {
        let mut files = BTreeMap::new();
        let mut bytes = 0;
        for (i, hit) in hits.iter().filter(|h| h.checked).enumerate() {
            let s = &hit.location.source;
            let value = hit.replacement.as_ref().context("No replacement")?;
            ensure!(
                i < LIMIT && s.writable && s.path.is_absolute() && !remote(&s.path),
                "Read only or too many matches"
            );
            bytes += value.len();
            ensure!(bytes <= OUTPUT_LIMIT, "Replacement exceeds 16 MiB");
            let group = files.entry(s.path.clone()).or_insert_with(|| Group {
                source: s.clone(),
                edits: vec![],
            });
            ensure!(
                Arc::ptr_eq(s, &group.source),
                "Multiple versions of the same document"
            );
            group
                .edits
                .push((hit.location.range.clone(), value.clone()));
            ensure!(
                files.len() <= MAX_FILES,
                "Select at most 256 files per batch"
            );
        }
        ensure!(!files.is_empty(), "Select at least one change");
        Ok(Self(files))
    }
    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.0.keys()
    }
    pub fn stage(
        self,
        open: HashMap<PathBuf, OpenText>,
        state_dir: &Path,
        stop: &Cancel,
    ) -> Result<Vec<Staged>> {
        let mut results = Vec::with_capacity(self.0.len());
        let mut new_bytes = 0;
        for (path, mut g) in self.0 {
            ensure!(!stop.stopped(), "Cancelled");
            let src = &g.source;
            let check = || -> Result<()> {
                let (ok, id) = identity(&path)?;
                ensure!(
                    ok && Some(id) == src.disk && canonicalize(&path)? == path,
                    "File identity or permissions changed"
                );
                Ok(())
            };
            check()?;
            let doc = open.get(&path);
            let loaded = if let Some(d) = doc {
                ensure!(
                    d.writable
                        && d.hash == src.hash
                        && src.version.map_or(!d.dirty, |v| v == d.version),
                    "Document changed · search again"
                );
                None
            } else {
                ensure!(src.version.is_none(), "Document closed · search again");
                ensure!(
                    restore(state_dir, &path)?.is_none(),
                    "Open the recovery draft first"
                );
                let size = path.metadata()?.len();
                ensure!(
                    size <= MAX_NEW_BYTES - new_bytes,
                    "Select at most 100 MiB of unopened files"
                );
                let f = load(&path, 0)?;
                ensure!(
                    !f.readonly
                        && !f.paged
                        && f.path == path
                        && f.hash == src.hash
                        && f.len == size,
                    "File changed on disk"
                );
                new_bytes += size;
                Some(f)
            };
            check()?;
            let text = if let Some(f) = &loaded {
                &f.rope
            } else {
                &doc.unwrap().text
            };
            g.edits.sort_by_key(|(r, _)| r.start);
            let edits = g
                .edits
                .iter()
                .map(|(range, replacement)| Edit {
                    range: range.clone(),
                    replacement,
                })
                .collect();
            let edit = Buffer::prepare(
                text,
                Transaction {
                    base_revision: doc.map_or(0, |d| d.version.revision),
                    edits,
                },
            )
            .map_err(anyhow::Error::msg)?;
            results.push(Staged {
                path,
                loaded,
                version: doc.map(|d| d.version),
                hash: src.hash,
                disk: src.disk,
                edit,
                count: g.edits.len(),
            });
        }
        // Preparing later edits (and reading cold files) may take time.
        // Verify each original again only after all buffers are ready. Save
        // keeps its own independent check against races after this pass.
        for result in &results {
            ensure!(!stop.stopped(), "Cancelled");
            let path = &result.path;
            let (writable, id) = identity(path)?;
            ensure!(
                writable && Some(id) == result.disk && canonicalize(path)? == *path,
                "File identity or permissions changed"
            );
            ensure!(fingerprint(path)? == result.hash, "File changed on disk");
        }
        ensure!(!stop.stopped(), "Cancelled");
        Ok(results)
    }
}
