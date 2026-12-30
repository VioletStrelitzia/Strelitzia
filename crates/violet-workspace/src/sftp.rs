//! One worker owns a single OpenSSH subprocess and its SFTP request queue.
use super::*;
use anyhow::{Context, bail};
use futures_util::{
    StreamExt, TryStreamExt,
    stream::{self, FuturesUnordered},
};
use russh_sftp::{
    client::{RawSftpSession, error::Error},
    protocol::{FileAttributes, OpenFlags, SftpHandle, SftpString, StatusCode},
};
use std::{
    io::{self, Read},
    ops::Range,
    process::Stdio,
    time::Duration,
};
use tokio::{
    process::Child,
    runtime::{Builder, Runtime},
};
use violet_core::Rope;

// SFTP paths always use the remote POSIX separator, even for temporary
// siblings constructed by PathBuf on Windows. Keep Unix names byte-exact.
fn wire(path: &Path) -> SftpString {
    let mut bytes = path.as_os_str().as_encoded_bytes().to_vec();
    if cfg!(windows) {
        for b in &mut bytes {
            if *b == b'\\' {
                *b = b'/';
            }
        }
    }
    bytes.into()
}

#[test]
fn remote_paths_and_temporary_siblings_use_posix_separators() {
    let key = remote_root("ssh://lab/project/资料")
        .unwrap()
        .join("笔记 1.md");
    let (server, path) = address(&key).unwrap();
    assert_eq!(server, "lab");
    assert_eq!(wire(&path).as_bytes(), "/project/资料/笔记 1.md".as_bytes());
    assert_eq!(
        wire(&path.with_file_name(".violet-save.tmp")).as_bytes(),
        "/project/资料/.violet-save.tmp".as_bytes()
    );
    assert_eq!(display_path(&key), "ssh://lab/project/资料/笔记 1.md");
}

const CHUNK: u64 = 32 << 10;
const IN_FLIGHT: usize = 8;
const CREATE: OpenFlags = OpenFlags::WRITE
    .union(OpenFlags::CREATE)
    .union(OpenFlags::EXCLUDE);

pub(super) struct Session {
    host: String,
    child: Child,
    client: RawSftpSession,
    runtime: Runtime,
    atomic: bool,
    fsync: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = self.runtime.block_on(self.child.wait());
    }
}

fn run<T>(runtime: &Runtime, token: &Cancel, work: impl Future<Output = Result<T>>) -> Result<T> {
    ensure!(!token.stopped(), "Cancelled");
    runtime.block_on(async {
        tokio::select! {
            result = tokio::time::timeout(Duration::from_secs(20),work) => result.context("SSH timeout")?,
            _ = async {while !token.stopped(){tokio::time::sleep(Duration::from_millis(80)).await}} => bail!("Cancelled"),
        }
    })
}

