//! All filesystem mutations from the tree are single-entry, no-clobber operations.
use super::*;
use anyhow::Context;

fn valid_name(name: &str) -> bool {
    if name.trim().is_empty()
        || matches!(name, "." | "..")
        || name.contains(['/', '\0', '\n', '\r'])
    {
        return false;
    }
    #[cfg(windows)]
    {
        // Never let a file-tree operation turn into a drive-relative path,
        // alternate stream, device name or traversal outside the chosen folder.
        if name.ends_with([' ', '.'])
            || name.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
            || name.chars().any(|c| c.is_ascii_control())
        {
            return false;
        }
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if matches!(
            stem.as_str(),
            "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p).is_some_and(|n| {
                n.chars().count() == 1
                    && n.starts_with(['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'])
            })
        }) {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Action {
    NewFile,
    NewFolder,
    CopyFile,
    Rename,
    DeleteFile,
    DeleteFolder,
}

#[derive(Debug)]
pub struct Mutation {
    pub action: Action,
    pub path: PathBuf,
    pub destination: Option<PathBuf>,
}

impl Mutation {
    pub fn new(action: Action, base: &Path, name: &str) -> Result<Self> {
        use Action::*;
        let path = match action {
            DeleteFile | DeleteFolder => base.to_owned(),
            _ => {
                ensure!(valid_name(name), "Enter a single file or folder name");
                if matches!(action, Rename | CopyFile) {
                    let target = base.parent().context("No parent")?.join(name);
                    ensure!(target != base, "Name unchanged");
                    return Ok(Self {
                        action,
                        path: base.to_owned(),
                        destination: Some(target),
                    });
                }
                base.join(name)
            }
        };
        Ok(Self {
            action,
            path,
            destination: None,
        })
    }

    pub fn local(&self) -> Result<()> {
        match self.action {
            Action::NewFile => {
                fs::File::create_new(&self.path)?;
            }
            Action::NewFolder => fs::create_dir(&self.path)?,
            Action::CopyFile => {
                let dest = self
                    .destination
                    .as_ref()
                    .context("Missing copy destination")?;
                let meta = fs::symlink_metadata(&self.path)?;
                ensure!(
                    meta.file_type().is_file(),
                    "Only regular files can be duplicated"
                );
                let parent = dest.parent().context("No destination folder")?;
                let mut source = fs::File::open(&self.path)?;
                let mut staged = tempfile::NamedTempFile::new_in(parent)?;
                let copied = std::io::copy(&mut source, staged.as_file_mut())?;
                ensure!(copied == meta.len(), "Source changed while copying");
                staged.as_file().set_permissions(meta.permissions())?;
                staged.as_file().sync_all()?;
                staged.persist_noclobber(dest)?;
                platform::sync_dir(parent)?;
            }
            Action::Rename => platform::rename_new(
                &self.path,
                self.destination.as_ref().context("Missing destination")?,
            )?,
            Action::DeleteFile => fs::remove_file(&self.path)?,
            Action::DeleteFolder => fs::remove_dir(&self.path)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};

    #[test]
    #[cfg(windows)]
    fn windows_names_cannot_escape_the_tree() {
        let folder = Path::new(r"C:\Notes");
        for invalid in [
            r"..\elsewhere",
            r"C:root",
            r"\folder",
            r"\\host\share",
            "stream:second",
            "NUL.md",
            "com1",
            "Lpt9.log",
            "note. ",
            "foo.",
            "name?",
        ] {
            assert!(
                Mutation::new(NewFile, folder, invalid).is_err(),
                "{invalid}"
            );
            assert!(
                Mutation::new(Rename, &folder.join("a.md"), invalid).is_err(),
                "{invalid}"
            );
        }
        for valid in ["数学 笔记.md", "component.rs", "example.toml", "🪻.md"] {
            assert_eq!(
                Mutation::new(NewFile, folder, valid).unwrap().path,
                folder.join(valid)
            );
        }
    }

    #[test]
    fn tree_preserves_siblings_and_nonempty_directories() -> Result<()> {
        let sandbox = tempfile::tempdir()?;
        let root = sandbox.path();
        let file = root.join("notes");
        for name in ["../oops", "", ".", "..", "/oops", "a/b"] {
            assert!(Mutation::new(NewFile, root, name).is_err());
        }
        Mutation::new(NewFile, root, "notes")?.local()?;
        fs::write(&file, b"saved")?;
        Mutation::new(NewFolder, root, "folder")?.local()?;
        assert!(Mutation::new(NewFile, root, "notes")?.local().is_err());
        assert!(Mutation::new(Rename, &file, "folder")?.local().is_err());
        assert!(Mutation::new(DeleteFolder, root, "")?.local().is_err());
        Mutation::new(Rename, &file, "renamed")?.local()?;
        assert_eq!(fs::read(root.join("renamed"))?, b"saved");
        Mutation::new(CopyFile, &root.join("renamed"), "copy")?.local()?;
        assert_eq!(fs::read(root.join("copy"))?, b"saved");
        assert!(
            Mutation::new(CopyFile, &root.join("renamed"), "copy")?
                .local()
                .is_err()
        );
        assert!(
            Mutation::new(CopyFile, &root.join("folder"), "folder-copy")?
                .local()
                .is_err()
        );

        let remote = remote_root("ssh://fixture/project")?;
        let remote_copy = Mutation::new(CopyFile, &remote.join("notes.md"), "notes copy.md")?;
        assert_eq!(
            display_path(remote_copy.destination.as_deref().unwrap()),
            "ssh://fixture/project/notes copy.md"
        );
        Ok(())
    }
}
