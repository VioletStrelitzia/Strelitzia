//! Read-only repository inspections. User paths are literal argv entries.
use super::{Command, Path, Result, ensure, read_git_bytes, remote};
use anyhow::Context;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitView {
    Changes,
    Staged,
    Revision(String),
    Disk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchLine {
    pub target: Option<usize>,
    pub sign: u8,
}

pub fn patch_lines(text: &str) -> Vec<PatchLine> {
    let mut line = None;
    let mut remaining = 0usize;
    let mut marks = vec![];
    for item in text.lines() {
        if item.starts_with("@@ ") {
            let hunk = item
                .split_ascii_whitespace()
                .nth(2)
                .and_then(|s| s.strip_prefix('+'));
            let mut bounds = hunk.unwrap_or("").split(',');
            line = bounds
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .map(|n| n.max(1));
            remaining = bounds.next().map_or(1, |n| n.parse().unwrap_or(0));
            marks.push(PatchLine {
                target: line,
                sign: b'@',
            });
            continue;
        }
        let sign = item.as_bytes().first().copied().unwrap_or_default();
        if sign == b'\\' {
            marks.push(PatchLine {
                target: None,
                sign: 0,
            });
            continue;
        }
        if !matches!(sign, b'+' | b'-' | b' ') || remaining == 0 && sign != b'-' {
            line = None
        }
        marks.push(PatchLine {
            target: line,
            sign: if line.is_some() { sign } else { 0 },
        });
        if sign != b'-' && line.is_some() {
            line = line.and_then(|n| n.checked_add(1));
            remaining = remaining.saturating_sub(1);
        }
    }
    marks
}

pub fn read_view(root: &Path, file: &Path, view: &GitView) -> Result<String> {
    ensure!(
        !remote(root) && root.is_absolute() && file.is_absolute(),
        "Local file required"
    );
    let relative = file.strip_prefix(root)?;
    ensure!(
        relative
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
            && !relative.as_os_str().is_empty(),
        "Invalid Git path"
    );
    let mut git = Command::new("git");
    #[cfg(windows)]
    crate::platform::background(&mut git);
    git.current_dir(root).args([
        "--no-pager",
        "--no-optional-locks",
        "--literal-pathspecs",
        "-c",
        "core.fsmonitor=false",
    ]);
    match view {
        GitView::Revision(id) => {
            ensure!(
                matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid revision"
            );
            let mut target = std::ffi::OsString::from(format!("{id}:"));
            #[cfg(windows)]
            target.push(
                relative
                    .to_str()
                    .context("Invalid path")?
                    .replace('\\', "/"),
            );
            #[cfg(not(windows))]
            target.push(relative);
            git.args(["cat-file", "blob"]).arg(target);
        }
        GitView::Changes | GitView::Staged => {
            git.args([
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--unified=3",
            ]);
            if *view == GitView::Staged {
                git.arg("--cached");
            }
            git.arg("--").arg(relative);
        }
        GitView::Disk => anyhow::bail!("Use the current disk snapshot"),
    }
    let bytes = read_git_bytes(git)?;
    ensure!(!bytes.contains(&0), "Binary file");
    String::from_utf8(bytes).context("Invalid UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_worktree_index_and_history_are_distinct() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path();
        let git = |args: &[&str]| -> Result<String> {
            let r = Command::new("git")
                .current_dir(dir)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=disabled",
                ])
                .args(args)
                .output()?;
            ensure!(r.status.success(), "fixture command failed");
            Ok(String::from_utf8(r.stdout)?.trim().to_owned())
        };
        git(&["init", "-q"])?;
        let name = "- 中文 [a].md";
        let file = dir.join(name);
        std::fs::write(&file, "initial\n")?;
        git(&["add", "-A"])?;
        git(&["commit", "-qm", "base"])?;
        let id = git(&["rev-parse", "HEAD"])?;
        std::fs::write(&file, "staged\n")?;
        git(&["add", "-A"])?;
        std::fs::write(&file, "working\n")?;
        let diff = read_view(dir, &file, &GitView::Changes)?;
        assert!(diff.contains("-staged\n+working\n"));
        let marks = patch_lines(&diff);
        assert_eq!(marks.last().unwrap().target, Some(1));
        assert_eq!(marks.last().unwrap().sign, b'+');
        assert!(read_view(dir, &file, &GitView::Staged)?.contains("-initial\n+staged\n"));
        assert_eq!(read_view(dir, &file, &GitView::Revision(id))?, "initial\n");
        assert!(read_view(dir, &file, &GitView::Revision("HEAD".into())).is_err());
        assert!(read_view(dir, &dir.join("../outside"), &GitView::Changes).is_err());
        assert_eq!(std::fs::read_to_string(&file)?, "working\n");
        Ok(())
    }
}
