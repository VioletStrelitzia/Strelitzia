use anyhow::{Result, ensure};
use gpui::{RenderImage, Window};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};
use violet_document::{
    DIAGRAM_LIMIT, DIAGRAM_PIXELS, FormulaLayouts, FormulaStyle, InlineMetrics, Media,
};

pub fn svg_options() -> resvg::usvg::Options<'static> {
    resvg::usvg::Options {
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    }
}

pub const DIAGRAM_FONT: &str = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc";
mod coverage;
#[cfg(windows)]
pub use coverage::set_text_transfer;
const PREVIEW_PIXELS: u64 = 8 << 20;

// Limit the layout library's font enumeration to the same face family as resvg.
// Keep the private config alive until this render finishes, including on error.
fn diagram_fonts() -> Option<tempfile::NamedTempFile> {
    let font = Path::new(DIAGRAM_FONT);
    if std::env::var_os("FONTCONFIG_FILE").is_some() || !font.is_file() {
        return None;
    }
    let mut config = tempfile::NamedTempFile::new().ok()?;
    write!(
        config,
        "<fontconfig><dir>{}</dir></fontconfig>",
        font.parent()?.display()
    )
    .ok()?;
    Some(config)
}

fn diagram_pixels(source: &str, dark: bool, crop: Option<[u32; 6]>) -> Result<image::RgbaImage> {
    ensure!(source.len() <= DIAGRAM_LIMIT, "Diagram too large");
    let config = diagram_fonts();
    #[cfg(target_os = "linux")]
    let mut command = Command::new("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let mut command = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    if let Some(file) = &config {
        command.env("FONTCONFIG_FILE", file.path());
    }
    let mut child = command
        .arg("--render-mermaid")
        .args(crop.into_iter().flatten().map(|v| v.to_string()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .env_remove("HOME")
        .env_remove("XDG_CACHE_HOME")
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let sent = input
        .write_all(&[u8::from(dark)])
        .and_then(|_| input.write_all(source.as_bytes()));
    drop(input);
    let mut out = child.wait_with_output()?;
    sent?;
    ensure!(
        out.status.success() && out.stdout.len() >= 8,
        "Diagram unavailable"
    );
    let dimensions = out.stdout.split_off(out.stdout.len() - 8);
    let width = u32::from_le_bytes(dimensions[..4].try_into()?);
    let height = u32::from_le_bytes(dimensions[4..].try_into()?);
    let limit = if let Some([_, _, _, _, w, h]) = crop {
        ensure!((width, height) == (w, h), "Invalid crop");
        2048 * 2048
    } else {
        DIAGRAM_PIXELS
    };
    ensure!(
        width
            .checked_mul(height)
            .is_some_and(|n| n > 0 && n <= limit && n as usize * 4 == out.stdout.len()),
        "Invalid diagram size"
    );
    image::RgbaImage::from_raw(width, height, out.stdout)
        .ok_or_else(|| anyhow::anyhow!("Invalid diagram"))
}

#[derive(Hash, Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub media: Media,
    pub path: PathBuf,
    pub dark: bool,
    pub size: u16,
    // Headings, table cells and different displays may need different rasters.
    inline: Option<InlineMetrics>,
}
impl Asset {
    pub fn new(media: &Media, file: &Path, dark: bool, size: f32) -> Self {
        let path = if matches!(media, Media::BookImage { .. }) {
            file.to_owned()
        } else if let Media::Image(s) = media {
            if s == "violet-current-image" {
                file.to_owned()
            } else if !file.is_absolute() && Path::new(s).is_absolute() {
                PathBuf::new()
            } else {
                file.parent()
                    .unwrap_or(Path::new("."))
                    .join(s.replace("%20", " "))
            }
        } else {
            PathBuf::new()
        };
        Self {
            media: media.clone(),
            path,
            dark,
            inline: None,
            size: if matches!(media, Media::Diagram(_)) {
                0
            } else {
                size.round() as u16
            },
        }
    }
    pub(crate) fn with_inline_metrics(mut self, metrics: InlineMetrics) -> Self {
        self.inline = Some(metrics);
        self
    }
    pub fn decode(&self) -> Result<Bitmap> {
        self.decode_inner(None, None)
    }
    pub fn decode_bytes(&self, data: &[u8]) -> Result<Bitmap> {
        self.decode_inner(Some(data), None)
    }
    pub fn decode_with_layouts(&self, layouts: &FormulaLayouts) -> Result<Bitmap> {
        self.decode_inner(None, Some(layouts))
    }
    fn decode_inner(
        &self,
        remote: Option<&[u8]>,
        layouts: Option<&FormulaLayouts>,
    ) -> Result<Bitmap> {
        let (data, ratio) = match &self.media {
            Media::Diagram(input) => (diagram_pixels(input, self.dark, None)?, 2.),
            Media::Formula(input, display) => {
                let size = self.size as f32;
                let style = FormulaStyle {
                    display: *display,
                    font_size: size,
                    dark: self.dark,
                    inline: self.inline,
                };
                let formula = match layouts {
                    Some(c) => c.rasterize(input, style, PREVIEW_PIXELS),
                    None => style.rasterize(input, PREVIEW_PIXELS),
                }
                .map_err(anyhow::Error::msg)?;
                let pixels =
                    image::RgbaImage::from_raw(formula.width, formula.height, formula.rgba)
                        .ok_or_else(|| anyhow::anyhow!("Invalid formula storage"))?;
                let (mut pixels, ratio) = if formula.supersampled {
                    (resolve_coverage(&pixels), formula.pixel_ratio / 2.)
                } else {
                    (pixels, formula.pixel_ratio)
                };
                if self.inline.is_some() {
                    coverage::apply(&mut pixels);
                }
                let mut image = Bitmap::from_rgba(pixels, ratio)?;
                if self.inline.is_some() {
                    image.formula = Some(InlineFormula {
                        metrics: formula.metrics,
                        raster_baseline: formula.raster_baseline,
                    });
                }
                return Ok(image);
            }
            Media::Image(_) | Media::BookImage { .. } => {
                ensure!(
                    remote.is_some() || !matches!(self.media, Media::BookImage { .. }),
                    "Missing embedded image"
                );
                if remote.is_none() {
                    let info = self.path.metadata()?;
                    ensure!(info.is_file() && info.len() <= 32 << 20, "Image too large");
                }
                if self
                    .path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
                {
                    let local;
                    let data = if let Some(bytes) = remote {
                        bytes
                    } else {
                        local = std::fs::read(&self.path)?;
                        &local
                    };
                    let tree = resvg::usvg::Tree::from_data(data, &svg_options())?;
                    let size = tree.size().to_int_size();
                    ensure!(
                        size.width() as u64 * size.height() as u64 <= PREVIEW_PIXELS,
                        "SVG too large"
                    );
                    let mut pix = resvg::tiny_skia::Pixmap::new(size.width(), size.height())
                        .ok_or_else(|| anyhow::anyhow!("Invalid size"))?;
                    resvg::render(&tree, Default::default(), &mut pix.as_mut());
                    (
                        image::RgbaImage::from_raw(size.width(), size.height(), pix.take())
                            .unwrap(),
                        1.,
                    )
                } else {
                    trait Source: std::io::BufRead + std::io::Seek {}
                    impl<T: std::io::BufRead + std::io::Seek> Source for T {}
                    let source: Box<dyn Source + '_> = if let Some(bytes) = remote {
                        Box::new(std::io::Cursor::new(bytes))
                    } else {
                        Box::new(std::io::BufReader::new(std::fs::File::open(&self.path)?))
                    };
                    let mut reader = image::ImageReader::new(source).with_guessed_format()?;
                    let mut limits = image::Limits::default();
                    limits.max_alloc = Some(64 << 20);
                    limits.max_image_width = Some(8192);
                    limits.max_image_height = Some(8192);
                    reader.limits(limits);
                    let img = reader.decode()?;
                    ensure!(
                        (img.width() as u64) * (img.height() as u64) <= 12 << 20,
                        "Image too large"
                    );
                    let img = if img.width() > 2048 || img.height() > 2048 {
                        img.thumbnail(2048, 2048)
                    } else {
                        img
                    };
                    (img.into_rgba8(), 1.)
                }
            }
        };
        Bitmap::from_rgba(data, ratio)
    }
}

