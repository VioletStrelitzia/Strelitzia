//! Store page-relative bounds, not screen pixels or a raster copy. Region
//! selection works on scanned pages and when Poppler is not installed.
use super::*;
use reading::{Anchor, Notes};

use reading::geometry::{self, Region};

pub(super) fn paint(
    unit: usize,
    region: &Region,
    notes: &Notes,
    page: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    w: &mut Window,
) {
    for note in notes.on(unit) {
        let Anchor::Pdf(boxes) = &note.anchor else {
            continue;
        };
        for &b in boxes {
            geometry::mark(page, clip, b, note, w);
        }
    }
    region.paint(page, w);
}

impl Violet {
    pub(crate) fn pdf_passage(&self) -> anyhow::Result<(Anchor, String)> {
        let Some(p) = self
            .tex
            .preview
            .as_ref()
            .filter(|p| p.source == self.pane().path && p.ready())
        else {
            anyhow::bail!("Wait for the page to load");
        };
        if let Some(b) = p.region.rect() {
            return Ok((Anchor::Pdf(vec![b]), self.tr("Selected area").into()));
        }
        p.text.passage()
    }
    pub(crate) fn visit_pdf_location(
        &mut self,
        page: usize,
        region: Option<[f32; 4]>,
        w: &mut Window,
    ) {
        let zoom = self.tex.preview.as_ref().map_or(1., |p| p.zoom.max(1.));
        self.visit_pdf_note(page, w);
        if let Some([x, y, r, b]) = region
            && let Some(p) = &mut self.tex.preview
            && p.page == page
        {
            p.zoom = zoom;
            let at = ((x + r) * 0.5, (y + b) * 0.5);
            p.marker = Some(at);
            p.restore = Some(PageView {
                page,
                zoom,
                x: 0.5 - at.0,
                y: 0.5 - at.1,
                text: p.text.enabled,
            });
        }
    }
    pub(crate) fn visit_pdf_note(&mut self, page: usize, w: &mut Window) {
        let Some(p) = self.tex.preview.as_mut() else {
            return;
        };
        if !p
            .pdf
            .as_ref()
            .is_some_and(|pdf| (1..=pdf.pages).contains(&page))
        {
            return;
        }
        p.zoom = 1.;
        p.marker = None;
        p.scroll = Default::default();
        if p.page == page && (p.ready() || p.pending) {
            self.clear_pdf_selection();
            return;
        }
        let previous = p.page;
        if page.abs_diff(previous) == 1 && self.step_cached(page > previous, w) {
            return;
        }
        self.tex.preview.as_mut().unwrap().page = page;
        self.request_page(w);
    }
}
