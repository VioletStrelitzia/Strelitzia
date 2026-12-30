//! Bounded parallel construction for a single large local document. Read
//! and fingerprint each byte once, then assemble completed pieces in order.
use super::{IO_BUFFER, Loaded, TRACE_LIMIT, read_blocks};
use anyhow::Result;
use std::{
    fs::File,
    ops::Range,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};
use violet_core::Rope;

static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release)
    }
}
type Block = (Vec<u8>, Range<usize>);
type Ready = (Vec<u8>, Rope, bool);

struct Worker {
    send: SyncSender<Block>,
    ready: Receiver<Ready>,
}

impl Worker {
    fn start<'s>(scope: &'s thread::Scope<'s, '_>) -> Option<Self> {
        let (send, rx) = mpsc::sync_channel::<Block>(1);
        let (tx, ready) = mpsc::channel();
        thread::Builder::new()
            .name("violet-text".into())
            .spawn_scoped(scope, move || {
                for (block, range) in rx {
                    let value = super::decode_text(&block[range]);
                    let invalid = matches!(value, std::borrow::Cow::Owned(_));
                    let text = Rope::from_str(&value);
                    if tx.send((block, text, invalid)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { send, ready })
    }
    fn receive(&self, rope: &mut Rope, invalid: &mut bool) -> Result<Vec<u8>> {
        let (bytes, part, bad) = self.ready.recv()?;
        *invalid |= bad;
        rope.append(part);
        Ok(bytes)
    }
}

/// Maximum parallelism for decoding a single local file. Only one load at
/// a time can acquire the permit, regardless of the number of tabs opened.
pub fn decoder_threads(len: u64) -> usize {
    if !(4 << 20..=TRACE_LIMIT).contains(&len) {
        return 0;
    }
    match thread::available_parallelism().map_or(1, |n| n.get()) {
        0..=5 => 0,
        12.. if len >= 8 << 20 => 4,
        _ => 2,
    }
}

pub(super) fn load(
    path: &Path,
    len: u64,
    protected: bool,
    file: &mut File,
    progress: &mut dyn FnMut(u64, &Rope),
) -> Option<Result<Loaded>> {
    let lanes = decoder_threads(len);
    if lanes == 0 || BUSY.swap(true, Ordering::Acquire) {
        return None;
    }
    let _permit = Permit;
    thread::scope(|scope| {
        // If a thread cannot be created, no input has yet been consumed.
        let workers = (0..lanes)
            .map(|_| Worker::start(scope))
            .collect::<Option<Vec<_>>>()?;
        Some(build(path, len, protected, file, &workers, progress))
    })
}

fn build(
    path: &Path,
    len: u64,
    protected: bool,
    file: &mut File,
    workers: &[Worker],
    progress: &mut dyn FnMut(u64, &Rope),
) -> Result<Loaded> {
    let mut rope = Rope::new();
    let mut invalid = false;
    let mut sent = 0;
    // One active and one queued block per decoder. The wider path uses
    // at most 1 MiB of queued input and is never kept alive between files.
    let lanes = workers.len();
    let slots = lanes * 2;
    let capacity = if lanes > 2 { 128 << 10 } else { IO_BUFFER };
    let mut result = read_blocks(
        path.to_owned(),
        len,
        None,
        protected,
        file,
        capacity,
        |bytes, range| {
            let worker = &workers[sent % lanes];
            let replacement = if sent < slots {
                vec![0; capacity]
            } else {
                let bytes = worker.receive(&mut rope, &mut invalid)?;
                if !invalid {
                    progress(len, &rope)
                }
                bytes
            };
            let block = std::mem::replace(bytes, replacement);
            worker
                .send
                .send((block, range))
                .map_err(|_| anyhow::anyhow!("Stopped text worker"))?;
            sent += 1;
            Ok(())
        },
    )?;
    for i in sent.saturating_sub(slots)..sent {
        workers[i % lanes].receive(&mut rope, &mut invalid)?;
    }
    result.readonly |= invalid;
    result.rope = rope;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{UTF8_BOM, decode};
    use std::io::{Seek, Write};
    #[test]
    fn serial_and_parallel_paths_preserve_identical_bytes_and_positions() -> Result<()> {
        let mut bytes = vec![b'x'; IO_BUFFER * 19 + 3];
        bytes[..3].copy_from_slice(UTF8_BOM);
        for i in 1..20 {
            let at = i * IO_BUFFER - 3;
            bytes[at..at + 6].copy_from_slice("𠀀\r\n".as_bytes());
        }
        for malformed in [false, true] {
            if malformed {
                bytes[IO_BUFFER + 3] = 0;
                bytes[IO_BUFFER * 3 - 1..IO_BUFFER * 3 + 3].fill(0x94);
                bytes.pop();
            }
            let mut f = tempfile::tempfile()?;
            f.write_all(&bytes)?;
            f.rewind()?;
            let len = bytes.len() as u64;
            let path = Path::new("fixture");
            let old = decode(path.to_path_buf(), len, 0, false, &bytes[..])?;
            for lanes in [2, 4] {
                f.rewind()?;
                thread::scope(|scope| -> Result<()> {
                    let workers = (0..lanes)
                        .map(|_| Worker::start(scope).unwrap())
                        .collect::<Vec<_>>();
                    let new = build(path, len, false, &mut f, &workers, &mut |_, _| {})?;
                    assert!(old.rope == new.rope);
                    assert_eq!(old.rope.len_lines(), new.rope.len_lines());
                    assert_eq!(old.rope.len_utf16_cu(), new.rope.len_utf16_cu());
                    assert_eq!(new.hash, *blake3::hash(&bytes).as_bytes());
                    assert_eq!(new.readonly, malformed);
                    assert!(new.bom);
                    f.rewind()?;
                    assert!(build(path, len + 1, false, &mut f, &workers, &mut |_, _| {}).is_err());
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}