// RaTeX PNGs use straight alpha. Average premultiplied colors and coverage
// together before caching a single texel per device pixel. Filtering straight
// RGBA directly mixes in transparent black at the ends of fine strokes.
fn resolve_coverage(src: &image::RgbaImage) -> image::RgbaImage {
    image::RgbaImage::from_fn(src.width().div_ceil(2), src.height().div_ceil(2), |x, y| {
        let mut color = [0u32; 3];
        let mut coverage = 0u32;
        for sy in 2 * y..(2 * y + 2).min(src.height()) {
            for sx in 2 * x..(2 * x + 2).min(src.width()) {
                let p = src.get_pixel(sx, sy);
                let alpha = u32::from(p[3]);
                coverage += alpha;
                for k in 0..3 {
                    color[k] += u32::from(p[k]) * alpha;
                }
            }
        }
        let alpha = ((coverage + 2) / 4) as u8;
        if alpha == 0 {
            return image::Rgba([0; 4]);
        }
        let [r, g, b] = color.map(|v| ((v + coverage / 2) / coverage) as u8);
        image::Rgba([r, g, b, alpha])
    })
}

impl Bitmap {
    /// Rasterize a small square SVG at the requested device size. Resolve coverage
    /// here so the GPU never has to minify a thin diagonal from a large texture.
    pub fn square_icon(svg: &[u8], side: u32) -> Result<Self> {
        use resvg::tiny_skia::{Pixmap, Transform};

        ensure!((1..=256).contains(&side), "Invalid icon size");
        let tree = resvg::usvg::Tree::from_data(svg, &svg_options())?;
        let edge = side * 2;
        let scale = edge as f32 / tree.size().width();
        let mut pixels = Pixmap::new(edge, edge).expect("bounded icon dimensions");
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixels.as_mut(),
        );
        // tiny-skia returns premultiplied RGBA. GPUI expects straight alpha.
        let rgba = image::RgbaImage::from_raw(edge, edge, pixels.take_demultiplied()).unwrap();
        Self::from_rgba(resolve_coverage(&rgba), 1.)
    }

    pub fn diagram_tile(source: &str, dark: bool, crop: [u32; 6]) -> Result<Self> {
        Self::from_rgba(diagram_pixels(source, dark, Some(crop))?, 1.)
    }
    fn from_rgba(mut data: image::RgbaImage, ratio: f32) -> Result<Self> {
        for p in data.pixels_mut() {
            p.0.swap(0, 2)
        }
        Self::wrap_bgra(data, ratio)
    }

    /// Only the paired GPUI and shader overrides accept single-channel
    /// images. Keep a same-binary BGRA comparison for driver diagnosis.
    pub fn gray_images() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        cfg!(violet_gray_images)
            && *ENABLED.get_or_init(|| {
                std::env::var_os("VIOLET_PDF_BGRA").as_deref() != Some(std::ffi::OsStr::new("1"))
            })
    }

    pub fn gray_samples(image: &RenderImage) -> Option<&[u8]> {
        #[cfg(violet_gray_images)]
        {
            image.gray8_bytes()
        }
        #[cfg(not(violet_gray_images))]
        {
            let _ = image;
            None
        }
    }

    pub fn from_gray8(width: u32, height: u32, bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            width > 0
                && height > 0
                && u64::from(width) * u64::from(height) == bytes.len() as u64
                && bytes.len() as u64 <= PREVIEW_PIXELS,
            "Invalid Gray8 raster"
        );
        #[cfg(violet_gray_images)]
        if Self::gray_images() {
            return Ok(Self {
                w: width as f32,
                h: height as f32,
                formula: None,
                bytes: bytes.len(),
                image: Arc::new(RenderImage::opaque_gray8(width, height, bytes)?),
            });
        }
        let bgra = bytes.into_iter().flat_map(|v| [v, v, v, 255]).collect();
        Self::from_bgra8(width, height, bgra)
    }

    /// Accept the final opaque PDF pixel buffer without a second full-page copy.
    pub fn from_bgra8(width: u32, height: u32, bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            width > 0
                && height > 0
                && u64::from(width) * u64::from(height) <= PREVIEW_PIXELS
                && bytes.len() == width as usize * height as usize * 4,
            "Invalid PDF raster"
        );
        let data = image::RgbaImage::from_raw(width, height, bytes)
            .ok_or_else(|| anyhow::anyhow!("Invalid PDF raster"))?;
        Self::wrap_bgra(data, 1.)
    }

    fn wrap_bgra(data: image::RgbaImage, ratio: f32) -> Result<Self> {
        let (w, h) = data.dimensions();
        ensure!(
            (w as u64) * (h as u64) <= PREVIEW_PIXELS,
            "Preview too large"
        );
        Ok(Bitmap {
            w: w as f32 / ratio,
            h: h as f32 / ratio,
            formula: None,
            bytes: data.len(),
            image: Arc::new(RenderImage::new([image::Frame::new(data)])),
        })
    }
}
#[derive(Clone, Copy)]
pub(super) struct InlineFormula {
    pub metrics: violet_document::FormulaMetrics,
    pub raster_baseline: f32,
}

