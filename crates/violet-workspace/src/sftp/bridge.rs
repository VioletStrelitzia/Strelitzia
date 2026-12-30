//! Synchronous C ABI. Each side keeps ownership of its buffers and handles.
//! A remote worker owns the module session for its existing idle lifetime.
use super::*;
use anyhow::Context;
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
};
use violet_modules::{Bytes, Header, Kind};

// The bridge transports these launch parameters only. SSH prompts and
// credentials never traverse the module ABI.
const PROMPT_ENV: [&str; 4] = [
    "SSH_ASKPASS",
    "SSH_ASKPASS_REQUIRE",
    "STRELITZIA_ASKPASS_CHANNEL",
    "STRELITZIA_ASKPASS_TICKET",
];
#[repr(C)]
struct Api {
    header: Header,
    invoke: unsafe extern "C" fn(*mut Call) -> u8,
    close: unsafe extern "C" fn(*mut c_void),
}

#[repr(u32)]
#[derive(Clone, Copy)]
#[cfg_attr(feature = "module-export", allow(dead_code))] // Constructed in the host.
enum Op {
    Open,
    Alive,
    Metadata,
    Read,
    Write,
    Children,
    Mutate,
    Copy,
    Directory,
}

#[repr(C)]
struct Port {
    context: *mut c_void,
    pull: unsafe extern "C" fn(*mut c_void, *mut u8, usize) -> isize,
}
impl Read for Port {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe { (self.pull)(self.context, buf.as_mut_ptr(), buf.len()) };
        if n < 0 || n as usize > buf.len() {
            Err(io::Error::other("Transfer failed"))
        } else {
            Ok(n as usize)
        }
    }
}
unsafe extern "C" fn pull(ctx: *mut c_void, buf: *mut u8, len: usize) -> isize {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: only the origin library interprets the opaque pointer.
        // Caller owns 'buf' exclusively for the duration of the callback.
        if ctx.is_null() || len > 1 << 20 {
            return -1;
        }
        let source = unsafe { &mut *ctx.cast::<&mut dyn Read>() };
        let slice = unsafe { std::slice::from_raw_parts_mut(buf, len) };
        source.read(slice).map_or(-1, |n| n as isize)
    }))
    .unwrap_or(-1)
}
fn stream(r: &mut &mut dyn Read) -> Port {
    Port {
        context: std::ptr::from_mut(r).cast(),
        pull,
    }
}

#[repr(C)]
struct Call {
    op: Op,
    handle: *mut c_void,
    path: Bytes,
    extra: Bytes,
    first: u64,
    last: u64,
    flags: u32,
    action: Action,
    digest: Digest,
    stop_ctx: *const c_void,
    stopped: unsafe extern "C" fn(*const c_void) -> u8,
    context: *mut c_void,
    receive: unsafe extern "C" fn(*mut c_void, *mut Port) -> u8,
    entry: unsafe extern "C" fn(*mut c_void, Bytes, u8),
    input: Port,
    error: [u8; 768],
}

#[cfg(feature = "module-export")]
mod provider {
    use super::*;

    struct Poll(*const c_void, unsafe extern "C" fn(*const c_void) -> u8);
    impl Stop for Poll {
        fn stopped(&self) -> bool {
            unsafe { (self.1)(self.0) != 0 }
        }
    }

