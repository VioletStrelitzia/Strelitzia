//! Windows ReplaceFileW can move the destination before it promotes the
//! staged file. Give it an explicit, same-volume backup path. Keep the old
//! file if restoration is ambiguous, even when the caller drops the stage.
use super::{info, rename_new, wide};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_NORMAL, ReplaceFileW, SetFileAttributesW,
};

struct EmptyDir(PathBuf);

impl Drop for EmptyDir {
    fn drop(&mut self) {
        // Never recursively clean this directory: it may contain the only
        // intact original after a failed swap or a racing external write.
        let _ = fs::remove_dir(&self.0);
    }
}

fn id(path: &Path) -> io::Result<(u64, u64)> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("Expected a regular local file"));
    }
    Ok(info(&File::open(path)?, &meta)?.id)
}

fn guarded(path: &Path, swap: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing destination folder"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("Missing destination filename"))?;
    let before = id(path)?;
    let directory = EmptyDir(
        tempfile::Builder::new()
            .prefix(".violet-save-")
            .tempdir_in(parent)?
            .keep(),
    );
    let backup = directory.0.join(name);
    let retained = |msg: &str| {
        io::Error::other(format!(
            "{msg}. Check previous contents at {}",
            backup.display()
        ))
    };
    let result = swap(&backup);
    match id(&backup) {
        Ok(saved) if saved != before => return Err(retained("File identity changed during save")),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return result.and_then(|()| id(path).map(drop));
        }
        Err(e) => return Err(retained(&format!("Cannot verify previous file ({e})"))),
    }
    if let Err(error) = result {
        // No replacement flag. If another writer won the race, neither
        // their file nor the old one can be overwritten by this recovery.
        if rename_new(&backup, path).is_err() {
            return Err(retained(&format!("Replacement failed ({error})")));
        }
        return Err(error);
    }
    if id(path).is_err() {
        return Err(retained("Cannot confirm the new file"));
    }
    fs::remove_file(&backup).map_err(|_| retained("Saved, but could not remove backup"))
}

pub(crate) fn replace(file: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    let mut stage = file.into_temp_path();
    let (from, to) = (wide(&stage)?, wide(path)?);
    guarded(path, |backup| {
        let old = wide(backup)?;
        // SAFETY: NUL-terminated buffers outlive both synchronous API calls.
        // Keep ReplaceFile's standard metadata and ACL checks enabled.
        unsafe {
            if SetFileAttributesW(from.as_ptr(), FILE_ATTRIBUTE_NORMAL) == 0
                || ReplaceFileW(
                    to.as_ptr(),
                    from.as_ptr(),
                    old.as_ptr(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        stage.disable_cleanup(true);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn failed_promotion_restores_a_moved_original() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("原件.txt");
        fs::write(&path, b"prior")?;
        let result = guarded(&path, |old| {
            fs::rename(&path, old)?;
            Err(io::Error::other("injected failure after backup"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read(path)?, b"prior");
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }
    #[test]
    fn race_retains_both_files_and_names_the_recovery_path() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("文档.md");
        fs::write(&path, b"prior")?;
        let mut recovery = PathBuf::new();
        let error = guarded(&path, |old| {
            recovery = old.to_owned();
            fs::rename(&path, old)?;
            fs::write(&path, b"external")?;
            Err(io::Error::other("injected collision"))
        })
        .unwrap_err();
        assert!(error.to_string().contains(&*recovery.to_string_lossy()));
        assert_eq!(fs::read(recovery)?, b"prior");
        assert_eq!(fs::read(path)?, b"external");
        Ok(())
    }
    #[test]
    fn real_success_leaves_no_intermediate() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Violet 资料.md");
        fs::write(&path, b"before")?;
        let mut stage = tempfile::NamedTempFile::new_in(root.path())?;
        stage.write_all(b"after")?;
        stage.as_file().sync_all()?;
        replace(stage, &path)?;
        assert_eq!(fs::read(path)?, b"after");
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }
}
