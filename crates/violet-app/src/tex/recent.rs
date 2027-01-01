//! A bounded return path for switching between open PDF books. Only CPU
//! rasters that were on screen are retained. Never cache compiled TeX output.
use super::*;

pub(crate) use violet_reader::viewport::PageView;
use violet_reader::viewport::{RETURN_BOOKS as MAX_BOOKS, RETURN_BYTES as MAX_BYTES};

impl Preview {
    fn place(&self) -> Option<PageView> {
        let size = self.bounds.size;
        if size.width <= px(0.) || size.height <= px(0.) {
            return None;
        }
        Some(PageView {
            page: self.page,
            zoom: self.zoom,
            x: self.scroll.x / size.width,
            y: self.scroll.y / size.height,
            text: self.text.enabled,
        })
    }

    pub(super) fn read_place(&mut self, saved: Option<PageView>) {
        self.restore = saved.filter(|v| v.page == self.page);
        if let Some(v) = self.restore {
            self.zoom = v.zoom;
            self.text.enabled = v.text;
        }
    }

    pub(super) fn position_page(&mut self, size: gpui::Size<Pixels>) {
        if let Some(v) = self.restore.take() {
            self.scroll = point(size.width * v.x, size.height * v.y);
        }
    }

    pub(super) fn cool(&mut self, w: &mut Window) {
        self.flow.drop_textures(w);
        if let Some(b) = &mut self.bitmap {
            b.image.cool(w)
        }
        if let Some(pdf) = &self.pdf {
            pdf.words.clear()
        }
    }
    pub(super) fn bytes(&self) -> usize {
        self.flow.bytes()
            + self.tiles.raster_bytes()
            + self.bitmap.as_ref().map_or(0, |b| b.image.raster_bytes())
    }
}

impl State {
    fn idle_pages(&mut self) -> impl Iterator<Item = &mut surface::PageImage> {
        self.preview
            .iter_mut()
            .filter(|p| p.hidden)
            .chain(self.recent.iter_mut().rev())
            .flat_map(|p| p.bitmap.iter_mut().chain(p.flow.images()))
            .map(|r| &mut r.image)
    }
    pub(crate) fn forget_paused(&mut self, paused: &ws::PausedFolders) {
        self.recent.retain(|p| !paused.blocks(&p.source));
    }
    pub(crate) fn changed_files(&mut self, paths: &HashSet<PathBuf>, all: bool) {
        self.recent.retain(|p| !all && !paths.contains(&p.source));
        // A replaced file must not be put back in the cache on the next switch.
        if let Some(p) = &mut self.preview
            && is_pdf(&p.source)
            && (all || paths.contains(&p.source))
        {
            p.revision = None;
            if let Some(pdf) = &p.pdf {
                pdf.words.clear()
            }
        }
    }
}

impl Violet {
    // One background pack at a time. No disk reads, GPUI handles or
    // invalidations. A closed book can disappear before its task starts.
    pub(super) fn cool_pdf_page(&mut self) {
        if self.tex.cooling {
            return;
        }
        let task = self.tex.idle_pages().find_map(|page| page.candidate());
        if let Some(task) = task {
            self.tex.cooling = self.jobs.submit(false, move |out| {
                let _ = out.send_blocking(Event::Typeset(Update::Packed(task.run())));
            });
        }
    }
    pub(super) fn finish_pdf_cooling(&mut self, mut result: surface::Cooling) {
        self.tex.cooling = false;
        self.tex.idle_pages().any(|p| p.try_install(&mut result));
        self.cool_pdf_page();
    }

    pub(super) fn switch_pdf_preview(&mut self, path: &Path, w: &mut Window) -> bool {
        // Take the destination before evicting the oldest item. Otherwise
        // cycling through three tabs would miss on every single switch.
        let saved = self
            .tex
            .recent
            .iter()
            .position(|p| p.source == path)
            .map(|i| self.tex.recent.remove(i));
        // Windows' document object may retain the original file handle.
        // Linux stores only the filename and page count.
        if let Some(p) = self.tex.preview.as_ref()
            && is_pdf(&p.source)
            && p.ready()
            && let Some(doc) = self.docs.get_mut(&p.source)
            && p.revision == Some((doc.generation, doc.buffer.revision()))
            && let Some(reader) = doc.reading.as_mut()
        {
            reader.pdf_view = p.place().or(p.restore);
            if !cfg!(windows) && !self.navigation.paused.blocks(&p.source) {
                let mut p = self.tex.preview.take().unwrap();
                p.trim_offscreen(w);
                p.cool(w);
                let remaining =
                    MAX_BYTES.saturating_sub(self.tex.recent.iter().map(Preview::bytes).sum());
                if p.bytes() > remaining {
                    for item in p.bitmap.iter_mut().chain(p.flow.images()) {
                        item.image.shrink_gray();
                    }
                }
                // When a spread exceeds the budget, retain the focused page.
                // Its visible neighbor is first in line to be reloaded on return.
                if p.bytes() > MAX_BYTES {
                    p.flow.clear(w);
                }
                p.render_token.stop();
                let enabled = p.text.enabled;
                p.text = Default::default();
                p.text.enabled = enabled;
                p.region = Default::default();
                let bytes = p.bytes();
                if bytes <= MAX_BYTES {
                    let recent = &mut self.tex.recent;
                    while recent.len() >= MAX_BOOKS
                        || bytes + recent.iter().map(Preview::bytes).sum::<usize>() > MAX_BYTES
                    {
                        recent.remove(0);
                    }
                    recent.push(p);
                }
            }
        }
        self.close_preview(w);
        self.cool_pdf_page();
        let Some(mut p) = saved else { return false };
        let continuous = self.config.pdf_continuous.unwrap_or(true);
        if p.continuous != continuous {
            p.continuous = continuous;
            p.flow.clear(w);
        }
        p.read_place(
            self.docs
                .get_mut(path)
                .and_then(|d| d.reading.as_mut())
                .and_then(|r| r.pdf_view.take()),
        );
        p.hidden = false;
        p.render_token = Cancel::default();
        if let Some(image) = &p.bitmap {
            image.access(p.revision.map_or(0, |r| r.0), p.page, true)
        }
        let text = p.text.enabled;
        tracing::info!(page = p.page, bytes = p.bytes(), "PDF tab restored");
        self.tex.preview = Some(p);
        if text {
            self.load_text()
        }
        self.prefetch_pdf();
        true
    }
}
