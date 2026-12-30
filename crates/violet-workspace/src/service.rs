use super::*;
use anyhow::Context;
use std::path::Component;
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
        .context("Expected ssh://[user@]host/path")?;
    ensure!(
        valid_host(host) && !dir.contains('\0'),
        "Invalid SSH destination"
    );
    resolve(&Path::new(SSH).join(host), Path::new(dir))
}

fn valid_host(host: &str) -> bool {
    host.split('@').count() <= 2
        && host.split('@').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && !matches!(part, "." | "..")
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-+.".contains(&c))
        })
}

pub fn remote(path: &Path) -> bool {
    path.starts_with(SSH)
}

pub fn host(path: &Path) -> Option<&str> {
    path.strip_prefix(SSH)
        .ok()?
        .iter()
        .next()?
        .to_str()
        .filter(|s| valid_host(s))
}

pub(crate) fn address(path: &Path) -> Result<(&str, PathBuf)> {
    let host = host(path).context("Invalid remote path")?;
    let relative = path.strip_prefix(Path::new(SSH).join(host))?;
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
    let root = Path::new(SSH).join(host(base).context("Invalid remote path")?);
    let mut path = base.to_owned();
    for part in file.components() {
        match part {
            Component::Normal(name) => path.push(name),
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

#[derive(Default)]
pub struct Workspace {
    connection: Option<sftp::Session>,
    prepare: Option<fn(&mut Command)>,
}

impl Workspace {
    pub fn new(prepare: fn(&mut Command)) -> Self {
        Self {
            prepare: Some(prepare),
            ..Default::default()
        }
    }

    fn with_remote<T>(
        &mut self,
        key: &Path,
        token: &Cancel,
        op: impl FnOnce(&sftp::Session, &Path) -> Result<T>,
    ) -> Result<T> {
        ensure!(!token.stopped(), "Cancelled");
        let (host, path) = address(key)?;
        if !self.connection.as_mut().is_some_and(|s| s.available(host)) {
            self.connection = None;
            let mut ssh = Command::new("ssh");
            #[cfg(windows)]
            platform::background(&mut ssh);
            if let Some(prepare) = self.prepare {
                prepare(&mut ssh)
            }
            ssh.args([
                "-T",
                "-oBatchMode=yes",
                "-oConnectTimeout=10",
                "-s",
                "--",
                host,
                "sftp",
            ]);
            self.connection = Some(sftp::Session::connect(host, ssh, token)?);
        }
        let result = op(self.connection.as_ref().unwrap(), &path);
        if result.is_err() {
            self.connection = None;
        }
        result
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
        if matches!(result, SaveOutcome::Unknown(_)) {
            self.connection = None;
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
        let mut ws = Workspace {
            connection: Some(session),
            ..Workspace::default()
        };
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
