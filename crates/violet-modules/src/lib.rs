//! Release-pinned native extensions and declarative language runners. No discovery by PATH,
//! current directory, project configuration or platform library search paths.
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::{
    ffi::c_void,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use tempfile::NamedTempFile;

pub const VERSION: u32 = 1;
pub const LIMIT: u64 = 32 << 20;

pub mod runners;
pub use runners::Kind;

#[repr(C)]
pub struct Header {
    pub abi: u32,
    pub kind: u32,
    pub size: usize,
}
impl Header {
    pub const fn of<T>(kind: Kind) -> Self {
        Self {
            abi: VERSION,
            kind: kind as u32,
            size: size_of::<T>(),
        }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Bytes {
    data: *const u8,
    len: usize,
}
impl Bytes {
    pub fn borrow(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr(),
            len: bytes.len(),
        }
    }
    /// # Safety
    /// The creator keeps the immutable slice alive for the entire call.
    pub unsafe fn slice<'a>(self) -> &'a [u8] {
        // SAFETY: caller contract, including non-null dangling ptr for empty slices.
        unsafe { std::slice::from_raw_parts(self.data, self.len) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Missing,
    Installed,
    Disabled,
    Disabling,
    Active,
    Retiring,
    Unavailable,
}

struct Active {
    _library: Library,
    // Keep the verified file open. Linux must not reuse this descriptor
    // while dlopen can still associate its name with a previously loaded image.
    _file: File,
    entry: unsafe extern "C" fn() -> *const c_void,
}
struct Slot {
    kind: Kind,
    expected: blake3::Hash,
    path: PathBuf,
    active: OnceLock<Active>,
    gate: Mutex<()>,
}
static REGISTRY: OnceLock<Vec<Slot>> = OnceLock::new();
static STATE: OnceLock<PathBuf> = OnceLock::new();
static RUNNERS: OnceLock<Vec<Slot>> = OnceLock::new();

fn verified(path: &Path, hash: blake3::Hash) -> Result<Vec<u8>> {
    let mut f = open_regular(path)?;
    let mut data = Vec::new();
    Read::by_ref(&mut f)
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 <= LIMIT && blake3::hash(&data) == hash,
        "Wrong module, version or platform"
    );
    Ok(data)
}
fn open_regular(path: &Path) -> Result<File> {
    ensure!(
        path.is_absolute() && path.symlink_metadata()?.is_file(),
        "Choose a regular local module file"
    );
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1);
    }
    let f = opts.open(path)?;
    let meta = f.metadata()?;
    ensure!(
        meta.is_file() && (1..=LIMIT).contains(&meta.len()),
        "Invalid module length"
    );
    Ok(f)
}

impl Slot {
    fn new(base: &Path, kind: Kind, expected: blake3::Hash) -> Self {
        let path = base.join(format!(
            "{}-{}.{}",
            kind.name(),
            expected,
            std::env::consts::DLL_EXTENSION
        ));
        Self {
            kind,
            path,
            expected,
            active: OnceLock::new(),
            gate: Mutex::new(()),
        }
    }
    fn marker(&self) -> PathBuf {
        self.path.with_extension("retire")
    }
    fn disabled(&self) -> PathBuf {
        self.path.with_extension("disabled")
    }
    fn remove(&self) -> Result<()> {
        for path in [&self.path, &self.disabled(), &self.marker()] {
            match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Ok(m) => ensure!(m.is_file(), "Invalid module path"),
                Err(e) => return Err(e.into()),
            }
            fs::remove_file(path)?;
        }
        Ok(())
    }
    fn status(&self) -> Status {
        if self.marker().is_file() {
            Status::Retiring
        } else if self.disabled().is_file() && self.path.is_file() {
            if self.active.get().is_some() {
                Status::Disabling
            } else {
                Status::Disabled
            }
        } else if self.active.get().is_some() {
            Status::Active
        } else if self.path.is_file() {
            Status::Installed
        } else {
            Status::Missing
        }
    }
    fn install(&self, path: &Path) -> Result<()> {
        let data = verified(path, self.expected)?;
        self.install_bytes(&data)
    }
    fn install_bytes(&self, data: &[u8]) -> Result<()> {
        let _lock = self
            .gate
            .lock()
            .map_err(|_| anyhow::anyhow!("Module busy"))?;
        let dir = self.path.parent().unwrap();
        ensure!(dir.is_absolute(), "Absolute state directory required");
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        ensure!(dir.symlink_metadata()?.is_dir(), "Invalid module directory");
        if self.active.get().is_none() {
            let mut temp = NamedTempFile::new_in(dir)?;
            temp.write_all(data)?;
            temp.as_file().sync_all()?;
            temp.persist(&self.path)?;
        }
        for p in [self.marker(), self.disabled()] {
            if p.is_file() {
                fs::remove_file(p)?;
            }
        }
        Ok(())
    }
    fn enable(&self, enabled: bool) -> Result<()> {
        let _lock = self
            .gate
            .lock()
            .map_err(|_| anyhow::anyhow!("Module busy"))?;
        ensure!(!self.marker().exists(), "Module scheduled for removal");
        let marker = self.disabled();
        if enabled {
            // Never promote a different image that appeared while disabled.
            verified(&self.path, self.expected)?;
            if marker.is_file() {
                fs::remove_file(marker)?;
            }
        } else {
            ensure!(
                self.path.symlink_metadata()?.is_file(),
                "Invalid module path"
            );
            if !marker.is_file() {
                File::create_new(marker)?.sync_all()?;
            }
        }
        Ok(())
    }
    fn retire(&self) -> Result<()> {
        let _lock = self
            .gate
            .lock()
            .map_err(|_| anyhow::anyhow!("Module busy"))?;
        if self.active.get().is_some() {
            if !self.marker().exists() {
                File::create_new(self.marker())?.sync_all()?;
            }
            Ok(())
        } else {
            self.remove()
        }
    }
    fn checked(&self) -> Result<&Active> {
        ensure!(self.kind.runner().is_none(), "Not a native module");
        if let Some(active) = self.active.get() {
            return Ok(active);
        }
        let _lock = self
            .gate
            .lock()
            .map_err(|_| anyhow::anyhow!("Module busy"))?;
        if let Some(active) = self.active.get() {
            return Ok(active);
        }
        ensure!(!self.marker().exists(), "Module scheduled for removal");
        ensure!(!self.disabled().exists(), "Module is disabled");
        let mut file =
            open_regular(&self.path).context("Install the matching offline module first")?;
        let mut h = blake3::Hasher::new();
        std::io::copy(&mut Read::by_ref(&mut file).take(LIMIT + 1), &mut h)?;
        ensure!(h.finalize() == self.expected, "Module digest mismatch");
        // SAFETY: the build embeds the exact hash of this platform's module.
        // Loading never precedes verification, including on subsequent launches.
        #[cfg(target_os = "linux")]
        let library = unsafe {
            use std::os::fd::AsRawFd;
            Library::new(format!("/proc/self/fd/{}", file.as_raw_fd()))?
        };
        #[cfg(windows)]
        let library: Library = unsafe {
            use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
            Library::load_with_flags(&self.path, LOAD_LIBRARY_SEARCH_SYSTEM32)?.into()
        };
        #[cfg(not(any(windows, target_os = "linux")))]
        let library = unsafe { Library::new(&self.path)? };
        // SAFETY: pinned module exports this signature and is never unmapped.
        let entry = unsafe {
            *library.get::<unsafe extern "C" fn() -> *const c_void>(b"violet_module_v1\0")?
        };
        let ptr = unsafe { entry() };
        ensure!(!ptr.is_null(), "No module API");
        let header = unsafe { &*ptr.cast::<Header>() };
        ensure!(
            header.abi == VERSION && header.kind == self.kind as u32,
            "Incompatible module ABI"
        );
        Ok(self.active.get_or_init(|| Active {
            _library: library,
            _file: file,
            entry,
        }))
    }
}

