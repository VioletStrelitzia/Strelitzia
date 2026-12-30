//! A local-only named pipe. The DACL is for the actual token user (the
//! default owner of an elevated process can instead be the Administrators group).
use std::{
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING,
        INVALID_HANDLE_VALUE, LocalFree,
    },
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_ANONYMOUS,
        SECURITY_SQOS_PRESENT,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_NOWAIT,
            PIPE_REJECT_REMOTE_CLIENTS, PeekNamedPipe,
        },
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

const BASE: &str = r"\\.\pipe\Strelitzia-";
fn acl() -> io::Result<Vec<u16>> {
    // SAFETY: all handles/out-pointers are acquired by the matching APIs.
    // TokenUser and its variable length SID fit in this aligned buffer or
    // the call fails. Copy the null-terminated text before freeing it.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut info = [0usize; 128];
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenUser,
            info.as_mut_ptr().cast(),
            size_of_val(&info) as u32,
            &mut size,
        );
        let err = io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(err);
        }
        let mut raw = null_mut();
        if ConvertSidToStringSidW((*info.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut raw) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut out = "D:P(A;;GA;;;".encode_utf16().collect::<Vec<_>>();
        let mut p = raw;
        while *p != 0 {
            out.push(*p);
            p = p.add(1)
        }
        LocalFree(raw.cast());
        out.extend(")\0".encode_utf16());
        Ok(out)
    }
}
fn create(name: &OsStr, sddl: &[u16]) -> io::Result<File> {
    let name = name.encode_wide().chain([0]).collect::<Vec<_>>();
    // SAFETY: both strings include a trailing zero. CreateNamedPipe copies
    // the descriptor; release the descriptor once and let File own the handle.
    unsafe {
        let mut descriptor = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let attr = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let h = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS | PIPE_NOWAIT,
            1,
            16384,
            16384,
            0,
            &attr,
        );
        let error = io::Error::last_os_error();
        LocalFree(descriptor);
        if h == INVALID_HANDLE_VALUE {
            return Err(error);
        }
        Ok(File::from_raw_handle(h))
    }
}
pub(super) struct Channel {
    name: OsString,
    acl: Vec<u16>,
    pipe: Option<File>,
}
impl Channel {
    pub(super) fn new(nonce: &str) -> io::Result<Self> {
        let name = OsString::from(format!("{BASE}{nonce}"));
        let acl = acl()?;
        let pipe = Some(create(&name, &acl)?);
        Ok(Self { name, acl, pipe })
    }
    pub(super) fn address(&self) -> OsString {
        self.name.clone()
    }
    pub(super) fn accept(&mut self) -> io::Result<Option<Peer>> {
        if self.pipe.is_none() {
            self.pipe = Some(create(&self.name, &self.acl)?)
        }
        // SAFETY: synchronous handle, no OVERLAPPED pointer is required.
        let ok =
            unsafe { ConnectNamedPipe(self.pipe.as_ref().unwrap().as_raw_handle(), null_mut()) };
        if ok == 0 {
            let error = io::Error::last_os_error();
            match error.raw_os_error().map(|n| n as u32) {
                Some(ERROR_PIPE_LISTENING) => return Ok(None),
                Some(ERROR_PIPE_CONNECTED) => {}
                _ => return Err(error),
            }
        }
        Ok(self.pipe.take().map(Peer))
    }
}

pub(super) struct Peer(File);
impl Drop for Peer {
    fn drop(&mut self) {
        // SAFETY: only the server end is wrapped in Peer.
        unsafe {
            DisconnectNamedPipe(self.0.as_raw_handle());
        }
    }
}
impl Write for Peer {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Read for Peer {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let start = Instant::now();
        loop {
            let mut available = 0;
            // SAFETY: no data copied, only the byte count out-pointer is used.
            if unsafe {
                PeekNamedPipe(
                    self.0.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut available,
                    null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if available > 0 {
                return self.0.read(b);
            }
            if start.elapsed() >= Duration::from_secs(2) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(super::POLL)
        }
    }
}
pub(super) fn client(address: &OsStr) -> io::Result<File> {
    let name = address
        .to_str()
        .and_then(|s| s.strip_prefix(BASE))
        .ok_or(io::ErrorKind::InvalidData)?;
    if name.len() != 48 || !name.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    for _ in 0..40 {
        match OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS)
            .open(address)
        {
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    || e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) =>
            {
                std::thread::sleep(super::POLL)
            }
            result => return result,
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}
