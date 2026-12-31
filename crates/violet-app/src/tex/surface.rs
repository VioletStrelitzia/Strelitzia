//! Only an image that has actually appeared on screen needs a GPUI upload.
//! A cold grayscale page and an expanded texture never share a cache slot.
use gpui::Window;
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
    storage: Storage,
}
enum Storage {
    Gray8(Vec<u8>),
    Display(Bitmap),
}

impl PageImage {
    #[cfg(not(windows))]
    pub fn from_frame(frame: pixels::Frame) -> anyhow::Result<Self> {
        let storage = match frame.pixels {
            pixels::PagePixels::Gray8(gray) => Storage::Gray8(gray),
            pixels::PagePixels::Bgra8(bgra) => {
                Storage::Display(Bitmap::from_bgra8(frame.width, frame.height, bgra)?)
            }
        };
        Ok(Self {
            w: frame.width as f32,
            h: frame.height as f32,
            traits: frame.traits,
            submitted: false,
            storage,
        })
    }
    pub fn native(image: Bitmap, compact: bool) -> Self {
        let w = image.w;
        let h = image.h;
        let bytes = image.image.as_bytes(0).unwrap_or_default();
        let traits = pixels::classify(bytes);
        let storage = if compact && traits == PageTraits::OpaqueGray {
            Storage::Gray8(pixels::gray_channel(bytes))
        } else {
            Storage::Display(image)
        };
        Self {
            w,
            h,
            traits,
            submitted: false,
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
        if self.traits == PageTraits::OpaqueGray {
            self.w as usize * self.h as usize
        } else {
            self.raster_bytes()
        }
    }
    pub fn raster_bytes(&self) -> usize {
        match &self.storage {
            Storage::Gray8(v) => v.len(),
            Storage::Display(b) => b.raster_bytes(),
        }
    }
    pub fn display(&mut self) -> &Bitmap {
        if !self.submitted {
            self.submitted = true;
            tracing::info!(work_texture_requests = 1, "Request PDF texture");
        }
        if let Storage::Gray8(gray) = &self.storage {
            // Size was checked by the PPM reader or by Bitmap before compaction.
            let bitmap = Bitmap::from_bgra8(self.w as u32, self.h as u32, pixels::expand(gray))
                .expect("validated gray page dimensions");
            self.storage = Storage::Display(bitmap);
            tracing::info!(work_expanded = 1, "PDF gray page visible");
        }
        match &self.storage {
            Storage::Display(b) => b,
            Storage::Gray8(_) => unreachable!(),
        }
    }

    pub fn into_bitmap(mut self) -> Bitmap {
        self.display();
        let Storage::Display(bitmap) = self.storage else {
            unreachable!()
        };
        bitmap
    }

    pub fn cool(&mut self, w: &mut Window) {
        self.submitted = false;
        if let Storage::Display(bitmap) = &self.storage {
            let _ = w.drop_image(bitmap.image.clone());
            if self.traits == PageTraits::OpaqueGray
                && let Some(row) = bitmap.image.as_bytes(0)
            {
                let gray = pixels::gray_channel(row);
                tracing::info!(
                    work_gray_saved_bytes = gray.len() * 3,
                    "PDF inactive page compacted"
                );
                self.storage = Storage::Gray8(gray);
            }
        }
    }
    pub fn release(self, w: &mut Window) {
        if let Storage::Display(b) = self.storage {
            let _ = w.drop_image(b.image);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gray_is_expanded_once_when_visible() -> anyhow::Result<()> {
        let raw = vec![12, 12, 12, 255, 128, 128, 128, 255];
        let mut page = PageImage::native(Bitmap::from_bgra8(2, 1, raw.clone())?, true);
        assert_eq!(page.raster_bytes(), 2);
        let display = page.display().image.clone();
        assert_eq!(page.raster_bytes(), 8);
        assert!(std::sync::Arc::ptr_eq(&display, &page.display().image));
        assert_eq!(display.as_bytes(0).unwrap(), raw);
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
