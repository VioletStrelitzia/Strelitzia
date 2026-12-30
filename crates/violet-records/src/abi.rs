//! Borrow the validated flat JSON entries for a single call. The extension
//! keeps a parsed schema and a reusable scratch vector, never a document.
use super::*;
use std::ffi::c_void;
use violet_modules::{Bytes, Header};

#[repr(C)]
pub struct Api {
    pub header: Header,
    pub schemas: unsafe extern "C" fn() -> Bytes,
    pub start: unsafe extern "C" fn(Bytes) -> *mut c_void,
    pub project: unsafe extern "C" fn(*mut c_void, *const Request) -> u32,
    pub finish: unsafe extern "C" fn(*mut c_void),
}

#[repr(C)]
pub struct Request {
    pub rows: *const Entry,
    pub len: usize,
    pub streamed: u32,
    pub records: u32,
    pub turns: u32,
    pub lines: u8,
    pub fragment: Bytes,
    pub context: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, u32, u32, *mut u8) -> u8,
    pub cancelled: unsafe extern "C" fn(*mut c_void) -> u8,
    pub append: unsafe extern "C" fn(*mut c_void, *const Mapped) -> u8,
}

#[repr(C)]
pub struct Mapped {
    pub role: Role,
    pub kind: Kind,
    pub fallback: u8,
    pub single_line: u8,
    pub start: u32,
    pub record: u32,
    pub turn: u32,
    pub body: Span,
    pub name: Span,
    pub link: Span,
    pub time: Span,
}

#[cfg(feature = "module-export")]
mod provider {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    struct State {
        schema: Schema,
        scratch: Vec<Event>,
    }
    unsafe extern "C" fn schemas() -> Bytes {
        Bytes::borrow(bundled_schemas().unwrap_or_default().as_bytes())
    }
    unsafe extern "C" fn start(data: Bytes) -> *mut c_void {
        catch_unwind(|| {
            // SAFETY: the host lends a validated serialized schema for this call.
            let schema: Schema = serde_json::from_slice(unsafe { data.slice() }).ok()?;
            schema.validate().ok()?;
            Some(
                Box::into_raw(Box::new(State {
                    schema,
                    scratch: Vec::new(),
                }))
                .cast(),
            )
        })
        .ok()
        .flatten()
        .unwrap_or(std::ptr::null_mut())
    }
    unsafe extern "C" fn finish(handle: *mut c_void) {
        // SAFETY: paired exactly once with start, in the allocating library.
        drop(unsafe { Box::from_raw(handle.cast::<State>()) });
    }
    unsafe extern "C" fn project(handle: *mut c_void, input: *const Request) -> u32 {
        catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: a scan lane owns one state. The host borrows its node
            // directory and fragment only until project returns.
            let (state, req) = unsafe { (&mut *handle.cast::<State>(), &*input) };
            let entries = unsafe { std::slice::from_raw_parts(req.rows, req.len) };
            let fragment = unsafe { req.fragment.slice() };
            let read = |range: Range<usize>| {
                if range.len() > 16 << 10 {
                    return None;
                }
                let mut buf = vec![0; range.len()];
                // SAFETY: buffer capacity equals exactly end - start.
                if unsafe {
                    (req.read)(
                        req.context,
                        range.start as u32,
                        range.end as u32,
                        buf.as_mut_ptr(),
                    )
                } == 0
                {
                    return None;
                }
                String::from_utf8(buf).ok()
            };
            let row = (req.streamed != u32::MAX).then_some(req.streamed as usize);
            let record = mapping::Record {
                entries,
                read: &read,
                lines: req.lines != 0,
                offset: entries[row.unwrap_or(0)].range().start,
                fragment: if fragment.is_empty() {
                    None
                } else {
                    Some(Cow::Borrowed(std::str::from_utf8(fragment).unwrap()))
                },
            };
            state.scratch.clear();
            let mut out = mapping::Batch {
                events: &mut state.scratch,
                records: req.records,
                turns: req.turns,
            };
            let cancelled = || unsafe { (req.cancelled)(req.context) != 0 };
            match record.map(row, &state.schema, &mut out, &cancelled) {
                Err(Issue::Cancelled) => return 2,
                Err(Issue::Limit) => return 3,
                Err(_) => return 1,
                Ok(()) => {}
            }
            for event in out.events.iter() {
                let mapped = Mapped {
                    role: event.role,
                    kind: event.kind,
                    fallback: event.fallback as u8,
                    single_line: event.single_line as u8,
                    start: event.start,
                    turn: event.turn,
                    record: event.record,
                    name: event.name,
                    body: event.body,
                    link: event.link,
                    time: event.time,
                };
                // SAFETY: all callbacks are synchronous. No address escapes.
                if unsafe { (req.append)(req.context, &mapped) } == 0 {
                    return 3;
                }
            }
            0
        }))
        .unwrap_or(1)
    }
    pub(super) static API: Api = Api {
        header: Header::of::<Api>(violet_modules::Kind::Trajectory),
        schemas,
        start,
        project,
        finish,
    };
}

#[cfg(feature = "module-export")]
pub fn module_api() -> *const c_void {
    (&provider::API as *const Api).cast()
}
