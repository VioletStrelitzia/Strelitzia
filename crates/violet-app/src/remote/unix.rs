use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    time::Duration,
};

pub(super) struct Channel {
    dir: tempfile::TempDir,
    listener: UnixListener,
}

fn check_peer(stream: &UnixStream) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let mut cred = std::mem::MaybeUninit::<libc::ucred>::uninit();
        let mut n = size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: getsockopt fills a properly aligned ucred for this connected
        // socket. Only inspect it after the kernel returned the entire record.
        unsafe {
            if libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                cred.as_mut_ptr().cast(),
                &mut n,
            ) != 0
                || n as usize != size_of::<libc::ucred>()
                || cred.assume_init().uid != libc::geteuid()
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
    }
    Ok(())
}
impl Channel {
    pub(super) fn new(_: &str) -> io::Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("st-ask-")
            .tempdir_in("/tmp")?;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
        let listener = UnixListener::bind(dir.path().join("socket"))?;
        listener.set_nonblocking(true)?;
        Ok(Self { dir, listener })
    }
    pub(super) fn address(&self) -> OsString {
        self.dir.path().join("socket").into_os_string()
    }
    pub(super) fn accept(&mut self) -> io::Result<Option<UnixStream>> {
        match self.listener.accept() {
            Ok((stream, _)) => {
                check_peer(&stream)?;
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                Ok(Some(stream))
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }
}
pub(super) fn client(address: &OsStr) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(address)?;
    check_peer(&stream)?;
    stream.set_read_timeout(Some(Duration::from_secs(180)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    Ok(stream)
}
