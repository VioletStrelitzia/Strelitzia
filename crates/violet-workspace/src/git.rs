//! Repository commands never go through the SFTP transport.
use super::*;
use anyhow::Context;
use std::{process::Stdio, time::Duration};
use tokio::io::AsyncReadExt;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Repo {
    pub root: PathBuf,
    pub branch: String,
    pub upstream: Option<String>,
    pub divergence: Option<(usize, usize)>,
    files: Vec<(PathBuf, String)>,
}
impl Repo {
    pub fn files(&self) -> &[(PathBuf, String)] {
        &self.files
    }
    pub fn status(&self, path: &Path) -> Option<&str> {
        let index = self
            .files
            .binary_search_by(|(file, _)| file.as_path().cmp(path))
            .ok()?;
        Some(&self.files[index].1)
    }
}
pub fn repo_root(p: &Path) -> Option<PathBuf> {
    p.ancestors()
        .find(|dir| {
            let entry = dir.join(".git");
            // Worktrees and submodules can use a gitfile instead of a directory.
            entry
                .metadata()
                .is_ok_and(|m| m.is_file() || (m.is_dir() && entry.join("HEAD").is_file()))
        })
        .map(Path::to_owned)
}
pub fn git(root: &Path) -> Result<Repo> {
    git_status(root, Command::new("git"))
}

pub fn git_status(root: &Path, git: Command) -> Result<Repo> {
    let bytes = git_output(root, git, "status --porcelain=v2 --branch -z")?;
    parse_status(root, &bytes)
}

fn parse_status(root: &Path, stdout: &[u8]) -> Result<Repo> {
    let mut repo = Repo {
        root: root.into(),
        ..Default::default()
    };
    let mut fields = stdout.split(|b| *b == 0);
    while let Some(item) = fields.next() {
        if let Some(head) = item.strip_prefix(b"# branch.head ") {
            repo.branch = String::from_utf8_lossy(head).into();
            continue;
        }
        if let Some(upstream) = item.strip_prefix(b"# branch.upstream ") {
            repo.upstream = Some(String::from_utf8_lossy(upstream).into_owned());
            continue;
        }
        if let Some(counts) = item.strip_prefix(b"# branch.ab +") {
            repo.divergence = std::str::from_utf8(counts).ok().and_then(|s| {
                let (ahead, behind) = s.split_once(" -")?;
                Some((ahead.parse().ok()?, behind.parse().ok()?))
            });
            continue;
        }
        let n = match item.first() {
            Some(b'1') => 9,
            Some(b'2') => 10,
            Some(b'u') => 11,
            Some(b'?') => 2,
            _ => continue,
        };
        let mut parts = item.splitn(n, |b| *b == b' ');
        parts.next();
        let state = if n == 2 {
            "?".into()
        } else {
            String::from_utf8_lossy(parts.next().unwrap_or_default()).replace('.', "")
        };
        if let Some(file) = parts.last() {
            #[cfg(unix)]
            let file = {
                use std::os::unix::ffi::OsStrExt;
                Path::new(std::ffi::OsStr::from_bytes(file))
            };
            #[cfg(windows)]
            let file = Path::new(std::str::from_utf8(file).context("Invalid Git path")?);
            ensure!(
                !file.as_os_str().is_empty()
                    && file
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_))),
                "Invalid Git path"
            );
            repo.files.push((root.join(file), state));
        }
        if n == 10 {
            fields.next();
        }
    }
    repo.files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(repo)
}

#[test]
fn upstream_counts_are_optional() {
    let status = parse_status(
        Path::new("/repo"),
        b"# branch.head main\0# branch.upstream origin/main\0# branch.ab +12 -3\0? new file\0",
    )
    .unwrap();
    assert_eq!(status.upstream.as_deref(), Some("origin/main"));
    assert_eq!(status.divergence, Some((12, 3)));
    assert_eq!(status.status(Path::new("/repo/new file")), Some("?"));
    assert_eq!(
        parse_status(Path::new("/repo"), b"# branch.head (detached)\0")
            .unwrap()
            .divergence,
        None
    );
}

mod history;
mod view;
pub use history::*;
pub use view::{GitView, PatchLine, patch_lines, read_view};

fn git_output(root: &Path, mut command: Command, options: &str) -> Result<Vec<u8>> {
    #[cfg(windows)]
    platform::background(&mut command);
    if remote(root) {
        let (host, dir) = service::address(root)?;
        let path = dir
            .to_str()
            .context("Git requires a UTF-8 workspace path")?;
        ensure!(!path.contains(['\r', '\n']), "Invalid Git path");
        let quoted = path.replace('\'', "'\\''");
        let script = format!(
            "cd '{quoted}' && test -e .git && exec git --no-optional-locks -c core.fsmonitor=false {options}"
        );
        command.args([
            "-T",
            "-oBatchMode=yes",
            "-oConnectTimeout=10",
            "--",
            host,
            &script,
        ]);
    } else {
        command
            .current_dir(root)
            .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
            .args(options.split_ascii_whitespace());
    }
    read_git_bytes(command)
}
fn read_git_bytes(mut command: Command) -> Result<Vec<u8>> {
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .stderr(Stdio::null());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut child = tokio::process::Command::from(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        tokio::time::timeout(Duration::from_secs(20), async {
            let mut bytes = Vec::new();
            child
                .stdout
                .take()
                .unwrap()
                .take((4 << 20) + 1)
                .read_to_end(&mut bytes)
                .await?;
            ensure!(bytes.len() <= 4 << 20, "Git output exceeds 4 MiB");
            ensure!(child.wait().await?.success(), "Git query failed");
            Ok(bytes)
        })
        .await?
    })
}