impl Session {
    pub fn connect(host: &str, command: Command, token: &Cancel) -> Result<Self> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let (child, client, version) = run(&runtime, token, async {
            let mut child = tokio::process::Command::from(command)
                .kill_on_drop(true)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            let io = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
            let client = RawSftpSession::new(io);
            let version = client
                .init()
                .await
                .context("SSH connection failed; check host and authentication")?;
            ensure!(version.version == 3, "Unsupported SFTP version");
            Ok((child, client, version))
        })?;
        let supports = |key: &str| version.extensions.get(key).is_some_and(|v| v == "1");
        Ok(Self {
            host: host.into(),
            child,
            client,
            runtime,
            atomic: supports("posix-rename@openssh.com"),
            fsync: supports("fsync@openssh.com"),
        })
    }

    pub fn available(&mut self, host: &str) -> bool {
        self.host == host && matches!(self.child.try_wait(), Ok(None))
    }

    pub fn children(
        &self,
        path: &Path,
        token: &Cancel,
        mut send: impl FnMut(Vec<Entry>),
    ) -> Result<()> {
        let c = &self.client;
        let handle = run(&self.runtime, token, async {
            Ok(c.opendir(wire(path)).await?.handle)
        })?;
        let mut count = 0;
        loop {
            let batch = run(&self.runtime, token, async {
                match c.readdir(handle.clone()).await {
                    Ok(names) => Ok(Some(names.files)),
                    Err(Error::Status(s)) if s.status_code == StatusCode::Eof => Ok(None),
                    Err(e) => Err(e.into()),
                }
            })?;
            let Some(files) = batch else { break };
            ensure!(!files.is_empty(), "Empty directory response");
            count += files.len();
            ensure!(count <= 100_000, "Remote directory exceeds 100,000 entries");
            let mut entries = Vec::with_capacity(files.len());
            for file in files {
                let name = platform::os_name(file.filename.into_bytes())?;
                if name == "." || name == ".." || name == ".git" {
                    continue;
                }
                if !file.attrs.file_type().is_file() && !file.attrs.file_type().is_dir() {
                    continue;
                }
                ensure!(
                    !name.is_empty()
                        && !name.as_encoded_bytes().contains(&b'/')
                        && !name.as_encoded_bytes().contains(&0)
                        && (!cfg!(windows)
                            || (!name.as_encoded_bytes().contains(&b'\\')
                                && Path::new(&name).file_name() == Some(name.as_os_str()))),
                    "Invalid SFTP entry"
                );
                entries.push(Entry {
                    name,
                    dir: file.attrs.file_type().is_dir(),
                });
            }
            if !entries.is_empty() {
                send(entries)
            }
        }
        run(&self.runtime, token, async {
            c.close(handle).await?;
            Ok(())
        })
    }

    fn metadata(&self, path: &Path, token: &Cancel) -> Result<FileAttributes> {
        let attrs = run(&self.runtime, token, async {
            Ok(self.client.lstat(wire(path)).await?.attrs)
        })?;
        ensure!(
            attrs.file_type().is_file() && attrs.size.is_some(),
            "Expected a regular remote file, not a link"
        );
        Ok(attrs)
    }

    fn read<T>(
        &self,
        path: &Path,
        range: Range<u64>,
        token: &Cancel,
        consume: impl FnOnce(&mut dyn Read) -> Result<T>,
    ) -> Result<T> {
        let c = &self.client;
        let handle = run(&self.runtime, token, async {
            Ok(c.open(wire(path), OpenFlags::READ, FileAttributes::empty())
                .await?
                .handle)
        })?;
        let result = {
            let mut queue = FuturesUnordered::new();
            let mut ready = std::collections::BTreeMap::new();
            let mut next = range.start;
            let mut offset = next;
            let mut reader = Reader {
                data: io::Cursor::default(),
                fetch: || {
                    if offset == range.end {
                        return Ok(Vec::new());
                    }
                    run(&self.runtime, token, async {
                        loop {
                            // Out-of-order replies free a request slot immediately. Limit
                            // lookahead even if the very first packet is stalled.
                            while next < range.end
                                && queue.len() < IN_FLIGHT
                                && ready.len() < IN_FLIGHT
                            {
                                let end = range.end.min(next.saturating_add(CHUNK));
                                queue.push(packet(c, &handle, next..end));
                                next = end;
                            }
                            if let Some(data) = ready.remove(&offset) {
                                break Ok(data);
                            }
                            let (pos, data) =
                                queue.try_next().await?.context("Incomplete SFTP read")?;
                            ready.insert(pos, data);
                        }
                    })
                    .map(|data| {
                        offset += data.len() as u64;
                        data
                    })
                    .map_err(io::Error::other)
                },
            };
            consume(&mut reader)?
        };
        run(&self.runtime, token, async {
            c.close(handle).await?;
            Ok(())
        })?;
        Ok(result)
    }

    pub fn load(&self, key: &Path, path: &Path, offset: u64, token: &Cancel) -> Result<Loaded> {
        let meta = self.metadata(path, token)?;
        let len = meta.len();
        self.read(path, storage::read_range(len, offset), token, |reader| {
            storage::decode(
                key.into(),
                len,
                offset,
                meta.permissions().is_readonly(),
                reader,
            )
        })
    }

    pub fn fingerprint(&self, path: &Path, token: &Cancel) -> Result<Digest> {
        let meta = self.metadata(path, token)?;
        ensure!(meta.len() <= EDIT_LIMIT, "File changed on disk");
        self.read(path, 0..meta.len(), token, |r| {
            let mut hash = blake3::Hasher::new();
            io::copy(r, &mut hash)?;
            Ok(*hash.finalize().as_bytes())
        })
    }

    pub fn bytes(
        &self,
        path: &Path,
        remaining: &mut u64,
        token: &Cancel,
        limit: u64,
    ) -> Result<Option<Vec<u8>>> {
        let meta = self.metadata(path, token)?;
        if meta.len() > limit {
            return Ok(None);
        }
        ensure!(meta.len() <= *remaining, "Remote transfer limit reached");
        *remaining -= meta.len();
        self.read(path, 0..meta.len(), token, |reader| {
            let mut bytes = Vec::with_capacity(meta.len() as usize);
            reader.read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        })
    }

    pub fn poll_tail(
        &self,
        path: &Path,
        old: Option<&Tail>,
        token: &Cancel,
    ) -> Result<Option<Tail>> {
        let meta = self.metadata(path, token)?;
        Tail::poll(
            old,
            meta.len(),
            tail::Stamp::remote(meta.mtime),
            |range, bytes| self.read(path, range, token, |reader| Ok(reader.read_exact(bytes)?)),
        )
    }

    pub fn mutate(&self, path: &Path, action: Action, dest: Option<PathBuf>) -> Result<()> {
        let p = wire(path);
        let c = &self.client;
        run(&self.runtime, &Cancel::default(), async {
            match action {
                Action::NewFile => {
                    let f = c.open(p, CREATE, FileAttributes::empty()).await?;
                    c.close(f.handle).await?;
                }
                Action::NewFolder => {
                    c.mkdir(p, FileAttributes::empty()).await?;
                }
                Action::CopyFile => anyhow::bail!("Copying a remote file needs a destination"),
                Action::Rename => {
                    c.rename(p, wire(&dest.context("Missing destination")?))
                        .await?;
                }
                Action::DeleteFile => {
                    c.remove(p).await?;
                }
                Action::DeleteFolder => {
                    c.rmdir(p).await?;
                }
            }
            Ok(())
        })
    }

    pub fn copy_file(&self, source: &Path, destination: PathBuf, token: &Cancel) -> Result<()> {
        let attrs = self.metadata(source, token)?;
        let len = attrs.size.context("Remote file size unavailable")?;
        let mut copy_attrs = FileAttributes::empty();
        copy_attrs.permissions = attrs.permissions.map(|mode| mode & 0o777);
        let c = &self.client;
        let source_handle = run(&self.runtime, token, async {
            Ok(
                c.open(wire(source), OpenFlags::READ, FileAttributes::empty())
                    .await?
                    .handle,
            )
        })?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let parent = destination.parent().context("No destination folder")?;
        let temporary =
            wire(&parent.join(format!(".violet-copy-{}-{nonce:x}.tmp", std::process::id())));
        let destination_handle = match run(&self.runtime, token, async {
            Ok(c.open(temporary.clone(), CREATE, FileAttributes::empty())
                .await?
                .handle)
        }) {
            Ok(handle) => handle,
            Err(error) => {
                let _ = run(&self.runtime, token, async {
                    Ok(c.close(source_handle).await?)
                });
                return Err(error);
            }
        };
        let staged = (|| -> Result<()> {
            let mut offset = 0;
            while offset < len {
                ensure!(!token.stopped(), "Cancelled");
                let end = len.min(offset.saturating_add(CHUNK * IN_FLIGHT as u64));
                run(&self.runtime, token, async {
                    stream::iter((offset..end).step_by(CHUNK as usize).map(|start| {
                        let read_end = end.min(start.saturating_add(CHUNK));
                        let source = source_handle.clone();
                        let destination = destination_handle.clone();
                        async move {
                            let (_, bytes) = packet(c, &source, start..read_end).await?;
                            c.write(destination, start, bytes).await?;
                            Ok::<(), anyhow::Error>(())
                        }
                    }))
                    .buffered(IN_FLIGHT)
                    .try_for_each(|_| async { Ok(()) })
                    .await?;
                    Ok(())
                })?;
                offset = end;
            }
            run(&self.runtime, token, async {
                c.close(source_handle.clone()).await?;
                c.fsetstat(destination_handle.clone(), copy_attrs).await?;
                if self.fsync {
                    c.fsync(destination_handle.clone()).await?;
                }
                c.close(destination_handle.clone()).await?;
                c.rename(temporary.clone(), wire(&destination)).await?;
                Ok(())
            })?;
            Ok(())
        })();
        if staged.is_err() {
            let _ = run(&self.runtime, &Cancel::default(), async {
                let _ = c.close(source_handle).await;
                let _ = c.close(destination_handle).await;
                let _ = c.remove(temporary).await;
                Ok(())
            });
        }
        staged
    }

    pub fn save(
        &self,
        path: &Path,
        rope: &Rope,
        bom: bool,
        expected: Digest,
    ) -> Result<SaveOutcome> {
        ensure!(
            self.atomic,
            "No atomic replacement on this server; use Save As"
        );
        let token = Cancel::default();
        let meta = self.metadata(path, &token)?;
        ensure!(!meta.permissions().is_readonly(), "Remote file protected");
        let mut attrs = FileAttributes::empty();
        attrs.permissions = meta.permissions.map(|m| m & 0o777);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let tmp =
            wire(&path.with_file_name(format!(".violet-{}-{nonce:x}.tmp", std::process::id())));
        let c = &self.client;
        let handle = run(&self.runtime, &token, async {
            let mut private = FileAttributes::empty();
            private.permissions = Some(0o600);
            Ok(c.open(tmp.clone(), CREATE, private).await?.handle)
        })?;
        let staged = (|| -> Result<Digest> {
            let mut hash = blake3::Hasher::new();
            let mut chunks = rope.chunks().map(str::as_bytes);
            let mut source = if bom { storage::UTF8_BOM } else { &[] };
            let mut offset = 0;
            let mut buf = vec![0; CHUNK as usize * IN_FLIGHT];
            loop {
                let mut n = 0;
                while n < buf.len() {
                    if source.is_empty() {
                        let Some(chunk) = chunks.next() else { break };
                        source = chunk;
                    }
                    n += source.read(&mut buf[n..])?;
                }
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                run(&self.runtime, &token, async {
                    stream::iter(buf[..n].chunks(CHUNK as usize).enumerate())
                        .map(|(i, b)| {
                            c.write(handle.clone(), offset + i as u64 * CHUNK, b.to_vec())
                        })
                        .buffered(IN_FLIGHT)
                        .try_for_each(|_| async { Ok(()) })
                        .await?;
                    Ok(())
                })?;
                offset += n as u64;
            }
            run(&self.runtime, &token, async {
                c.fsetstat(handle.clone(), attrs).await?;
                if self.fsync {
                    c.fsync(handle.clone()).await?;
                }
                c.close(handle).await?;
                Ok(())
            })?;
            ensure!(
                self.fingerprint(path, &token)? == expected,
                "File changed on disk"
            );
            Ok(*hash.finalize().as_bytes())
        })();
        let result = staged.and_then(|hash| {
            // Only a server status is a definitive failure after dispatching rename.
            match run(&self.runtime, &token, async {
                Ok(c.posix_rename(tmp.clone(), wire(path)).await?)
            }) {
                Ok(_) => Ok(SaveOutcome::Saved(hash)),
                Err(e) if matches!(e.downcast_ref::<Error>(), Some(Error::Status(_))) => Err(e),
                Err(_) => Ok(SaveOutcome::Unknown(hash)),
            }
        });
        if result.is_err() {
            let _ = run(&self.runtime, &token, async { Ok(c.remove(tmp).await?) });
        }
        result
    }
}

async fn packet(
    client: &RawSftpSession,
    handle: &SftpHandle,
    range: Range<u64>,
) -> Result<(u64, Vec<u8>)> {
    let len = (range.end - range.start) as usize;
    let mut data = client
        .read(handle.clone(), range.start, len as u32)
        .await?
        .data;
    ensure!(!data.is_empty() && data.len() <= len, "Invalid SFTP read");
    while data.len() < len {
        let remaining = len - data.len();
        let part = client
            .read(
                handle.clone(),
                range.start + data.len() as u64,
                remaining as u32,
            )
            .await?
            .data;
        ensure!(
            !part.is_empty() && part.len() <= remaining,
            "Invalid SFTP short read"
        );
        data.extend(part);
    }
    Ok((range.start, data))
}

struct Reader<F> {
    fetch: F,
    data: io::Cursor<Vec<u8>>,
}

impl<F: FnMut() -> io::Result<Vec<u8>>> Read for Reader<F> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if !output.is_empty() && self.data.position() as usize == self.data.get_ref().len() {
            self.data = io::Cursor::new((self.fetch)()?);
        }
        self.data.read(output)
    }
}
