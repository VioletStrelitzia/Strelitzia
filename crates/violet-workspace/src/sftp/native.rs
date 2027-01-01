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
use std::{ops::Range, process::Stdio, time::Duration};
use tokio::{
    process::Child,
    runtime::{Builder, Runtime},
};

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

pub(crate) struct Session {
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
        let _ = complete(&self.runtime, self.child.wait());
    }
}

// SFTP requests borrow session state and may be !Send. Poll them in the
// same current-thread runtime, preserving the output on the caller's stack.
// Only one copy of Tokio's scheduler is needed across all operation types.
fn complete<T>(runtime: &Runtime, work: impl Future<Output = T>) -> T {
    fn drive(runtime: &Runtime, task: std::pin::Pin<&mut dyn Future<Output = ()>>) {
        runtime.block_on(task)
    }
    let mut output = None;
    drive(runtime, std::pin::pin!(async { output = Some(work.await) }));
    output.expect("completed SFTP future has an output")
}

fn run<T>(runtime: &Runtime, token: &dyn Stop, work: impl Future<Output = Result<T>>) -> Result<T> {
    run_with_limit(runtime, token, 20, work)
}
fn run_with_limit<T>(
    runtime: &Runtime,
    token: &dyn Stop,
    secs: u64,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    ensure!(!token.stopped(), "Cancelled");
    // Erase the polling type before constructing the timeout and select
    // futures. Each SFTP operation still owns its output and borrow scope.
    complete(runtime, async {
        let mut result = None;
        {
            let task = std::pin::pin!(async { result = Some(work.await) });
            // On timeout the borrowed task must also be dropped under Tokio.
            drive_request(token, secs, task).await?;
        }
        result.expect("completed SFTP request has an output")
    })
}

async fn drive_request(
    token: &dyn Stop,
    secs: u64,
    task: std::pin::Pin<&mut dyn Future<Output = ()>>,
) -> Result<()> {
    tokio::select! {
        result=tokio::time::timeout(Duration::from_secs(secs),task)=>result.context("SSH timeout"),
        _=async {while !token.stopped(){tokio::time::sleep(Duration::from_millis(80)).await}} => bail!("Cancelled"),
    }
}

// Do not forward server banners or arbitrary stderr to the UI. Only
// classify known diagnostics and bound the bytes read during a failed login.
fn login_error(stderr: &[u8]) -> &'static str {
    let msg = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    if msg.contains("identification has changed")
        || msg.contains("host key for") && msg.contains("has changed")
    {
        "SSH host key changed"
    } else if msg.contains("host key verification failed") {
        "SSH host not trusted"
    } else if msg.contains("permission denied")
        || msg.contains("authentication failed")
        || msg.contains("too many authentication failures")
    {
        "SSH authentication failed"
    } else if msg.contains("could not resolve")
        || msg.contains("connect to host")
        || msg.contains("connection refused")
        || msg.contains("unreachable")
    {
        "SSH host unreachable"
    } else if msg.contains("subsystem request failed") {
        "SFTP unavailable"
    } else {
        "SSH connection failed"
    }
}
fn directory_error(error: Error) -> anyhow::Error {
    match error {
        Error::Status(s) if s.status_code == StatusCode::PermissionDenied => {
            anyhow::anyhow!("Remote directory access denied")
        }
        Error::Status(s) if s.status_code == StatusCode::NoSuchFile => {
            anyhow::anyhow!("Remote directory not found")
        }
        _ => anyhow::anyhow!("Cannot open remote directory"),
    }
}
impl Session {
    pub fn connect(host: &str, command: Command, token: &dyn Stop) -> Result<Self> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let secs = if command
            .get_envs()
            .any(|(k, v)| k == "SSH_ASKPASS" && v.is_some())
        {
            180
        } else {
            20
        };
        let (child, client, version) = run_with_limit(&runtime, token, secs, async {
            use tokio::io::AsyncReadExt;
            let mut child = tokio::process::Command::from(command)
                .kill_on_drop(true)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|err| {
                    if err.kind() == io::ErrorKind::NotFound {
                        anyhow::anyhow!("OpenSSH client missing")
                    } else {
                        anyhow::anyhow!("Cannot start OpenSSH")
                    }
                })?;
            let mut stderr = child.stderr.take().unwrap();
            let errors = tokio::spawn(async move {
                let mut log = Vec::new();
                let mut buf = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    if log.len() < 16 * 1024 {
                        log.extend_from_slice(&buf[..n]);
                    }
                }
                log
            });
            let io = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
            let client = RawSftpSession::new(io);
            client.set_timeout(secs);
            let version = tokio::select! {
                response=client.init()=>response.ok(),
                _=child.wait()=>None,
            };
            let Some(version) = version else {
                let _ = child.start_kill();
                let log = tokio::time::timeout(Duration::from_millis(500), errors)
                    .await
                    .ok()
                    .and_then(|result| result.ok())
                    .unwrap_or_default();
                bail!(login_error(&log))
            };
            client.set_timeout(20);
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

