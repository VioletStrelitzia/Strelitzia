//! Only an image that has actually appeared on screen needs a GPUI upload.
//! A cold packet stream and an expanded texture never share a cache slot.
use gpui::{RenderImage, Window};
use std::sync::{Arc, Weak};
use violet_editor::Bitmap;
use violet_reader::pixels::{self, PageTraits};

pub(crate) struct Rendered {
    pub image: PageImage,
    pub points: (f32, f32),
    pub rebuild_us: u64,
}

pub(crate) struct PageImage {
    pub w: f32,
    pub h: f32,
    traits: PageTraits,
    submitted: bool,
    tried: bool,
    storage: Storage,
}
enum Storage {
    Cold(pixels::PagePixels),
    Display(Bitmap),
}

/// Retain no full raster while queued. A result must match the same
/// RenderImage allocation, even after a switch back to the same page.
pub(crate) struct Cooling {
    owner: Weak<RenderImage>,
    traits: PageTraits,
    result: Option<pixels::PagePixels>,
}

impl Cooling {
    pub fn run(mut self) -> Self {
        self.result = self.owner.upgrade().and_then(|image| {
            if let Some(gray) = Bitmap::gray_samples(&image) {
                let cold = pixels::PagePixels::compact_gray(gray.to_vec());
                return (cold.bytes() < gray.len()).then_some(cold);
            }
            let data = image.as_bytes(0)?;
            match self.traits {
                PageTraits::OpaqueGray => {
                    Some(pixels::PagePixels::compact_gray(pixels::gray_channel(data)))
                }
                PageTraits::ColorOrAlpha => pixels::compact(data, self.traits),
            }
        });
        self
    }
}

impl PageImage {
    pub(super) fn candidate(&self) -> Option<Cooling> {
        if self.submitted || self.tried {
            return None;
        }
        let Storage::Display(image) = &self.storage else {
            return None;
        };
        (self.w * self.h >= 65536.).then(|| Cooling {
            owner: Arc::downgrade(&image.image),
            traits: self.traits,
            result: None,
        })
    }
    pub(super) fn try_install(&mut self, task: &mut Cooling) -> bool {
        let Storage::Display(image) = &self.storage else {
            return false;
        };
        if self.submitted || !task.owner.ptr_eq(&Arc::downgrade(&image.image)) {
            return false;
        }
        if let Some(pixels) = task.result.take() {
            let saved = image.raster_bytes() - pixels.bytes();
            if task.traits == PageTraits::OpaqueGray {
                tracing::info!(work_gray_saved_bytes = saved, "PDF inactive page compacted");
            } else {
                tracing::info!(
                    work_color_saved_bytes = saved,
                    "PDF inactive color page compacted"
                );
            }
            self.storage = Storage::Cold(pixels);
        } else {
            self.tried = true;
        }
        true
    }

