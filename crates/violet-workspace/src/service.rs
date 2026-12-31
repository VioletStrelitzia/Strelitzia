use super::*;
use crate::endpoint::{server_key, ssh_destination, valid_host};
use anyhow::Context;
use std::path::Component;
use std::{collections::HashMap, sync::Mutex};
use violet_core::Rope;

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved(Digest),
    Unknown(Digest),
}

// Like untitled documents, remote keys cannot alias valid OS filenames.
const SSH: &str = "\0violet-ssh";

pub fn remote_root(uri: &str) -> Result<PathBuf> {
    let (host, dir) = uri
        .strip_prefix("ssh://")
        .and_then(|s| s.split_once('/'))
        .context("Expected ssh://[user@]host[:port]/path")?;
    ensure!(
        valid_host(host) && !dir.contains('\0'),
        "Invalid SSH destination"
    );
    resolve(&server_key(host), Path::new(dir))
}

pub fn remote(path: &Path) -> bool {
    path.starts_with(SSH)
}

pub fn host(path: &Path) -> Option<&str> {
    // Do not let a one-letter alias with a port become a drive prefix on
    // Windows after removing the virtual root.
    let bytes = path
        .as_os_str()
        .as_encoded_bytes()
        .strip_prefix(SSH.as_bytes())?
        .strip_prefix(std::path::MAIN_SEPARATOR_STR.as_bytes())?;
    let name = bytes
        .split(|c| *c == b'/' || cfg!(windows) && *c == b'\\')
        .next()?;
    std::str::from_utf8(name).ok().filter(|s| valid_host(s))
}

pub(crate) fn address(path: &Path) -> Result<(&str, PathBuf)> {
    let host = host(path).context("Invalid remote path")?;
    let relative = path.strip_prefix(server_key(host))?;
    ensure!(
        relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
            && !relative.as_os_str().as_encoded_bytes().contains(&0),
        "Invalid remote path"
    );
    #[cfg(unix)]
    let absolute = Path::new("/").join(relative);
    #[cfg(windows)]
    let absolute = PathBuf::from(format!(
        "/{}",
        relative
            .to_str()
            .context("Invalid remote path")?
            .replace('\\', "/")
    ));
    Ok((host, absolute))
}

pub fn display_path(path: &Path) -> String {
    if let Ok((host, path)) = address(path) {
        format!("ssh://{host}{}", path.display())
    } else {
        path.display().to_string()
    }
}

pub fn resolve(base: &Path, file: &Path) -> Result<PathBuf> {
    if !remote(base) {
        return Ok(base.join(file));
    }
    let root = server_key(host(base).context("Invalid remote path")?);
    let mut path = base.to_owned();
    for part in file.components() {
        match part {
            Component::Normal(name) => {
                ensure!(
                    Path::new(name).file_name() == Some(name),
                    "Invalid remote path"
                );
                path.push(name)
            }
            Component::RootDir => path.clone_from(&root),
            Component::ParentDir if path != root => {
                path.pop();
            }
            Component::CurDir => (),
            _ => anyhow::bail!("Invalid remote path"),
        }
    }
    Ok(path)
}

// A descriptor is shared between the foreground and background queues. A
// particular endpoint is serialized, but work on other hosts need not wait
// for its login dialog. No processes or worker threads exist at startup.
#[derive(Default)]
struct Connection {
    session: Option<sftp::Session>,
    blocked: bool,
    #[cfg(unix)]
    control: Option<tempfile::TempDir>,
}
type Slot = Arc<Mutex<Connection>>;

fn ssh_executable() -> PathBuf {
    #[cfg(windows)]
    if let Some(system) = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        let client = system.join("System32/OpenSSH/ssh.exe");
        if client.is_file() {
            return client;
        }
    }
    let name = if cfg!(windows) { "ssh.exe" } else { "ssh" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let cwd = std::env::current_dir().ok();
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute() && Some(p) != cwd.as_ref())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| {
            PathBuf::from(if cfg!(windows) {
                r"C:\Windows\System32\OpenSSH\ssh.exe"
            } else {
                "/usr/bin/ssh"
            })
        })
}

