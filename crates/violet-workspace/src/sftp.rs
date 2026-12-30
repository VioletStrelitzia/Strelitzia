//! Storage, UTF-8 decoding and tail ownership stay in the host. A transfer
//! backend implements the connection, bounded streams and commit protocol.
use super::*;
use std::io::{self, Read};
use violet_core::Rope;

#[cfg(feature = "ssh")]
mod native;
#[cfg(feature = "ssh")]
pub(super) use native::Session;
#[cfg(any(not(feature = "ssh"), feature = "module-export"))]
mod bridge;
#[cfg(not(feature = "ssh"))]
pub(super) use bridge::Session;
#[cfg(feature = "module-export")]
pub use bridge::module_api;

pub(crate) trait Stop {
    fn stopped(&self) -> bool;
}
impl Stop for Cancel {
    fn stopped(&self) -> bool {
        Cancel::stopped(self)
    }
}

struct Info {
    size: u64,
    readonly: bool,
    mtime: Option<u32>,
}

struct Chunks<F>(F);
impl<F: FnMut(&mut [u8]) -> usize> Read for Chunks<F> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        Ok((self.0)(b))
    }
}
impl Session {
    pub fn save(
        &self,
        path: &Path,
        rope: &Rope,
        bom: bool,
        expected: Digest,
    ) -> Result<SaveOutcome> {
        let mut chunks = rope.chunks();
        let mut next = if bom { storage::UTF8_BOM } else { &[] };
        let mut input = Chunks(|output: &mut [u8]| {
            let mut n = 0;
            while n < output.len() {
                if next.is_empty() {
                    let Some(chunk) = chunks.next() else { break };
                    next = chunk.as_bytes();
                }
                let len = next.len().min(output.len() - n);
                output[n..n + len].copy_from_slice(&next[..len]);
                next = &next[len..];
                n += len;
            }
            n
        });
        self.save_from(path, &mut input, expected)
    }
    pub fn load(&self, key: &Path, path: &Path, offset: u64, token: &dyn Stop) -> Result<Loaded> {
        let meta = self.stat(path, token)?;
        let len = meta.size;
        self.read(path, storage::read_range(len, offset), token, |reader| {
            storage::decode(key.into(), len, offset, meta.readonly, reader)
        })
    }

    pub fn fingerprint(&self, path: &Path, token: &dyn Stop) -> Result<Digest> {
        let meta = self.stat(path, token)?;
        ensure!(meta.size <= EDIT_LIMIT, "File changed on disk");
        self.read(path, 0..meta.size, token, |r| {
            let mut hash = blake3::Hasher::new();
            io::copy(r, &mut hash)?;
            Ok(*hash.finalize().as_bytes())
        })
    }

    pub fn bytes(
        &self,
        path: &Path,
        remaining: &mut u64,
        token: &dyn Stop,
        limit: u64,
    ) -> Result<Option<Vec<u8>>> {
        let meta = self.stat(path, token)?;
        if meta.size > limit {
            return Ok(None);
        }
        ensure!(meta.size <= *remaining, "Remote transfer limit reached");
        *remaining -= meta.size;
        self.read(path, 0..meta.size, token, |reader| {
            let mut bytes = Vec::with_capacity(meta.size as usize);
            reader.read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        })
    }

    pub fn poll_tail(
        &self,
        path: &Path,
        old: Option<&Tail>,
        token: &dyn Stop,
    ) -> Result<Option<Tail>> {
        let meta = self.stat(path, token)?;
        Tail::poll(
            old,
            meta.size,
            tail::Stamp::remote(meta.mtime),
            |range, bytes| self.read(path, range, token, |reader| Ok(reader.read_exact(bytes)?)),
        )
    }
}
