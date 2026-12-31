//! Serial, standalone PdfProviderV1 exercise. No discovery or loading by the application.
//! Pass an absolute path to a trusted PDFium 153 library. Uses only the bundled, synthetic PDF.
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::{
    ffi::{CString, c_char, c_ulong, c_void},
    path::PathBuf,
    sync::OnceLock,
    time::Instant,
};
use violet_reader::provider::{BGRA8, PageRequest, PdfProviderV1, VERSION};

type Handle = *mut c_void;
type Stop = extern "C" fn(usize) -> u8;
#[repr(C)]
struct Pause {
    version: i32,
    check: extern "C" fn(*mut Pause) -> i32,
    user: Handle,
}

// The test explicitly supplies a trusted library, which stays open until the process exits.
// Bind each signature once. Render callbacks never fail symbol resolution halfway through a page.
macro_rules! bindings{
    ($($field:ident: $symbol:ident($($p:ty),*) $(-> $r:ty)?;)+) => {
        struct Api {
            _lib:Library,
            $($field:unsafe extern "system" fn($($p),*) $(-> $r)?,)+
        }
        impl Api{
            fn load(file:PathBuf)->Result<Self>{
                ensure!(file.is_absolute() && file.is_file(),"Specify an absolute trusted library path");
                // SAFETY: signatures and the pause structure follow fpdfview.h and fpdf_progressive.h.
                unsafe {
                    let lib=Library::new(file)?;
                    Ok(Api{$($field:*lib.get(stringify!($symbol).as_bytes())?,)+ _lib:lib})
                }
            }
        }
    }
}
bindings! {
    init: FPDF_InitLibrary();
    done: FPDF_DestroyLibrary();
    open: FPDF_LoadDocument(*const c_char,*const c_char)->Handle;
    close: FPDF_CloseDocument(Handle);
    page: FPDF_LoadPage(Handle,i32)->Handle;
    release: FPDF_ClosePage(Handle);
    bitmap: FPDFBitmap_CreateEx(i32,i32,i32,Handle,i32)->Handle;
    clear: FPDFBitmap_FillRect(Handle,i32,i32,i32,i32,c_ulong)->i32;
    free: FPDFBitmap_Destroy(Handle);
    start: FPDF_RenderPageBitmap_Start(Handle,Handle,i32,i32,i32,i32,i32,i32,*mut Pause)->i32;
    resume: FPDF_RenderPage_Continue(Handle,*mut Pause)->i32;
    finish: FPDF_RenderPage_Close(Handle);
}

static API: OnceLock<Api> = OnceLock::new();
extern "C" fn yield_now(_: *mut Pause) -> i32 {
    1
}
unsafe extern "C" fn open(raw: *const u8, len: usize) -> Handle {
    let null = std::ptr::null_mut();
    if raw.is_null() || len > 16384 {
        return null;
    }
    // SAFETY: host supplies a valid borrowed UTF-8 path for this call.
    let Ok(name) = CString::new(unsafe { std::slice::from_raw_parts(raw, len) }) else {
        return null;
    };
    // SAFETY: CString remains alive through the synchronous document open.
    unsafe { (API.get().unwrap().open)(name.as_ptr(), std::ptr::null()) }
}
unsafe extern "C" fn close(doc: Handle) {
    // SAFETY: only called once on the handle created by open, after all pages close.
    unsafe { (API.get().unwrap().close)(doc) }
}

