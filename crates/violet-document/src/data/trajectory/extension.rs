//! C ABI consumer. Only the host has access to the original Rope.
use super::*;
use std::ffi::c_void;
use violet_modules::{Bytes, Kind as Module};
use violet_records::abi::{Api, Mapped, Request};
#[cfg(not(feature = "trajectory"))]
mod client {
    use super::*;
    fn api() -> Option<&'static Api> {
        // SAFETY: the loader pins the exact trajectory module build.
        unsafe { violet_modules::api(Module::Trajectory) }.ok()
    }
    pub fn bundled_schemas() -> Option<&'static str> {
        // SAFETY: schemas returns a static string owned by the pinned library.
        std::str::from_utf8(unsafe { (api()?.schemas)().slice() }).ok()
    }

    struct Host<'a> {
        text: &'a Rope,
        output: &'a mut Timeline,
        stop: &'a dyn Fn() -> bool,
    }
    unsafe extern "C" fn cancelled(ctx: *mut c_void) -> u8 {
        let host = unsafe { &*ctx.cast::<Host<'_>>() };
        (host.stop)() as u8
    }
    unsafe extern "C" fn read(ctx: *mut c_void, a: u32, b: u32, dest: *mut u8) -> u8 {
        let host = unsafe { &*ctx.cast::<Host<'_>>() };
        if b < a || b - a > 16 << 10 {
            return 0;
        }
        let Some(slice) = host.text.get_byte_slice(a as usize..b as usize) else {
            return 0;
        };
        // SAFETY: the provider allocates exactly this many bytes.
        let out = unsafe { std::slice::from_raw_parts_mut(dest, (b - a) as usize) };
        let mut offset = 0;
        for chunk in slice.chunks() {
            out[offset..offset + chunk.len()].copy_from_slice(chunk.as_bytes());
            offset += chunk.len()
        }
        1
    }
    unsafe extern "C" fn append(ctx: *mut c_void, m: *const Mapped) -> u8 {
        let (host, v) = unsafe { (&mut *ctx.cast::<Host<'_>>(), &*m) };
        let t = &mut host.output;
        if t.events.len() >= MAX_EVENTS
            || v.record < t.records
            || v.turn < t.turns
            || v.body.b as usize > host.text.len_bytes()
            || v.body.a >= v.body.b
        {
            return 0;
        }
        t.records = v.record;
        t.turns = v.turn;
        t.events.building().push(Event {
            role: v.role,
            kind: v.kind,
            fallback: v.fallback != 0,
            single_line: v.single_line != 0,
            start: v.start,
            record: v.record,
            turn: v.turn,
            pair: None,
            name: v.name,
            body: v.body,
            link: v.link,
            time: v.time,
        });
        1
    }
    pub(crate) struct Mapper {
        api: &'static Api,
        handle: *mut c_void,
    }
    impl Mapper {
        pub(crate) fn new(schema: &Schema) -> Result<Self, Issue> {
            let api = api().ok_or(Issue::Empty)?;
            let data = serde_json::to_vec(schema).map_err(|_| Issue::Invalid(0))?;
            let handle = unsafe { (api.start)(Bytes::borrow(&data)) };
            if handle.is_null() {
                return Err(Issue::Invalid(0));
            }
            Ok(Self { api, handle })
        }
        pub(crate) fn consume(
            &mut self,
            tree: &Tree,
            stream: Option<usize>,
            text: &Rope,
            fragment: Option<&str>,
            timeline: &mut Timeline,
            stop: &dyn Fn() -> bool,
        ) -> Result<(), Issue> {
            let mut host = Host {
                text,
                output: timeline,
                stop,
            };
            let req = Request {
                rows: tree.entries.as_ptr(),
                len: tree.entries.len(),
                streamed: stream.map_or(u32::MAX, |i| i as u32),
                lines: (tree.format == Format::JsonLines) as u8,
                records: host.output.records,
                turns: host.output.turns,
                fragment: Bytes::borrow(fragment.unwrap_or_default().as_bytes()),
                context: (&mut host as *mut Host<'_>).cast(),
                read,
                cancelled,
                append,
            };
            // SAFETY: no retained borrows. The handle is local to this worker.
            match unsafe { (self.api.project)(self.handle, &req) } {
                0 => Ok(()),
                2 => Err(Issue::Cancelled),
                3 => Err(Issue::Limit),
                _ => Err(Issue::Invalid(tree.entries[0].range().start)),
            }
        }
    }
    impl Drop for Mapper {
        fn drop(&mut self) {
            unsafe { (self.api.finish)(self.handle) }
        }
    }
}
#[cfg(not(feature = "trajectory"))]
pub(crate) use client::Mapper;
#[cfg(not(feature = "trajectory"))]
pub use client::bundled_schemas;