#[derive(Default, Clone)]
pub struct Workspace {
    pub(crate) paused: PausedFolders,
    pub(crate) paths: Option<crate::review::PathCache>,
    hosts: Arc<Mutex<HashMap<String, Slot>>>,
    prepare: Option<fn(&mut Command)>,
    disconnected: Option<Arc<dyn Fn(String) + Send + Sync>>,
}

/// A local resource policy, not a filesystem access control list. Snapshots
/// are cheap to pass to jobs and never mutate a shared SSH connection pool.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct PausedFolders(Arc<[PathBuf]>);

impl PausedFolders {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self(paths.into())
    }
    pub fn paths(&self) -> &[PathBuf] {
        &self.0
    }
    pub fn ancestor(&self, p: &Path) -> Option<&PathBuf> {
        self.0
            .iter()
            .filter(|r| p.starts_with(r))
            .min_by_key(|r| r.as_os_str().len())
    }
    pub fn blocks(&self, p: &Path) -> bool {
        self.0.iter().any(|r| p.starts_with(r))
    }
    pub fn intersects(&self, root: &Path) -> bool {
        self.0
            .iter()
            .any(|r| r.starts_with(root) || root.starts_with(r))
    }
}

impl Workspace {
    pub fn with_paths(mut self, paths: Option<crate::review::PathCache>) -> Self {
        self.paths = paths;
        self
    }
    pub fn excluding(&self, paused: PausedFolders) -> Self {
        Self {
            paused,
            ..self.clone()
        }
    }
    pub fn new(prepare: fn(&mut Command)) -> Self {
        Self {
            prepare: Some(prepare),
            ..Default::default()
        }
    }
    pub fn on_disconnect(&mut self, notify: impl Fn(String) + Send + Sync + 'static) {
        self.disconnected = Some(Arc::new(notify));
    }
    fn slot(&self, host: &str) -> Slot {
        self.hosts
            .lock()
            .unwrap()
            .entry(host.into())
            .or_default()
            .clone()
    }
    fn transport(&self) -> Command {
        // Do not search the workspace for an authentication helper or an
        // executable. Use the system client or an absolute PATH directory.
        let mut ssh = Command::new(ssh_executable());
        #[cfg(windows)]
        platform::background(&mut ssh);
        if let Some(prepare) = self.prepare {
            prepare(&mut ssh)
        }
        ssh
    }