pub fn init(state: &Path, hashes: [Option<&str>; 2]) {
    REGISTRY.get_or_init(|| {
        // Do not resolve state relative to the workspace, even if a caller
        // supplied a malformed XDG_STATE_HOME or LOCALAPPDATA.
        if !state.is_absolute() {
            return Vec::new();
        }
        let _ = STATE.set(state.join("modules").join("runners"));
        let base = state.join("modules").join(env!("CARGO_PKG_VERSION"));
        [Kind::Trajectory, Kind::Ssh]
            .into_iter()
            .zip(hashes)
            .filter_map(|(kind, hash)| {
                let s = Slot::new(&base, kind, blake3::Hash::from_hex(hash?).ok()?);
                if s.marker().is_file() {
                    let _ = s.remove();
                }
                Some(s)
            })
            .collect()
    });
}
fn slot(kind: Kind) -> Result<&'static Slot> {
    if kind.runner().is_some() {
        let base = STATE.get().context("Absolute state directory required")?;
        return RUNNERS
            .get_or_init(|| {
                runners::CATALOG
                    .iter()
                    .map(|runner| {
                        let mut slot = Slot::new(base, runner.kind, blake3::hash(runner.package));
                        slot.path.set_extension("vmod");
                        slot
                    })
                    .collect()
            })
            .iter()
            .find(|s| s.kind == kind)
            .context("Unknown runner");
    }
    REGISTRY
        .get()
        .and_then(|r| r.iter().find(|s| s.kind == kind))
        .context("Build has no matching offline modules")
}
/// Identify an explicit local package by its contents, never by an extension,
/// version string, or a library entry point. Installation verifies it again.
pub fn identify(path: &Path) -> Result<Kind> {
    let mut f = open_regular(path)?;
    let mut hash = blake3::Hasher::new();
    let n = std::io::copy(&mut Read::by_ref(&mut f).take(LIMIT + 1), &mut hash)?;
    ensure!(n <= LIMIT, "Invalid module length");
    let digest = hash.finalize();
    [Kind::Ssh, Kind::Trajectory]
        .into_iter()
        .chain(runners::CATALOG.iter().map(|r| r.kind))
        .find(|&kind| slot(kind).is_ok_and(|s| s.expected == digest))
        .context("Wrong module, version or platform")
}