    #[cfg(not(windows))]
    pub fn from_frame(frame: pixels::Frame) -> anyhow::Result<Self> {
        let storage = match frame.pixels {
            pixels::PagePixels::Bgra8(bgra) => {
                Storage::Display(Bitmap::from_bgra8(frame.width, frame.height, bgra)?)
            }
            page => Storage::Cold(page),
        };
        Ok(Self {
            w: frame.width as f32,
            h: frame.height as f32,
            traits: frame.traits,
            submitted: false,
            tried: false,
            storage,
        })
    }
    pub fn native(image: Bitmap, compact: bool) -> Self {
        let w = image.w;
        let h = image.h;
        if let Some(gray) = Bitmap::gray_samples(&image.image) {
            let storage = if compact {
                Storage::Cold(pixels::PagePixels::compact_gray(gray.to_vec()))
            } else {
                Storage::Display(image)
            };
            return Self {
                w,
                h,
                traits: PageTraits::OpaqueGray,
                submitted: false,
                tried: false,
                storage,
            };
        }
        let bytes = image.image.as_bytes(0).expect("decoded color PDF frame");
        let traits = pixels::classify(bytes);
        let storage = if compact && traits == PageTraits::OpaqueGray {
            Storage::Cold(pixels::PagePixels::compact_gray(pixels::gray_channel(
                bytes,
            )))
        } else if traits == PageTraits::OpaqueGray && Bitmap::gray_images() {
            Storage::Display(
                Bitmap::from_gray8(w as u32, h as u32, pixels::gray_channel(bytes))
                    .expect("validated PDF dimensions"),
            )
        } else if compact && let Some(page) = pixels::compact(bytes, traits) {
            Storage::Cold(page)
        } else {
            Storage::Display(image)
        };
        Self {
            w,
            h,
            traits,
            submitted: false,
            tried: false,
            storage,
        }
    }
    pub fn upload_bytes(&self) -> usize {
        if self.submitted {
            self.raster_bytes()
        } else {
            0
        }
    }
    pub fn inactive_bytes(&self) -> usize {
        if self.traits == PageTraits::OpaqueGray && matches!(self.storage, Storage::Display(_)) {
            self.w as usize * self.h as usize
        } else {
            self.raster_bytes()
        }
    }
    pub fn raster_bytes(&self) -> usize {
        match &self.storage {
            Storage::Cold(page) => page.bytes(),
            Storage::Display(b) => b.raster_bytes(),
        }
    }
    /// Expand on a render worker when a speculative page becomes urgent.
    /// No texture is charged until the UI actually draws it.
    pub fn prepare(&mut self) {
        if let Storage::Cold(page) = &mut self.storage {
            let gray = Bitmap::gray_images();
            let expanded = !gray || matches!(page, pixels::PagePixels::Packed(_));
            let ready =
                std::mem::replace(page, pixels::PagePixels::Gray8(Vec::new())).into_surface(gray);
            let (w, h) = (self.w as u32, self.h as u32);
            let bitmap = match ready {
                pixels::Surface::Gray8(bytes) => Bitmap::from_gray8(w, h, bytes),
                pixels::Surface::Bgra8(bytes) => Bitmap::from_bgra8(w, h, bytes),
            }
            .expect("validated page dimensions");
            self.storage = Storage::Display(bitmap);
            if expanded {
                tracing::info!(work_expanded = 1, "PDF packet page expanded");
            }
        }
    }

    pub fn display(&mut self) -> &Bitmap {
        self.prepare();
        if !self.submitted {
            self.submitted = true;
            if let Storage::Display(bitmap) = &self.storage {
                tracing::info!(
                    work_texture_requests = 1,
                    work_page_upload_bytes = bitmap.raster_bytes(),
                    work_page_gray_bytes =
                        Bitmap::gray_samples(&bitmap.image).map_or(0, <[u8]>::len),
                    "Request PDF texture"
                );
            }
        }
        match &self.storage {
            Storage::Display(b) => b,
            Storage::Cold(_) => unreachable!(),
        }
    }

    pub fn into_bitmap(mut self) -> Bitmap {
        self.prepare();
        let Storage::Display(bitmap) = self.storage else {
            unreachable!()
        };
        bitmap
    }

