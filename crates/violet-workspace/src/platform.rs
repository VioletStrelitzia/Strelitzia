//! Host filesystem operations. Keep platform path encodings out of SFTP and
//! use the open file's identity when checking aliases and log rotation.
use std::{
    ffi::OsString,
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[cfg(windows)]
pub use dunce::canonicalize;
#[cfg(unix)]
pub use std::fs::canonicalize;

/// StorageFile::GetFileFromPathAsync rejects forward slashes, even in an
/// absolute path that Win32 can already read. Preserve UNC and UTF-16 data.
#[cfg(windows)]
pub fn winrt_path(path: &Path) -> std::borrow::Cow<'_, std::ffi::OsStr> {
    use std::{borrow::Cow, os::windows::ffi::OsStringExt};
    let raw = path.as_os_str();
    if !raw.as_encoded_bytes().contains(&b'/') {
        return Cow::Borrowed(raw);
    }
    let mut units = raw.encode_wide().collect::<Vec<_>>();
    for unit in &mut units {
        if *unit == b'/' as u16 {
            *unit = b'\\' as u16;
        }
    }
    Cow::Owned(OsString::from_wide(&units))
}

#[cfg(all(test, windows))]
#[test]
fn mixed_winrt_paths_preserve_unc_and_normal_paths_are_borrowed() {
    let native = Path::new(r"\\server\share\书 库\sample.pdf");
    let mixed = Path::new(r"\\server\share/书 库/sample.pdf");
    assert!(matches!(winrt_path(native), std::borrow::Cow::Borrowed(_)));
    assert_eq!(&*winrt_path(mixed), native.as_os_str());
}

#[cfg(windows)]
pub(crate) fn background(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

pub(crate) struct FileInfo {
    pub id: (u64, u64),
    pub links: u64,
}

#[cfg(unix)]
pub(crate) fn info(_: &File, meta: &Metadata) -> io::Result<FileInfo> {
    Ok(FileInfo {
        id: (meta.dev(), meta.ino()),
        links: meta.nlink(),
    })
}

#[cfg(windows)]
pub(crate) fn info(file: &File, _: &Metadata) -> io::Result<FileInfo> {
    let mut data = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file owns a live handle and data is writable for this call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut data) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(FileInfo {
        id: (
            data.dwVolumeSerialNumber.into(),
            (u64::from(data.nFileIndexHigh) << 32) | u64::from(data.nFileIndexLow),
        ),
        links: data.nNumberOfLinks.into(),
    })
}

pub fn is_running_binary(path: &Path, meta: &Metadata) -> bool {
    static EXE: LazyLock<Option<(u64, (u64, u64))>> = LazyLock::new(|| {
        let file = File::open(std::env::current_exe().ok()?).ok()?;
        let meta = file.metadata().ok()?;
        Some((meta.len(), info(&file, &meta).ok()?.id))
    });
    let Some((length, id)) = *EXE else {
        return false;
    };
    if meta.len() != length || !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        let _ = path;
        id == (meta.dev(), meta.ino())
    }
    #[cfg(windows)]
    {
        File::open(path)
            .and_then(|f| info(&f, meta))
            .is_ok_and(|f| f.id == id)
    }
}

pub fn private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)
}

#[cfg(unix)]
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

// Windows does not expose directory fsync through File. The caller flushes
// the staged file before publishing it in the same directory.
#[cfg(windows)]
pub(crate) fn sync_dir(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut buf: Vec<_> = path.as_os_str().encode_wide().collect();
    if buf.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    buf.push(0);
    Ok(buf)
}

#[cfg(windows)]
pub(crate) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both buffers are NUL-terminated. No REPLACE_EXISTING flag.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}

#[cfg(windows)]
mod replace;
#[cfg(windows)]
pub(crate) use replace::replace;

#[cfg(unix)]
pub(crate) fn replace(file: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    file.persist(path)?;
    Ok(())
}

pub(crate) fn os_name(bytes: Vec<u8>) -> anyhow::Result<OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(OsString::from_vec(bytes))
    }
    #[cfg(windows)]
    {
        Ok(String::from_utf8(bytes)?.into())
    }
}

/// Compiled into trials, so double-clicks, helper processes and CLI launches
/// agree on the session, module, settings and recovery namespace.
pub const fn profile_dir() -> &'static str {
    if cfg!(feature = "native-profile") {
        "violet-md-native"
    } else if cfg!(feature = "trial-profile") {
        "violet-md-reference"
    } else if cfg!(windows) {
        "Violet"
    } else {
        "violet"
    }
}

#[cfg(windows)]
fn user_folder(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            std::env::home_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join(fallback)
        })
        .join(profile_dir())
}

pub fn state_dir() -> PathBuf {
    #[cfg(windows)]
    {
        user_folder("LOCALAPPDATA", "AppData/Local").join("State")
    }
    #[cfg(unix)]
    {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/state")
            })
            .join(profile_dir())
    }
}

pub fn config_path() -> PathBuf {
    #[cfg(windows)]
    {
        user_folder("APPDATA", "AppData/Roaming").join("settings.toml")
    }
    #[cfg(unix)]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            })
            .join(profile_dir())
            .join("settings.toml")
    }
}