    // Some SFTP servers defer all directory validation until READDIR.
    // Do not publish a workspace or a history record until the first listing
    // succeeds. Attach exactly that listing, avoiding a second network walk.
    fn initial_listing(
        session: &sftp::Session,
        endpoint: &Endpoint,
        token: &Cancel,
    ) -> Result<(PathBuf, Vec<Entry>)> {
        let dir = session.directory(endpoint.directory.as_deref(), token)?;
        // Paths returned by SFTP are absolute in the remote POSIX namespace,
        // even if this client requires a drive prefix for local absolute paths.
        ensure!(
            dir.as_os_str().as_encoded_bytes().starts_with(b"/"),
            "Invalid remote path"
        );
        let key = resolve(&server_key(&endpoint.authority()), &dir)?;
        let (_, normalized) = address(&key)?;
        let mut files = Vec::new();
        session.children(&normalized, token, |batch| files.extend(batch))?;
        files.sort_unstable_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.cmp(&b.name)));
        ensure!(!token.stopped(), "Cancelled");
        Ok((key, files))
    }

    /// Explicit connections alone may prompt the user. A failed login never
    /// replaces a working connection or records the requested directory.
    pub fn connect(
        &self,
        endpoint: &Endpoint,
        auth: Auth,
        token: &Cancel,
        prepare: impl FnOnce(&mut Command),
    ) -> Result<(PathBuf, Vec<Entry>)> {
        let server = endpoint.authority();
        let slot = self.slot(&server);
        let mut link = slot.lock().unwrap();
        ensure!(!token.stopped(), "Cancelled");
        if !link.session.as_mut().is_some_and(|s| s.available(&server)) {
            link.session = None;
            link.blocked = true;
            let mut command = self.transport();
            prepare(&mut command);
            #[cfg(unix)]
            let control = tempfile::Builder::new()
                .prefix("st-ssh-")
                .tempdir_in("/tmp")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(control.path(), fs::Permissions::from_mode(0o700))?;
                command
                    .arg("-oControlMaster=auto")
                    .arg("-oControlPersist=no")
                    .arg("-S")
                    .arg(control.path().join("ctl"));
            }
            ssh_destination(&mut command, &server, Some(auth), true)?;
            command.arg("sftp");
            let session = sftp::Session::connect(&server, command, token)?;
            let listing = Self::initial_listing(&session, endpoint, token)?;
            #[cfg(unix)]
            {
                link.control = Some(control);
            }
            link.session = Some(session);
            link.blocked = false;
            return Ok(listing);
        }
        Self::initial_listing(link.session.as_ref().unwrap(), endpoint, token)
    }
    pub fn disconnect(&self, server: &str) {
        let slot = self.slot(server);
        let mut link = slot.lock().unwrap();
        *link = Connection {
            blocked: true,
            ..Default::default()
        };
    }
    pub fn git_transport(&self, root: &Path) -> Result<Command> {
        let Some(server) = host(root) else {
            let mut git = Command::new("git");
            if let Some(prepare) = self.prepare {
                prepare(&mut git)
            }
            return Ok(git);
        };
        let slot = self.slot(server);
        let link = slot.lock().unwrap();
        ensure!(!link.blocked, "SSH disconnected");
        let cmd = self.transport();
        #[cfg(unix)]
        if let Some(dir) = &link.control {
            let mut shared = cmd;
            shared.arg("-S").arg(dir.path().join("ctl"));
            return Ok(shared);
        }
        Ok(cmd)
    }
    fn with_remote<T>(
        &mut self,
        key: &Path,
        token: &Cancel,
        op: impl FnOnce(&sftp::Session, &Path) -> Result<T>,
    ) -> Result<T> {
        let (host, path) = address(key)?;
        let slot = self.slot(host);
        let mut link = slot.lock().unwrap();
        ensure!(!token.stopped(), "Cancelled");
        ensure!(!link.blocked, "SSH disconnected");
        if link.session.as_mut().is_some_and(|s| !s.available(host)) {
            self.mark_lost(host, &mut link);
            anyhow::bail!("SSH disconnected")
        }
        if link.session.is_none() {
            let mut cmd = self.transport();
            ssh_destination(&mut cmd, host, None, true)?;
            cmd.arg("sftp");
            link.session = Some(sftp::Session::connect(host, cmd, token)?);
        }
        let result = op(link.session.as_ref().unwrap(), &path);
        // Permission errors, a missing file and a cancelled search do not
        // invalidate an authenticated transport.
        if result.is_err() && !link.session.as_mut().unwrap().available(host) {
            self.mark_lost(host, &mut link);
        }
        result
    }
    fn mark_lost(&self, server: &str, link: &mut Connection) {
        *link = Connection {
            blocked: true,
            ..Default::default()
        };
        if let Some(notify) = &self.disconnected {
            notify(server.into())
        }
    }

    pub fn children(
        &mut self,
        key: &Path,
        token: &Cancel,
        send: impl FnMut(Vec<Entry>),
    ) -> Result<()> {
        if !remote(key) {
            return children(key, token, send);
        }
        self.with_remote(key, token, |s, p| s.children(p, token, send))
    }

    pub fn load(&mut self, key: &Path, offset: u64, token: &Cancel) -> Result<Loaded> {
        if !remote(key) {
            return load(key, offset);
        }
        self.with_remote(key, token, |s, p| s.load(key, p, offset, token))
    }

    pub fn load_document(
        &mut self,
        key: &Path,
        token: &Cancel,
        trace: &dyn Fn(&Path, &violet_core::Rope) -> bool,
    ) -> Result<Loaded> {
        if remote(key) {
            self.load(key, 0, token)
        } else {
            crate::storage::load_document(key, trace)
        }
    }

    pub fn mutate(&mut self, change: &Mutation) -> Result<()> {
        if !remote(&change.path) {
            return change.local();
        }
        let token = Cancel::default();
        let dest = change.destination.as_deref().map(address).transpose()?;
        ensure!(
            dest.as_ref()
                .is_none_or(|(h, _)| Some(*h) == host(&change.path)),
            "Cannot move between hosts"
        );
        self.with_remote(&change.path, &token, |s, p| {
            if change.action == Action::CopyFile {
                let (_, destination) = dest.context("Missing copy destination")?;
                s.copy_file(p, destination, &token)
            } else {
                s.mutate(p, change.action, dest.map(|(_, p)| p))
            }
        })
    }

    pub fn fingerprint(&mut self, key: &Path) -> Result<Digest> {
        if !remote(key) {
            return fingerprint(key);
        }
        let token = Cancel::default();
        self.with_remote(key, &token, |s, p| s.fingerprint(p, &token))
    }

    pub fn bytes(&mut self, key: &Path, remaining: &mut u64, token: &Cancel) -> Result<Vec<u8>> {
        self.with_remote(key, token, |s, p| s.bytes(p, remaining, token, u64::MAX))?
            .context("Image too large")
    }

    pub(crate) fn search_bytes(
        &mut self,
        key: &Path,
        remaining: &mut u64,
        token: &Cancel,
    ) -> Result<Option<Vec<u8>>> {
        self.with_remote(key, token, |s, p| s.bytes(p, remaining, token, 4 << 20))
    }

    pub fn poll_tail(
        &mut self,
        key: &Path,
        old: Option<&Tail>,
        token: &Cancel,
    ) -> Result<Option<Tail>> {
        ensure!(!token.stopped(), "Cancelled");
        if !remote(key) {
            return Tail::local(key, old);
        }
        self.with_remote(key, token, |s, p| s.poll_tail(p, old, token))
    }

    pub fn save(
        &mut self,
        key: &Path,
        rope: &Rope,
        bom: bool,
        expected: Option<Digest>,
    ) -> Result<SaveOutcome> {
        if !remote(key) {
            return save(key, rope, bom, expected).map(SaveOutcome::Saved);
        }
        let previous = expected.context("Create the remote file first")?;
        let result = self.with_remote(key, &Cancel::default(), |s, p| {
            s.save(p, rope, bom, previous)
        })?;
        if matches!(result, SaveOutcome::Unknown(_))
            && let Some(server) = host(key)
        {
            self.mark_lost(server, &mut self.slot(server).lock().unwrap());
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_links_stay_on_their_host() -> Result<()> {
        let root = remote_root("ssh://me@lab/project/notes")?;
        for name in ["../file", "/project/file"] {
            assert_eq!(
                display_path(&resolve(&root, Path::new(name))?),
                "ssh://me@lab/project/file"
            );
        }
        for invalid in [
            "ssh://-oProxy/foo",
            "ssh://host name/dir",
            "ssh://user:password@host/",
            "ssh://lab/../other",
        ] {
            assert!(remote_root(invalid).is_err());
        }
        Ok(())
    }

    #[test]
    #[ignore = "run with the local SFTP latency fixture"]
    fn sftp_window() -> Result<()> {
        let dir = tempfile::tempdir_in("../../target")?;
        let path = dir.path().canonicalize()?.join("sample");
        let text = "hello 世界\n".repeat(330_000);
        fs::write(&path, &text)?;
        let token = Cancel::default();
        let mut command = Command::new("node");
        command.arg("../../benchmarks/sftp.mjs");
        let session = sftp::Session::connect("local", command, &token)?;
        for _ in 0..4 {
            let now = std::time::Instant::now();
            let file = session.load(&path, &path, 0, &token)?;
            println!("SFTP {} us", now.elapsed().as_micros());
            assert_eq!(file.rope, text);
            assert_eq!(file.hash, fingerprint(&path)?);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires VIOLET_TEST_SFTP pointing to a local OpenSSH sftp-server"]
    fn local_sftp() -> Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        let dir = tempfile::tempdir()?;
        let token = Cancel::default();
        let server = std::env::var_os("VIOLET_TEST_SFTP").context("Missing test server")?;
        let session = sftp::Session::connect("fixture", Command::new(server), &token)?;
        let mut ws = Workspace::default();
        ws.slot("fixture").lock().unwrap().session = Some(session);
        let root = remote_root(&format!("ssh://fixture{}", dir.path().display()))?;
        let key = root.join("a b.md");
        let path = dir.path().join("a b.md");
        ws.mutate(&Mutation::new(Action::NewFile, &root, "a b.md")?)?;
        fs::write(&path, "\u{feff}你好\r\n")?;
        let mut items = vec![];
        ws.children(&root, &token, |v| items.extend(v))?;
        assert_eq!(items[0].name, "a b.md");
        let mut f = ws.load(&key, 0, &token)?;
        assert!(f.bom && !f.readonly);
        f.rope.insert(0, &"中文".repeat(50000));
        let written = ws.save(&key, &f.rope, true, Some(f.hash))?;
        assert_eq!(written, SaveOutcome::Saved(fingerprint(&path)?));
        assert_eq!(ws.load(&key, 0, &token)?.rope, f.rope);
        let mut page = fs::File::create(dir.path().join("log"))?;
        page.set_len(1 << 30)?;
        page.seek(SeekFrom::Start(PAGE - 1))?;
        page.write_all("中".as_bytes())?;
        let loaded = ws.load(&root.join("log"), PAGE, &token)?;
        assert!(loaded.readonly && loaded.rope.char(0) == '中');
        let log = root.join("log");
        let tail = ws.poll_tail(&log, None, &token)?.unwrap();
        assert!(ws.poll_tail(&log, Some(&tail), &token)?.is_none());
        page.seek(SeekFrom::End(0))?;
        page.write_all("追加\n".as_bytes())?;
        let tail = ws.poll_tail(&log, Some(&tail), &token)?.unwrap();
        assert_eq!(tail.text, ws.poll_tail(&log, None, &token)?.unwrap().text);
        fs::write(dir.path().join("log"), "new")?;
        assert_eq!(
            ws.poll_tail(&log, Some(&tail), &token)?.unwrap().text,
            "new"
        );
        fs::write(dir.path().join(".gitignore"), "*.tmp\nlog\n")?;
        for name in ["src", "other"] {
            let subdir = dir.path().join(name);
            fs::create_dir(&subdir)?;
            fs::write(subdir.join("kept.tmp"), "match")?;
        }
        fs::write(dir.path().join("src/.gitignore"), "!kept.tmp\n")?;
        let mut hits = vec![];
        search_workspace(
            &mut ws,
            std::slice::from_ref(&root),
            "match",
            true,
            &token,
            |v| hits.extend(v),
        )?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, root.join("src/kept.tmp"));
        fs::write(&path, b"external")?;
        assert!(ws.save(&key, &f.rope, true, Some(f.hash)).is_err());
        assert_eq!(fs::read(&path)?, b"external");
        assert_eq!(fs::read_dir(dir.path())?.count(), 5);
        Ok(())
    }
}
