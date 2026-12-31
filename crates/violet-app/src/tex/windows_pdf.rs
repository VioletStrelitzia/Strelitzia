//! The Windows PDF API works on the existing render workers. It rasterizes
//! only the requested page or tile and never runs a command from a document.
use super::surface::{PageImage, Rendered};
use crate::tiles::Tile;
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use violet_core::Rope;
use violet_editor::{Asset, Bitmap};
use violet_workspace::Cancel;
use windows::{
    Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions},
    Foundation::Rect,
    Graphics::Imaging::BitmapEncoder,
    Storage::{
        StorageFile,
        Streams::{DataReader, InMemoryRandomAccessStream},
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: this guard is thread-local and exists only after success.
        unsafe { RoUninitialize() }
    }
}

fn init() -> Result<()> {
    thread_local! {
        // SAFETY: Violet's PDF workers do not own a GUI apartment. The
        // corresponding RoUninitialize runs when the worker exits.
        static COM: windows::core::Result<Apartment> = unsafe {
            RoInitialize(RO_INIT_MULTITHREADED).map(|()|Apartment)
        };
    }
    COM.with(|r| r.as_ref().map(|_| ()).map_err(Clone::clone))?;
    Ok(())
}

pub(crate) struct Pdf {
    pub path: PathBuf,
    document: PdfDocument,
    pub(super) words: super::text::Words,
    pub pages: usize,
}

impl Pdf {
    pub fn open(path: PathBuf) -> Result<Self> {
        ensure!(path.is_absolute() && path.is_file(), "Expected a local PDF");
        const UNAVAILABLE: &str =
            "The Windows PDF component is unavailable. Use your system PDF viewer.";
        init().context(UNAVAILABLE)?;
        let native = violet_workspace::winrt_path(&path);
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&*native))
            .context(UNAVAILABLE)?
            .join()
            .context("Cannot read the selected PDF")?;
        let document = PdfDocument::LoadFromFileAsync(&file)
            .context(UNAVAILABLE)?
            .join()
            .context("Cannot open PDF. Check the file and its password protection.")?;
        let pages = document.PageCount()? as usize;
        ensure!(pages > 0, "Empty PDF");
        Ok(Self {
            document,
            words: Default::default(),
            pages,
            path,
        })
    }

    fn render_region(
        &self,
        page: usize,
        scale: u32,
        tile: Option<Tile>,
        compact: bool,
    ) -> Result<Rendered> {
        ensure!((1..=self.pages).contains(&page), "Invalid page");
        init()?;
        let page = self.document.GetPage((page - 1) as u32)?;
        let result = raster(&page, scale, tile, compact);
        page.Close()?;
        result
    }

    pub fn render(
        &self,
        page: usize,
        scale: u32,
        compact: bool,
        stop: &Cancel,
    ) -> Result<Rendered> {
        ensure!(!stop.stopped(), "Cancelled");
        self.render_region(page, scale, None, compact)
    }
    pub fn render_tile(&self, page: usize, tile: Tile, stop: &Cancel) -> Result<Bitmap> {
        ensure!(!stop.stopped(), "Cancelled");
        Ok(self
            .render_region(page, 0, Some(tile), false)?
            .image
            .into_bitmap())
    }

    // The Linux compiler isolates untrusted TeX with Bubblewrap. Never
    // replace that boundary by launching a local compiler without isolation.
    pub fn compile(_: &Path, _: &Rope, _: &str) -> Result<Self> {
        bail!("Compile externally and open the PDF next to the TeX source")
    }
    pub fn forward(&self, _: usize) -> Result<(usize, f32, f32)> {
        bail!("SyncTeX is unavailable on Windows")
    }
    pub fn reverse(&self, _: usize, _: f32, _: f32) -> Result<usize> {
        bail!("SyncTeX is unavailable on Windows")
    }
}

pub(super) fn diagnostic(_: &str) -> Option<(usize, String)> {
    None
}

fn raster(page: &PdfPage, scale: u32, tile: Option<Tile>, compact: bool) -> Result<Rendered> {
    let started = std::time::Instant::now();
    let size = page.Size()?;
    let (w, h) = (size.Width, size.Height);
    ensure!(
        w.is_finite() && h.is_finite() && w > 0. && h > 0.,
        "Invalid PDF size"
    );
    let options = PdfPageRenderOptions::new()?;
    options.SetBitmapEncoderId(BitmapEncoder::PngEncoderId()?)?;
    let [width, height] = if let Some(tile) = tile {
        for i in 0..2 {
            ensure!(
                (1..=8192).contains(&tile.page_size[i])
                    && (1..=2048).contains(&tile.size[i])
                    && tile.origin[i].saturating_add(tile.size[i]) <= tile.page_size[i],
                "Invalid PDF crop"
            );
        }
        let dx = w / tile.page_size[0] as f32;
        let dy = h / tile.page_size[1] as f32;
        options.SetSourceRect(Rect {
            X: dx * tile.origin[0] as f32,
            Y: dy * tile.origin[1] as f32,
            Width: dx * tile.size[0] as f32,
            Height: dy * tile.size[1] as f32,
        })?;
        tile.size
    } else {
        let long = scale.clamp(640, 2048) as f32;
        [w, h].map(|side| (long * (side / w.max(h))).round().max(1.) as u32)
    };
    options.SetDestinationWidth(width)?;
    options.SetDestinationHeight(height)?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)?
        .join()?;
    let length = stream.Size()?;
    ensure!((1..=32 << 20).contains(&length), "Invalid PDF raster");
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    ensure!(
        reader.LoadAsync(length as u32)?.join()? == length as u32,
        "Short PDF raster"
    );
    let mut bytes = vec![0; length as usize];
    reader.ReadBytes(&mut bytes)?;
    let image = Asset::new(
        &violet_document::Media::Image("page.png".into()),
        Path::new(""),
        false,
        0.,
    )
    .decode_bytes(&bytes)?;
    ensure!(
        [image.w as u32, image.h as u32] == [width, height],
        "Unexpected PDF raster size"
    );
    Ok(Rendered {
        image: PageImage::native(image, compact),
        points: (w * 0.75, h * 0.75),
        rebuild_us: started.elapsed().as_micros() as u64,
    })
}