    pub fn directory(&self, requested: Option<&str>, token: &dyn Stop) -> Result<PathBuf> {
        run(&self.runtime, token, async {
            let path = if let Some(s) = requested {
                PathBuf::from(s)
            } else {
                let home = self
                    .client
                    .realpath(".")
                    .await?
                    .files
                    .into_iter()
                    .next()
                    .context("Remote home unavailable")?;
                PathBuf::from(platform::os_name(home.filename.into_bytes())?)
            };
            Ok(path)
        })
    }
    pub fn children(
        &self,
        path: &Path,
        token: &dyn Stop,
        mut send: impl FnMut(Vec<Entry>),
    ) -> Result<()> {
        self.list(path, token, &mut send)
    }

    fn list(&self, path: &Path, token: &dyn Stop, send: &mut dyn FnMut(Vec<Entry>)) -> Result<()> {
        let c = &self.client;
        let handle = run(&self.runtime, token, async {
            Ok(c.opendir(wire(path)).await.map_err(directory_error)?.handle)
        })?;
        let result = (|| {
            let mut count = 0;
            loop {
                let batch = run(&self.runtime, token, async {
                    match c.readdir(handle.clone()).await {
                        Ok(names) => Ok(Some(names.files)),
                        Err(Error::Status(s)) if s.status_code == StatusCode::Eof => Ok(None),
                        Err(e) => Err(directory_error(e)),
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
            Ok::<_, anyhow::Error>(())
        })();
        // A failed READDIR does not close its remote handle. Keep the shared
        // session usable even when a search was cancelled or access denied.
        let close = run_with_limit(
            &self.runtime,
            &Cancel::default(),
            if token.stopped() { 2 } else { 20 },
            async {
                c.close(handle).await?;
                Ok(())
            },
        );
        result.and(close)
    }

    fn metadata(&self, path: &Path, token: &dyn Stop) -> Result<FileAttributes> {
        let attrs = run(&self.runtime, token, async {
            Ok(self.client.lstat(wire(path)).await?.attrs)
        })?;
        ensure!(
            attrs.file_type().is_file() && attrs.size.is_some(),
            "Expected a regular remote file, not a link"
        );
        Ok(attrs)
    }

    pub(super) fn read<T>(
        &self,
        path: &Path,
        range: Range<u64>,
        token: &dyn Stop,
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
                    .inspect(|data| {
                        offset += data.len() as u64;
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

    pub(super) fn stat(&self, path: &Path, token: &dyn Stop) -> Result<Info> {
        let m = self.metadata(path, token)?;
        Ok(Info {
            size: m.len(),
            readonly: m.permissions().is_readonly(),
            mtime: m.mtime,
        })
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

    pub fn copy_file(&self, source: &Path, destination: PathBuf, token: &dyn Stop) -> Result<()> {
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

    pub(super) fn save_from(
        &self,
        path: &Path,
        source: &mut dyn Read,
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
            let mut offset = 0;
            let mut buf = vec![0; CHUNK as usize * IN_FLIGHT];
            loop {
                let mut n = 0;
                while n < buf.len() {
                    let amount = source.read(&mut buf[n..])?;
                    if amount == 0 {
                        break;
                    }
                    n += amount;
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

#[test]
fn shared_runtime_preserves_borrowed_results_timeout_and_cancellation() {
    use std::{cell::Cell, future::pending, rc::Rc};
    let runtime = Builder::new_current_thread().enable_time().build().unwrap();
    let stop = Cancel::default();
    let name = String::from("data");
    let calls = Rc::new(Cell::new(0));
    let result = run(&runtime, &stop, async {
        tokio::task::yield_now().await;
        calls.set(calls.get() + 1);
        Ok(name.as_str())
    })
    .unwrap();
    assert_eq!(result, "data");
    assert_eq!(calls.get(), 1);
    let failure = run::<()>(&runtime, &stop, async { bail!("transfer error") }).unwrap_err();
    assert_eq!(failure.to_string(), "transfer error");
    struct OnDrop<'a>(&'a Cell<bool>);
    impl Drop for OnDrop<'_> {
        fn drop(&mut self) {
            assert!(tokio::runtime::Handle::try_current().is_ok());
            self.0.set(true);
        }
    }
    let freed = Cell::new(false);
    let timeout = run_with_limit::<()>(&runtime, &stop, 0, async {
        let _lease = OnDrop(&freed);
        pending().await
    })
    .unwrap_err();
    assert_eq!(timeout.to_string(), "SSH timeout");
    assert!(freed.get());
    stop.stop();
    let cancelled =
        run::<()>(&runtime, &stop, async { panic!("cancelled work polled") }).unwrap_err();
    assert_eq!(cancelled.to_string(), "Cancelled");
    assert_eq!(complete(&runtime, async { 42 }), 42);
}