    unsafe extern "C" fn close(p: *mut c_void) {
        // SAFETY: the host destroys each session exactly once after all calls.
        let _ = catch_unwind(|| drop(unsafe { Box::from_raw(p.cast::<Session>()) }));
    }
    unsafe extern "C" fn invoke(raw: *mut Call) -> u8 {
        // SAFETY: a call is scoped to one worker. The host owns the call
        // record and the two paths, the library owns the connection.
        let req = unsafe { &mut *raw };
        match catch_unwind(AssertUnwindSafe(|| execute(req))) {
            Ok(Ok(())) => 1,
            result => {
                let message = match result {
                    Ok(Err(e)) => e.to_string(),
                    _ => "Remote worker failed".into(),
                };
                let n = message.len().min(req.error.len() - 1);
                req.error[..n].copy_from_slice(&message.as_bytes()[..n]);
                0
            }
        }
    }
    fn execute(req: &mut Call) -> Result<()> {
        let stop = Poll(req.stop_ctx, req.stopped);
        let bytes = unsafe { req.path.slice() };
        let extra = unsafe { req.extra.slice() };
        if matches!(req.op, Op::Open) {
            let host = std::str::from_utf8(bytes)?;
            let mut args = extra.split(|b| *b == 0);
            let mut cmd = Command::new(platform::os_name(
                args.next().context("No transport")?.to_vec(),
            )?);
            for arg in args.by_ref().take(usize::try_from(req.first)?) {
                cmd.arg(platform::os_name(arg.to_vec())?);
            }
            if req.flags & 2 != 0 {
                for name in PROMPT_ENV {
                    let value = args.next().context("Missing SSH prompt channel")?;
                    cmd.env(name, platform::os_name(value.to_vec())?);
                }
            }
            ensure!(args.next().is_none(), "Unexpected SSH arguments");
            #[cfg(windows)]
            platform::background(&mut cmd);
            #[cfg(target_os = "linux")]
            if req.flags & 1 == 1 {
                for name in [
                    "VIOLET_GPU",
                    "__EGL_VENDOR_LIBRARY_FILENAMES",
                    "VK_LOADER_DRIVERS_SELECT",
                ] {
                    cmd.env_remove(name);
                }
            }
            let s = Session::connect(host, cmd, &stop)?;
            req.handle = Box::into_raw(Box::new(s)).cast();
            return Ok(());
        }
        ensure!(!req.handle.is_null(), "Closed session");
        let s = unsafe { &mut *req.handle.cast::<Session>() };
        let path = PathBuf::from(platform::os_name(bytes.to_vec())?);
        match req.op {
            Op::Open => unreachable!(),
            Op::Directory => {
                let dir = s.directory(
                    if bytes.is_empty() {
                        None
                    } else {
                        Some(std::str::from_utf8(bytes)?)
                    },
                    &stop,
                )?;
                unsafe {
                    (req.entry)(
                        req.context,
                        Bytes::borrow(dir.as_os_str().as_encoded_bytes()),
                        1,
                    )
                };
            }
            Op::Alive => req.flags = u32::from(s.available(std::str::from_utf8(bytes)?)),
            Op::Metadata => {
                let info = s.stat(&path, &stop)?;
                req.first = info.size;
                req.last = info.mtime.map_or(u64::MAX, u64::from);
                req.flags = u32::from(info.readonly);
            }
            Op::Read => s.read(&path, req.first..req.last, &stop, |mut reader| {
                let mut port = stream(&mut reader);
                ensure!(
                    unsafe { (req.receive)(req.context, &mut port) } != 0,
                    "Read was interrupted"
                );
                Ok(())
            })?,
            Op::Children => s.children(&path, &stop, |batch| {
                for f in batch {
                    unsafe {
                        (req.entry)(
                            req.context,
                            Bytes::borrow(f.name.as_encoded_bytes()),
                            u8::from(f.dir),
                        )
                    }
                }
            })?,
            Op::Mutate => {
                let to = (!extra.is_empty())
                    .then(|| platform::os_name(extra.to_vec()).map(PathBuf::from))
                    .transpose()?;
                s.mutate(&path, req.action, to)?;
            }
            Op::Copy => s.copy_file(&path, platform::os_name(extra.to_vec())?.into(), &stop)?,
            Op::Write => match s.save_from(&path, &mut req.input, req.digest)? {
                SaveOutcome::Saved(hash) => {
                    req.digest = hash;
                    req.flags = 0;
                }
                SaveOutcome::Unknown(hash) => {
                    req.digest = hash;
                    req.flags = 1;
                }
            },
        }
        Ok(())
    }
    static API: Api = Api {
        header: Header::of::<Api>(Kind::Ssh),
        invoke,
        close,
    };
    pub fn module_api() -> *const c_void {
        fn movable<T: Send>() {}
        movable::<Session>();
        (&API as *const Api).cast()
    }
}
#[cfg(feature = "module-export")]
pub use provider::module_api;