pub fn status(kind: Kind) -> Status {
    slot(kind).map_or(Status::Unavailable, Slot::status)
}
pub fn install(kind: Kind, path: &Path) -> Result<()> {
    let s = slot(kind)?;
    s.install(path)?;
    if kind.runner().is_none() {
        s.checked()?;
    }
    Ok(())
}
pub fn set_enabled(kind: Kind, enabled: bool) -> Result<()> {
    let s = slot(kind)?;
    s.enable(enabled)?;
    if enabled
        && kind.runner().is_none()
        && let Err(error) = s.checked()
    {
        s.enable(false)?;
        return Err(error);
    }
    Ok(())
}

/// Explicit diagnostics only. Rendering the settings panel must not rehash
/// the library every frame.
pub fn verify_installed(kind: Kind) -> Result<()> {
    let s = slot(kind)?;
    verified(&s.path, s.expected).map(drop)
}
pub fn uninstall(kind: Kind) -> Result<()> {
    slot(kind)?.retire()
}

/// # Safety
/// T must be the repr(C) v1 table for this Kind, with Header as the first field.
pub unsafe fn api<T>(kind: Kind) -> Result<&'static T> {
    let active = slot(kind)?.checked()?;
    // SAFETY: the verified export returns a static table. Slot owns its library.
    let ptr = unsafe { (active.entry)() };
    ensure!(
        unsafe { (*ptr.cast::<Header>()).size } == size_of::<T>(),
        "Invalid module size"
    );
    Ok(unsafe { &*ptr.cast::<T>() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_matching_content_can_be_staged_and_removed() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("test.vmod");
        let slot = Slot::new(
            &tmp.path().join("modules"),
            Kind::Ssh,
            blake3::hash(b"known"),
        );
        fs::write(&file, b"wrong")?;
        assert!(slot.install(&file).is_err());
        assert!(slot.status() == Status::Missing);
        fs::write(&file, b"known")?;
        slot.install(&file)?;
        fs::write(&file, b"changed")?;
        assert!(slot.install(&file).is_err());
        assert_eq!(fs::read(&slot.path)?, b"known");
        slot.enable(false)?;
        assert!(slot.status() == Status::Disabled);
        assert!(slot.checked().is_err());
        slot.enable(true)?;
        assert!(slot.status() == Status::Installed);
        slot.enable(false)?;
        fs::write(&slot.path, b"tampered")?;
        assert!(slot.enable(true).is_err());
        assert!(slot.status() == Status::Disabled);
        assert!(slot.checked().is_err());
        slot.retire()?;
        assert!(slot.status() == Status::Missing);
        Ok(())
    }
}