#[derive(Clone)]
pub struct Bitmap {
    pub w: f32,
    pub h: f32,
    pub(super) formula: Option<InlineFormula>,
    bytes: usize,
    pub image: Arc<RenderImage>,
}
pub struct MediaCache {
    // Formula bodies and diagram sources may be long. The lookup table
    // and eviction ring share one owned key.
    map: violet_core::ClockCache<Arc<Asset>, Option<Bitmap>>,
    layouts: std::sync::OnceLock<Arc<FormulaLayouts>>,
    revision: u64,
    pub pending: Vec<Asset>,
}
impl Default for MediaCache {
    fn default() -> Self {
        Self {
            map: violet_core::ClockCache::new(32 << 20, 256),
            layouts: Default::default(),
            revision: 0,
            pending: vec![],
        }
    }
}
impl Bitmap {
    pub fn raster_bytes(&self) -> usize {
        self.bytes
    }
}
impl MediaCache {
    /// Paths for external images only. Formula and diagram keys are shared
    /// across documents and accounted for once in decoded_bytes.
    pub fn image_bytes(&self, file: &Path) -> usize {
        self.map
            .iter()
            .filter(|(key, _)| key.path == file)
            .filter_map(|(_, bitmap)| bitmap.as_ref())
            .map(|b| b.bytes)
            .sum()
    }
    pub fn release_unused(&mut self, w: &mut Window) {
        self.layouts.take();
        self.map.retain(|_, image| {
            if let Some(b) = image {
                if Arc::strong_count(&b.image) > 1 {
                    return true;
                }
                let _ = w.drop_image(b.image.clone());
            }
            false
        });
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Measurement is read-only. It must not enqueue offscreen table media.
    pub(crate) fn measure(&self, key: &Asset, waiting: &mut bool) -> Option<Bitmap> {
        match self.map.peek(key) {
            Some(bitmap) => bitmap.clone(),
            None => {
                *waiting = true;
                None
            }
        }
    }

    pub fn formula_layouts(&self) -> Arc<FormulaLayouts> {
        self.layouts.get_or_init(Arc::default).clone()
    }
    /// CPU-side working sets, not the number of texture bytes uploaded.
    pub fn resident_bytes(&self) -> usize {
        self.decoded_bytes()
            + self.layouts.get().map_or(0, |c| c.bytes())
            + FormulaLayouts::glyph_bytes()
    }

    pub fn decoded_bytes(&self) -> usize {
        self.map.bytes()
    }

    pub(crate) fn diagram(&mut self, media: &Media, dark: bool) -> Option<Bitmap> {
        let mut key = Asset::new(media, Path::new(""), dark, 0.);
        if let Some(bitmap) = self.get(&key) {
            return Some(bitmap);
        }
        // Keep the previous geometry while a different palette is rasterized.
        if !self.pending.contains(&key) {
            return None;
        }
        key.dark = !dark;
        self.map.get(&key)?.clone()
    }
    pub fn get(&mut self, key: &Asset) -> Option<Bitmap> {
        if let Some(b) = self.map.get(key) {
            return b.clone();
        }
        if self.pending.len() < 8 && !self.pending.contains(key) {
            self.pending.push(key.clone())
        }
        None
    }
    pub fn insert(&mut self, key: Asset, b: Option<Bitmap>, w: &mut Window) {
        self.pending.retain(|v| *v != key);
        let bytes = b.as_ref().map_or(0, |v| v.bytes);
        if self.map.insert(Arc::new(key), b, bytes, |victim| {
            if let Some(bitmap) = victim {
                let _ = w.drop_image(bitmap.image);
            }
        }) {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

#[test]
fn thin_strokes_retain_their_color_at_pixel_boundaries() {
    let mut pixels = image::RgbaImage::new(3, 3);
    pixels.put_pixel(0, 0, image::Rgba([250, 249, 245, 255]));
    pixels.put_pixel(2, 0, image::Rgba([255, 0, 0, 240]));
    pixels.put_pixel(2, 1, image::Rgba([0, 0, 255, 120]));
    pixels.put_pixel(2, 2, image::Rgba([1, 2, 3, 128]));
    let reduced = resolve_coverage(&pixels);
    assert_eq!(reduced.dimensions(), (2, 2));
    assert_eq!(reduced[(0, 0)].0, [250, 249, 245, 64]);
    assert_eq!(reduced[(1, 0)].0, [170, 0, 85, 90]);
    assert_eq!(reduced[(0, 1)].0, [0; 4]);
    assert_eq!(reduced[(1, 1)].0, [1, 2, 3, 32]);
}

#[test]
fn coordinate_descenders_across_supported_sizes() {
    // Split the raster at the independent TeX advances for "P(x," and
    // "P(x,y". Include the thin space that TeX inserts after the comma.
    // Also exercise the cap heights of Liberation Serif and DejaVu Serif.
    // At 1x the last row of the parentheses can be only partly covered.
    for (size, ratio) in (12..=42)
        .map(|n| (n, 0.72))
        .chain([(19, 1341. / 2048.), (19, 1493. / 2048.)])
    {
        let size = size as f32;
        let cap = size * ratio;
        for density in [1., 1.25, 1.5, 1.75, 2.] {
            let bitmap = Asset::new(
                &Media::Formula("P(x,y)".into(), false),
                Path::new(""),
                true,
                size,
            )
            .with_inline_metrics(InlineMetrics::from_text(cap, density))
            .decode()
            .unwrap();
            let frame = bitmap.image.size(0);
            let w = frame.width.0 as usize;
            let col = |em: f32| ((2. + em * cap / 0.683331) * density).round() as usize;
            let bottom = |from: usize, to: usize| {
                bitmap
                    .image
                    .as_bytes(0)
                    .unwrap()
                    .chunks_exact(w * 4)
                    .rposition(|row| {
                        row[4 * from..4 * to]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|pixel| pixel[3] > 88)
                    })
                    .unwrap()
            };
            let y = bottom(col(2.18577), col(2.71193));
            let close = bottom(col(2.71193), w);
            // Subpixel clearances may round to a shared row at small sizes.
            assert!(
                close >= y,
                "size={size} scale={density} y={y} close={close}"
            );
            if size == 19. {
                assert!(close > y, "cap={cap} scale={density} y={y} close={close}");
            }
        }
    }
}

#[test]
fn inline_formulas_share_only_compatible_rasters() {
    // The same source in a heading and a cell must use different text
    // metrics. Moving between displays can also change the sampling grid.
    let asset = |cap, density| {
        Asset::new(
            &Media::Formula("P(x,y)".into(), false),
            Path::new(""),
            true,
            19.,
        )
        .with_inline_metrics(InlineMetrics::from_text(cap, density))
    };
    let mut cache = MediaCache::default();
    for (cap, density) in [
        (13.68, 1.),
        (15., 1.),
        (12., 1.),
        (13.68, 1.25),
        (13.68, 1.),
    ] {
        let _ = cache.get(&asset(cap, density));
    }
    assert_eq!(cache.pending.len(), 4);

    let standalone = Asset::new(&Media::Formula("P".into(), false), Path::new(""), true, 19.);
    let reference = asset(13.68, 1.).decode().unwrap().formula.unwrap().metrics;
    for density in [1., 1.25, 1.5, 1.75, 2.] {
        let p = standalone
            .clone()
            .with_inline_metrics(InlineMetrics::from_text(13.68, density))
            .decode()
            .unwrap();
        let group = asset(13.68, density).decode().unwrap();
        assert_eq!(group.formula.unwrap().metrics, reference);
        let frame = group.image.size(0);
        assert!((frame.width.0 as f32 - reference.advance * density).abs() < 1.);
        assert!((frame.height.0 as f32 - group.h * density).abs() < 1e-4);
        let bounds = |bitmap: &Bitmap, columns: usize| {
            let dims = bitmap.image.size(0);
            let ratio = dims.height.0 as f32 / bitmap.h;
            let baseline = (bitmap.formula.unwrap().raster_baseline * ratio).round() as i32;
            let mut top = i32::MAX;
            let mut bottom = i32::MIN;
            let mut right = 0;
            for (i, row) in bitmap
                .image
                .as_bytes(0)
                .unwrap()
                .chunks_exact(4 * dims.width.0 as usize)
                .enumerate()
            {
                for (j, pixel) in row.as_chunks::<4>().0.iter().take(columns).enumerate() {
                    if pixel[3] > 115 {
                        right = right.max(j + 1);
                        top = top.min(i as i32 - baseline);
                        bottom = bottom.max(i as i32 - baseline);
                    }
                }
            }
            assert!(right > 0 && top < bottom);
            (top, bottom, right)
        };
        // Locate the P from its own ink, not a hard-coded crop of the tuple.
        let (top, bottom, columns) = bounds(&p, usize::MAX);
        assert_eq!(
            bounds(&group, columns),
            (top, bottom, columns),
            "density {density}"
        );
        assert_eq!(group.image.frame_count(), 1);
    }
}

#[test]
fn gray8_rejects_bad_shapes_and_owns_its_visible_payload() -> Result<()> {
    assert!(Bitmap::from_gray8(4, 3, vec![7; 11]).is_err());
    assert!(Bitmap::from_gray8(0, 1, vec![]).is_err());
    let data: Vec<u8> = (0..=255).collect();
    let src = data.as_ptr();
    let bitmap = Bitmap::from_gray8(16, 16, data)?;
    assert_eq!(bitmap.image.frame_count(), 1);
    assert_eq!(bitmap.image.size(0), gpui::size(16u32.into(), 16u32.into()));
    let one = Bitmap::gray_samples(&bitmap.image);
    if Bitmap::gray_images() {
        assert_eq!(one.unwrap().as_ptr(), src);
        assert_eq!(bitmap.raster_bytes(), 256);
        assert!(bitmap.image.as_bytes(0).is_none());
    } else {
        assert_eq!(bitmap.raster_bytes(), 1024);
        assert!(one.is_none());
        for (i, p) in bitmap
            .image
            .as_bytes(0)
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            let v = i as u8;
            assert_eq!(*p, [v, v, v, 255]);
        }
    }
    Ok(())
}

#[cfg(all(test, violet_gray_images))]
#[test]
fn gray8_atlas_separates_image_storage_and_reuses_and_releases_tiles() -> Result<()> {
    use gpui::{AtlasKey, AtlasState, AtlasTextureKind, HeadlessAtlasBackend, RenderImageParams};
    use std::borrow::Cow;
    let image = RenderImage::opaque_gray8(35, 67, vec![127; 35 * 67])?;
    let params = RenderImageParams {
        image_id: image.id,
        frame_index: 0,
    };
    let key = AtlasKey::GrayImage(params);
    let mut state = AtlasState::<HeadlessAtlasBackend>::default();
    let invalidated = state.glyphs_invalidated_flag();
    for _ in 0..3 {
        let tile = state
            .get_or_insert_with(key.clone(), &mut || {
                Ok(Some((
                    image.size(0),
                    Cow::Borrowed(image.gray8_bytes().unwrap()),
                )))
            })?
            .unwrap();
        assert_eq!(tile.texture_id.kind, AtlasTextureKind::Monochrome);
        assert_eq!(state.texture_bytes(tile.texture_id), 35 * 67);
        let cached = state
            .get_or_insert_with(key.clone(), &mut || panic!("duplicate upload"))?
            .unwrap();
        assert_eq!(cached.texture_id, tile.texture_id);
        state.remove(&key);
        assert_eq!(state.texture_bytes(tile.texture_id), 0);
        assert!(!invalidated.take());
    }
    Ok(())
}