#[cfg(not(feature = "ssh"))]
mod client {
    use super::*;
    pub(crate) struct Session {
        api: &'static Api,
        handle: *mut c_void,
    }
    // SAFETY: the only supported provider owns a movable Session (asserted
    // below on export). The host holds the per-endpoint lock for each call.
    // Callback pointers are borrowed only during the synchronous invocation.
    unsafe impl Send for Session {}
    impl Drop for Session {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe { (self.api.close)(self.handle) }
            }
        }
    }
    unsafe extern "C" fn stopped(ctx: *const c_void) -> u8 {
        if ctx.is_null() {
            return 0;
        }
        // SAFETY: scoped pointer to the host's borrowed cancellation interface.
        let flag = unsafe { &*ctx.cast::<&dyn Stop>() };
        flag.stopped() as u8
    }
    unsafe extern "C" fn add(ctx: *mut c_void, name: Bytes, dir: u8) {
        if ctx.is_null() {
            return;
        }
        let items = unsafe { &mut *ctx.cast::<Vec<Entry>>() };
        if let Ok(name) = platform::os_name(unsafe { name.slice() }.to_vec()) {
            items.push(Entry {
                name,
                dir: dir != 0,
            })
        }
    }
    unsafe extern "C" fn receive(ctx: *mut c_void, stream: *mut Port) -> u8 {
        if ctx.is_null() {
            return 0;
        }
        catch_unwind(AssertUnwindSafe(|| {
            let f = unsafe { &mut *ctx.cast::<&mut dyn FnMut(&mut dyn Read) -> bool>() };
            f(unsafe { &mut *stream }) as u8
        }))
        .unwrap_or(0)
    }
    impl Session {
        fn call(&self, op: Op, path: &Path) -> Call {
            Call {
                op,
                handle: self.handle,
                path: Bytes::borrow(path.as_os_str().as_encoded_bytes()),
                extra: Bytes::borrow(&[]),
                first: 0,
                last: 0,
                flags: 0,
                action: Action::NewFile,
                digest: [0; 32],
                error: [0; 768],
                stopped,
                stop_ctx: std::ptr::null(),
                context: std::ptr::null_mut(),
                receive,
                entry: add,
                input: Port {
                    context: std::ptr::null_mut(),
                    pull,
                },
            }
        }
        fn invoke(&self, req: &mut Call, token: &dyn Stop) -> Result<()> {
            req.stop_ctx = std::ptr::from_ref(&token).cast();
            // SAFETY: the module may borrow argument, callback and stream
            // storage only for this synchronous call. No untrusted libraries.
            let ok = unsafe { (self.api.invoke)(req) } != 0;
            req.stop_ctx = std::ptr::null();
            if !ok {
                let n = req
                    .error
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(req.error.len());
                anyhow::bail!("{}", String::from_utf8_lossy(&req.error[..n]))
            }
            Ok(())
        }
        pub fn connect(host: &str, command: Command, token: &dyn Stop) -> Result<Self> {
            let api = unsafe { violet_modules::api::<Api>(Kind::Ssh) }?;
            let mut s = Self {
                api,
                handle: std::ptr::null_mut(),
            };
            let mut call = s.call(Op::Open, Path::new(host));
            let mut args = command.get_program().as_encoded_bytes().to_vec();
            for arg in command.get_args() {
                args.push(0);
                args.extend_from_slice(arg.as_encoded_bytes())
            }
            call.flags = u32::from(
                command
                    .get_envs()
                    .any(|(k, v)| k == "VIOLET_GPU" && v.is_none()),
            );
            call.first = command.get_args().len() as u64;
            if command
                .get_envs()
                .any(|(k, v)| k == "SSH_ASKPASS" && v.is_some())
            {
                call.flags |= 2;
                for key in PROMPT_ENV {
                    let value = command
                        .get_envs()
                        .find(|(k, _)| *k == key)
                        .and_then(|(_, v)| v)
                        .context("Incomplete SSH prompt environment")?;
                    args.push(0);
                    args.extend_from_slice(value.as_encoded_bytes());
                }
            }
            call.extra = Bytes::borrow(&args);
            s.invoke(&mut call, token)?;
            s.handle = call.handle;
            Ok(s)
        }
        pub fn directory(&self, dir: Option<&str>, token: &dyn Stop) -> Result<PathBuf> {
            let mut call = self.call(Op::Directory, Path::new(dir.unwrap_or_default()));
            let mut paths = Vec::<Entry>::new();
            call.context = std::ptr::from_mut(&mut paths).cast();
            self.invoke(&mut call, token)?;
            Ok(paths
                .pop()
                .context("Remote directory unavailable")?
                .name
                .into())
        }
        pub fn available(&mut self, host: &str) -> bool {
            let mut call = self.call(Op::Alive, Path::new(host));
            self.invoke(&mut call, &Cancel::default()).is_ok() && call.flags == 1
        }
        pub(in crate::sftp) fn stat(&self, path: &Path, token: &dyn Stop) -> Result<Info> {
            let mut call = self.call(Op::Metadata, path);
            self.invoke(&mut call, token)?;
            Ok(Info {
                size: call.first,
                readonly: call.flags == 1,
                mtime: u32::try_from(call.last).ok(),
            })
        }
        pub(in crate::sftp) fn read<T>(
            &self,
            path: &Path,
            range: std::ops::Range<u64>,
            token: &dyn Stop,
            consume: impl FnOnce(&mut dyn Read) -> Result<T>,
        ) -> Result<T> {
            let mut call = self.call(Op::Read, path);
            call.first = range.start;
            call.last = range.end;
            let mut answer = None;
            let mut consume = Some(consume);
            let mut receive = |r: &mut dyn Read| {
                let Some(f) = consume.take() else {
                    return false;
                };
                answer = Some(f(r));
                true
            };
            let mut callback: &mut dyn FnMut(&mut dyn Read) -> bool = &mut receive;
            call.context = std::ptr::from_mut(&mut callback).cast();
            let result = self.invoke(&mut call, token);
            match answer {
                Some(Err(e)) => Err(e),
                other => {
                    result?;
                    other.context("No remote reply")?
                }
            }
        }
        pub fn children(
            &self,
            path: &Path,
            token: &dyn Stop,
            mut send: impl FnMut(Vec<Entry>),
        ) -> Result<()> {
            let mut entries: Vec<Entry> = vec![];
            let mut call = self.call(Op::Children, path);
            call.context = std::ptr::from_mut(&mut entries).cast();
            self.invoke(&mut call, token)?;
            if !entries.is_empty() {
                send(entries)
            }
            Ok(())
        }
        pub fn mutate(&self, path: &Path, action: Action, dest: Option<PathBuf>) -> Result<()> {
            let mut call = self.call(Op::Mutate, path);
            call.action = action;
            if let Some(dest) = &dest {
                call.extra = Bytes::borrow(dest.as_os_str().as_encoded_bytes());
            }
            self.invoke(&mut call, &Cancel::default())
        }
        pub fn copy_file(&self, path: &Path, dest: PathBuf, stop: &dyn Stop) -> Result<()> {
            let mut call = self.call(Op::Copy, path);
            call.extra = Bytes::borrow(dest.as_os_str().as_encoded_bytes());
            self.invoke(&mut call, stop)
        }
        pub(in crate::sftp) fn save_from(
            &self,
            path: &Path,
            mut input: &mut dyn Read,
            hash: Digest,
        ) -> Result<SaveOutcome> {
            let mut call = self.call(Op::Write, path);
            call.digest = hash;
            call.input = stream(&mut input);
            self.invoke(&mut call, &Cancel::default())?;
            Ok(if call.flags == 0 {
                SaveOutcome::Saved(call.digest)
            } else {
                SaveOutcome::Unknown(call.digest)
            })
        }
    }
}
#[cfg(not(feature = "ssh"))]
pub(crate) use client::Session;