    pub fn cool(&mut self, w: &mut Window) {
        if let Storage::Display(bitmap) = &self.storage
            && std::mem::take(&mut self.submitted)
        {
            let _ = w.drop_image(bitmap.image.clone());
        }
    }
    /// Only if a tab would otherwise exceed the hard return budget.
    /// Avoid running the packet encoder on the UI thread.
    pub(super) fn shrink_gray(&mut self) {
        if !self.submitted
            && self.traits == PageTraits::OpaqueGray
            && let Storage::Display(bitmap) = &self.storage
            && let Some(row) = bitmap.image.as_bytes(0)
        {
            let gray = pixels::gray_channel(row);
            tracing::info!(
                work_gray_saved_bytes = gray.len() * 3,
                "PDF pressure shrink"
            );
            self.storage = Storage::Cold(pixels::PagePixels::Gray8(gray));
        }
    }
    pub fn release(self, w: &mut Window) {
        if self.submitted
            && let Storage::Display(b) = self.storage
        {
            let _ = w.drop_image(b.image);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asynchronous_color_packing_does_not_replace_a_visible_or_newer_surface() -> anyhow::Result<()>
    {
        let raw = [1, 145, 255, 255].repeat(256 * 256);
        let mut a = PageImage::native(Bitmap::from_bgra8(256, 256, raw.clone())?, false);
        let mut b = PageImage::native(Bitmap::from_bgra8(256, 256, raw.clone())?, false);
        let mut task = a.candidate().unwrap().run();
        assert!(!b.try_install(&mut task));
        assert!(a.try_install(&mut task));
        assert!(a.raster_bytes() < raw.len() / 8);
        assert_eq!(a.upload_bytes(), 0);
        assert_eq!(a.display().image.as_bytes(0).unwrap(), raw);
        let mut job = b.candidate().unwrap().run();
        b.display();
        assert!(!b.try_install(&mut job));
        assert!(b.candidate().is_none());
        Ok(())
    }

    #[test]
    fn gray_native_thumbnail_survives_display_and_cold_storage() -> anyhow::Result<()> {
        let samples: Vec<u8> = (0..256 * 256).map(|v| (v % 256) as u8).collect();
        for compact in [false, true] {
            let bitmap = Bitmap::from_gray8(256, 256, samples.clone())?;
            let original = Arc::downgrade(&bitmap.image);
            let mut page = PageImage::native(bitmap, compact);
            assert_eq!(page.traits, PageTraits::OpaqueGray);
            assert_eq!(page.upload_bytes(), 0);
            let display = &page.display().image;
            if Bitmap::gray_images() {
                assert_eq!(Bitmap::gray_samples(display), Some(&samples[..]));
                if !compact {
                    assert!(original.ptr_eq(&Arc::downgrade(display)));
                }
            } else {
                assert_eq!(display.as_bytes(0).unwrap(), pixels::expand(&samples));
            }
        }
        Ok(())
    }

    #[test]
    fn grayscale_cooling_yields_to_pressure_and_releases_closed_pages() -> anyhow::Result<()> {
        let bytes = vec![255; 256 * 256 * 4];
        let image = || Bitmap::from_bgra8(256, 256, bytes.clone());
        let mut a = PageImage::native(image()?, false);
        let mut result = a.candidate().unwrap().run();
        assert!(a.try_install(&mut result));
        assert_eq!(a.raster_bytes(), 1024);
        let shown = &a.display().image;
        if Bitmap::gray_images() {
            assert_eq!(Bitmap::gray_samples(shown), Some(&bytes[..256 * 256]));
        } else {
            assert_eq!(shown.as_bytes(0).unwrap(), bytes);
        }
        let mut b = PageImage::native(image()?, false);
        let mut stale = b.candidate().unwrap();
        b.shrink_gray();
        assert_eq!(b.raster_bytes(), 256 * 256);
        drop(b);
        stale = stale.run();
        assert!(stale.result.is_none());
        assert!(!a.try_install(&mut stale));
        Ok(())
    }

    #[test]
    fn gray_is_expanded_once_when_visible() -> anyhow::Result<()> {
        let raw = vec![12, 12, 12, 255, 128, 128, 128, 255];
        let mut page = PageImage::native(Bitmap::from_bgra8(2, 1, raw.clone())?, true);
        assert_eq!(page.raster_bytes(), 2);
        page.prepare();
        assert_eq!(page.upload_bytes(), 0);
        let display = page.display().image.clone();
        let expected = if Bitmap::gray_images() { 2 } else { 8 };
        assert_eq!(page.upload_bytes(), expected);
        assert_eq!(page.raster_bytes(), expected);
        assert!(std::sync::Arc::ptr_eq(&display, &page.display().image));
        if Bitmap::gray_images() {
            assert_eq!(Bitmap::gray_samples(&display), Some(&[12u8, 128][..]));
            assert!(display.as_bytes(0).is_none());
        } else {
            assert_eq!(display.as_bytes(0).unwrap(), raw);
        }
        let mixed = PageImage::native(Bitmap::from_bgra8(1, 1, vec![12, 12, 12, 199])?, true);
        assert_eq!(mixed.raster_bytes(), 4);
        Ok(())
    }
}

impl Rendered {
    /// Record only ephemeral numeric identities. No path or page content.
    pub(super) fn access(&self, owner: u64, page: usize, visible: bool) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *ENABLED.get_or_init(|| std::env::var_os("VIOLET_WORK_EVENTS").is_some()) {
            tracing::info!(
                owner,
                page,
                bytes = self.image.inactive_bytes(),
                cost = self.rebuild_us,
                visible = u8::from(visible),
                "page-access"
            );
        }
    }
}