unsafe extern "C" fn render(
    doc: Handle,
    req: PageRequest,
    out: *mut u8,
    len: usize,
    stop: Stop,
    id: usize,
) -> i32 {
    if doc.is_null()
        || out.is_null()
        || req.bytes() != Some(len)
        || req.format != BGRA8
        || req.page > i32::MAX as u32
    {
        return -1;
    }
    if stop(id) != 0 {
        return 1;
    }
    let api = API.get().unwrap();
    let [w, h] = req.size.map(|v| v as i32);
    let [x, y] = req.origin.map(|v| v as i32);
    let [sw, sh] = req.page_size.map(|v| v as i32);
    let mut pause = Pause {
        version: 1,
        check: yield_now,
        user: std::ptr::null_mut(),
    };
    // SAFETY: caller's bounded slice is live for the entire call. Objects are released in
    // reverse order, including on cancellation. No other thread enters this library.
    unsafe {
        let page = (api.page)(doc, req.page as i32 - 1);
        if page.is_null() {
            return -1;
        }
        let bitmap = (api.bitmap)(w, h, 4, out.cast(), w * 4);
        if bitmap.is_null() {
            (api.release)(page);
            return -1;
        }
        let status = if (api.clear)(bitmap, 0, 0, w, h, 0xffffffff) != 0 {
            let mut status = (api.start)(bitmap, page, -x, -y, sw, sh, 0, 1, &mut pause);
            while status == 1 && stop(id) == 0 {
                status = (api.resume)(page, &mut pause);
            }
            (api.finish)(page);
            match status {
                2 => 0,
                1 => 1,
                _ => -1,
            }
        } else {
            -1
        };
        (api.free)(bitmap);
        (api.release)(page);
        status
    }
}

extern "C" fn cancel(id: usize) -> u8 {
    u8::from(id != 0)
}
fn main() -> Result<()> {
    let lib = std::env::args_os()
        .nth(1)
        .context("Expected absolute PDFium library path")?;
    let api = API.get_or_init({
        let loaded = Api::load(lib.into())?;
        || loaded
    });
    let driver = PdfProviderV1 {
        version: VERSION,
        struct_size: size_of::<PdfProviderV1>() as u32,
        open,
        render,
        close,
    };
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let sample = base.join("docs/example/Spiral/Spiral-study.pdf");
    let input = sample
        .to_str()
        .context("Expected a UTF-8 sample path")?
        .as_bytes();
    // SAFETY: begin one serial session, then keep the handle alive through all requests.
    unsafe {
        (api.init)();
    }
    let doc = unsafe { (driver.open)(input.as_ptr(), input.len()) };
    ensure!(!doc.is_null(), "Opening synthetic document failed");
    let request = PageRequest {
        page: 1,
        page_size: [994, 1200],
        origin: [0, 0],
        size: [994, 1200],
        format: BGRA8,
    };
    let mut bytes = vec![0; request.bytes().unwrap()];
    let mut tile = vec![0; 128 * 128 * 4];
    let crop = PageRequest {
        origin: [210, 280],
        size: [128, 128],
        ..request
    };
    let run = |r: PageRequest, dst: &mut [u8], id| {
        // SAFETY: the handler validates the complete layout before writing.
        unsafe { (driver.render)(doc, r, dst.as_mut_ptr(), dst.len(), cancel, id) }
    };
    let tick = Instant::now();
    let full = run(request, &mut bytes, 0);
    let first_us = tick.elapsed().as_micros();
    // Move the clip boundary away from the evaluated region. Some paths
    // that intersect this left edge are clipped differently by PDFium.
    let mut counts = Vec::new();
    for guard in [0usize, 4, 16, 64] {
        let width = 128 + guard * 2;
        let mut surface = vec![0; width * width * 4];
        let req = PageRequest {
            origin: [210 - guard as u32, 280 - guard as u32],
            size: [width as u32; 2],
            ..request
        };
        let status = run(req, &mut surface, 0);
        let mut different = 0;
        for y in 0..128 {
            let src = ((280 + y) * 994 + 210) * 4;
            let dst = ((guard + y) * width + guard) * 4;
            different += surface[dst..dst + 512]
                .iter()
                .zip(&bytes[src..src + 512])
                .filter(|(a, b)| a != b)
                .count();
        }
        println!("guard={guard}, crop_changed_channels={different}/65536");
        counts.push((status, different));
    }
    let cancelled = run(crop, &mut tile, 1);
    let bounded = run(crop, &mut tile[..7], 0);
    // SAFETY: no render or bitmap is still active.
    unsafe {
        (driver.close)(doc);
        (api.done)();
    }
    ensure!(
        full == 0
            && counts.iter().all(|(status, _)| *status == 0)
            && cancelled == 1
            && bounded == -1,
        "Bad provider result"
    );
    ensure!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] < 120 && p[3] == 255),
        "Empty page"
    );
    println!("v1 page_us={first_us}, cancellation and bounds verified");
    ensure!(
        counts[2].1 == 0 && counts[3].1 == 0,
        "Padded crop requires visual review"
    );
    Ok(())
}
