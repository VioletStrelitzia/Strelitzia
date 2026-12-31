mod annotations;
#[cfg(not(windows))]
mod engine;
mod flow;
mod recent;
mod surface;
pub(crate) use recent::PageView;
mod text;
#[cfg(windows)]
mod windows_pdf;
use super::*;
use crate::icons::Icon;
use engine::Pdf;
use gpui::{
    ContentMask, Div, MouseButton, ScrollEvent, canvas, div, fill, point, relative, rgb, rgba,
};
use surface::Rendered;
use violet_reader::viewport::{BASE_EDGE, Motion};
#[cfg(windows)]
use windows_pdf as engine;

type InitialPage = Option<(usize, Result<Rendered, String>)>;
pub(crate) type Build = Result<(Arc<Pdf>, InitialPage), String>;

#[cfg(not(windows))]
pub(crate) fn first_page(path: &Path, page: usize, stop: &Cancel) -> Build {
    Pdf::open_at(path.to_owned(), Some((page, BASE_EDGE)), stop)
        .map(|(pdf, first)| (Arc::new(pdf), first))
        .map_err(|err| err.to_string())
}

pub(super) fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
}
pub(super) fn is_tex(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("tex") || s.eq_ignore_ascii_case("latex"))
}

#[derive(Default)]
pub(super) struct State {
    preview: Option<Preview>,
    recent: Vec<Preview>,
    running: bool,
    fetching: bool,
    queued: Option<PathBuf>,
    delay: Option<gpui::Task<()>>,
    request: u64,
}

impl State {
    pub(super) fn text_bytes(&self) -> usize {
        self.preview
            .iter()
            .chain(&self.recent)
            .filter_map(|p| p.pdf.as_ref())
            .map(|pdf| pdf.words.bytes())
            .sum()
    }
    pub(super) fn upload_bytes(&self) -> usize {
        self.preview.as_ref().map_or(0, |p| {
            p.tiles.raster_bytes()
                + p.flow.upload_bytes()
                + p.bitmap.as_ref().map_or(0, |r| r.image.upload_bytes())
        })
    }
    pub(super) fn for_file(&self, path: &Path) -> usize {
        self.preview
            .iter()
            .chain(&self.recent)
            .filter(|p| p.source == path)
            .map(Preview::bytes)
            .sum()
    }
    pub(super) fn raster_bytes(&self) -> usize {
        self.preview
            .iter()
            .chain(&self.recent)
            .map(Preview::bytes)
            .sum()
    }
}
struct Preview {
    source: PathBuf,
    pdf: Option<Arc<Pdf>>,
    page: usize,
    bitmap: Option<Rendered>,
    // While rendering, the last raster and its detail tiles are display-only.
    // The destination already owns the text layer and annotation coordinates.
    pending: bool,
    render_token: Cancel,
    continuous: bool,
    hidden: bool,
    flow: flow::Flow,
    viewport: [f32; 2],
    dpi: f32,
    motion: Motion,
    tiles: tiles::Tiles,
    bounds: Bounds<Pixels>,
    zoom: f32,
    restore: Option<PageView>,
    scroll: Point<Pixels>,
    marker: Option<(f32, f32)>,
    text: text::Layer,
    region: reading::geometry::Region,
    error: Option<String>,
    revision: Option<(u64, u64)>,
}

pub(super) enum Update {
    Results(u64, Result<Vec<Hit>, String>, bool),
    Text(u64, Result<Arc<[text::Word]>, String>),
    Built(PathBuf, (u64, u64), Build),
    #[cfg(not(windows))]
    First(PathBuf, Cancel, Build),
    Neighbor(u64, usize, Duration, Result<Rendered, String>),
    Page(u64, Result<Rendered, String>),
    Tile(u64, tiles::Tile, Result<violet_editor::Bitmap, String>),
    Source(u64, Result<usize, String>),
    Position(u64, Result<(usize, f32, f32), String>),
}

impl Preview {
    fn release(&mut self, w: &mut Window) {
        self.flow.clear(w);
        self.pending = false;
        self.tiles.clear(w);
        if let Some(old) = self.bitmap.take() {
            old.image.release(w);
        }
    }
    fn ready(&self) -> bool {
        !self.pending && self.bitmap.is_some()
    }
    fn position(&self, p: Point<Pixels>) -> Option<(f32, f32)> {
        if self.pending {
            return None;
        }
        let bounds = self.bounds;
        let (x, y) = self.bitmap.as_ref()?.points;
        let local = p - bounds.origin;
        bounds.contains(&p).then(|| {
            (
                local.x / bounds.size.width * x,
                local.y / bounds.size.height * y,
            )
        })
    }
}

impl Violet {
    pub(super) fn showing_pdf(&self, path: &Path) -> bool {
        self.tex.preview.as_ref().is_some_and(|p| p.source == path)
    }
    pub(super) fn check_pdf(&mut self, w: &mut Window) {
        self.tex.recent.retain(|p| {
            self.docs
                .get(&p.source)
                .is_some_and(|d| p.revision == Some((d.generation, d.buffer.revision())))
        });
        if let Some(p) = &self.tex.preview
            && !self.docs.contains_key(&p.source)
        {
            self.close_preview(w);
        }
        let requested = self
            .panes
            .get(self.active)
            .filter(|p| is_pdf(&p.path))
            .or_else(|| self.panes.iter().find(|p| is_pdf(&p.path)));
        if let Some(p) = requested
            && !self.showing_pdf(&p.path)
        {
            self.pdf_for(p.path.clone(), "typeset", w);
        }
        if self.tex.preview.as_ref().is_some_and(|p| {
            is_pdf(&p.source) && !p.ready() && !self.panes.iter().any(|view| view.path == p.source)
        }) {
            self.close_preview(w);
        }
        if let Some(p) = &mut self.tex.preview {
            let hidden = if is_pdf(&p.source) {
                !self.panes.iter().any(|pane| pane.path == p.source)
            } else {
                self.panes
                    .get(self.active)
                    .is_none_or(|pane| pane.path != p.source)
            };
            if hidden != p.hidden {
                p.hidden = hidden;
                if hidden {
                    p.trim_offscreen(w);
                    p.cool(w);
                } else {
                    self.prefetch_pdf();
                }
            }
        }
    }
    fn close_preview(&mut self, w: &mut Window) {
        if let Some(mut p) = self.tex.preview.take() {
            #[cfg(not(windows))]
            if let Some(stop) = self
                .docs
                .get_mut(&p.source)
                .and_then(|d| d.reading.as_mut())
                .and_then(|r| r.waiting_for_pdf.take())
            {
                stop.stop();
            }
            p.render_token.stop();
            p.release(w)
        }
        self.tex.request += 1;
        self.tex.queued = None;
        self.tex.delay = None;
    }
    pub(super) fn debounce_tex(&mut self, cx: &mut Context<Self>) {
        let source = &self.pane().path;
        if !self.showing_pdf(source) || !is_tex(source) {
            return;
        }
        let source = source.clone();
        let wait = cx.background_executor().timer(Duration::from_millis(650));
        self.tex.delay = Some(cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |v, cx| {
                if v.showing_pdf(&source) && v.docs.contains_key(&source) {
                    v.queue_build(source);
                    cx.notify()
                }
            });
        }));
    }
    fn queue_build(&mut self, path: PathBuf) {
        if self.tex.running {
            self.tex.queued = Some(path);
            return;
        }
        let Some(d) = self.docs.get(&path) else {
            return;
        };
        let version = (d.generation, d.buffer.revision());
        let text = d.buffer.text().clone();
        let engine = self
            .config
            .tex_engine
            .clone()
            .unwrap_or_else(|| "pdflatex".into());
        #[cfg(not(windows))]
        let first = self
            .tex
            .preview
            .as_ref()
            .filter(|p| p.source == path && p.pdf.is_none())
            .map(|p| (p.page, BASE_EDGE));
        #[cfg(not(windows))]
        let stop = self
            .tex
            .preview
            .as_ref()
            .map(|p| p.render_token.clone())
            .unwrap_or_default();
        self.tex.running = self.jobs.submit(is_pdf(&path), move |events| {
            let result = if is_pdf(&path) {
                #[cfg(not(windows))]
                {
                    Pdf::open_at(path.clone(), first, &stop)
                }
                #[cfg(windows)]
                {
                    Pdf::open(path.clone()).map(|pdf| (pdf, None))
                }
            } else {
                Pdf::compile(&path, &text, &engine).map(|pdf| (pdf, None))
            };
            let _ = events.send_blocking(Event::Typeset(Update::Built(
                path,
                version,
                result
                    .map(|(pdf, first)| (Arc::new(pdf), first))
                    .map_err(|e| e.to_string()),
            )));
        });
        if !self.tex.running {
            self.message = "Build queue busy".into();
        }
    }
    fn request_page(&mut self, w: &mut Window) {
        self.show_pdf_page(w, None)
    }

    fn show_pdf_page(&mut self, w: &mut Window, initial: InitialPage) {
        let Some(p) = &mut self.tex.preview else {
            return;
        };
        let Some(pdf) = p.pdf.clone() else { return };
        p.flow.clear(w);
        p.render_token.stop();
        p.render_token = Cancel::default();
        p.pending = true;
        p.restore = None;
        if let Some(reader) = self
            .docs
            .get_mut(&p.source)
            .and_then(|d| d.reading.as_mut())
        {
            if p.bitmap.is_none() {
                p.read_place(reader.pdf_view.take());
            }
            reader.unit = p.page.saturating_sub(1);
        }
        p.region = Default::default();
        p.error = None;
        p.text.reset();
        let load_text = p.text.enabled;
        p.scroll = Default::default();
        let page = p.page;
        self.tex.request += 1;
        let id = self.tex.request;
        let token = p.render_token.clone();
        let edge = p
            .motion
            .base(p.viewport, p.dpi, p.zoom, false, Instant::now());
        if let Some((_, result)) = initial.filter(|(number, _)| *number == page) {
            self.pdf_page_ready(result, w);
        } else if !self.jobs.submit(true, move |out| {
            // A burst of jumps must not render all the superseded pages.
            if token.stopped() {
                return;
            }
            let image = pdf
                .render(page, edge, false, &token)
                .map_err(|e| e.to_string());
            if !token.stopped() {
                let _ = out.send_blocking(Event::Typeset(Update::Page(id, image)));
            }
        }) {
            p.release(w);
            p.error = Some("Page queue busy".into())
        }
        if load_text {
            self.load_text()
        }
    }
    fn pdf_page_ready(&mut self, result: Result<Rendered, String>, w: &mut Window) {
        if let Some(p) = &mut self.tex.preview {
            p.release(w);
            match result {
                Ok(image) => {
                    tracing::info!(
                        page = p.page,
                        work_base_bytes = image.image.raster_bytes(),
                        "PDF page ready"
                    );
                    image.access(p.revision.map_or(0, |r| r.0), p.page, true);
                    p.bitmap = Some(image);
                }
                Err(e) => p.error = Some(e),
            }
        }
        self.prefetch_pdf();
    }

    pub(super) fn typeset_result(
        &mut self,
        update: Update,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match update {
            Update::Results(id, result, done) if id == self.search_id => {
                match result {
                    Ok(mut hits) => {
                        let contents = self
                            .palette
                            .as_ref()
                            .is_some_and(|p| p.kind == commands::Kind::PdfOutline);
                        let count = hits.len() + self.palette.as_ref().map_or(0, |p| p.items.len());
                        tracing::info!(count, contents, "PDF results");
                        // PDF contents have their own 4096-item bound.
                        self.add_hits(id, std::mem::take(&mut hits), done);
                        if done && let Some(p) = self.palette.as_mut() {
                            if count == 0 {
                                p.note = "No results".into()
                            } else if (!contents
                                && (count >= 512
                                    || self
                                        .tex
                                        .preview
                                        .as_ref()
                                        .and_then(|p| p.pdf.as_ref())
                                        .is_some_and(|f| f.pages > 2048)))
                                || (contents && count >= 4096)
                            {
                                p.note = "Limited results".into()
                            }
                        }
                    }
                    Err(e) => {
                        if let Some(p) = &mut self.palette {
                            p.note = e;
                            p.busy = false;
                        }
                    }
                }
            }
            Update::Text(id, result) if id == self.tex.request => self.set_text(result),
            #[cfg(not(windows))]
            Update::First(path, stop, result) if !stop.stopped() => {
                // Loaded and First can arrive in the same event drain.
                self.check_pdf(w);
                let Some(d) = self.docs.get_mut(&path) else {
                    return;
                };
                if d.reading
                    .as_mut()
                    .is_some_and(|r| r.waiting_for_pdf.take().is_some())
                {
                    let version = (d.generation, d.buffer.revision());
                    self.install_pdf(path, version, result, w);
                }
            }
            Update::Built(path, version, result) => {
                self.tex.running = false;
                if let Some(next) = self.tex.queued.take() {
                    self.queue_build(next);
                    return;
                }
                self.install_pdf(path, version, result, w);
            }
            Update::Page(id, result) if id == self.tex.request => {
                self.pdf_page_ready(result, w);
            }
            Update::Neighbor(id, page, elapsed, result) => {
                self.neighbor_ready(id, page, elapsed, result, w, cx)
            }
            Update::Tile(id, key, result) if id == self.tex.request => {
                if let Some(p) = &mut self.tex.preview {
                    p.tiles.ready(key, result, w, "PDF");
                    if let Some(cache) = &self.chrome {
                        cache.scrolled(cx)
                    } else {
                        cx.notify()
                    }
                }
            }
            Update::Source(id, result) if id == self.tex.request => {
                if let Some(p) = &self.tex.preview
                    && self.sync_available()
                {
                    match result {
                        Ok(line) => self.switch(p.source.clone(), Some(line), false, true),
                        Err(e) => self.message = e,
                    }
                }
            }
            Update::Position(id, result) if id == self.tex.request && self.sync_available() => {
                match result {
                    Ok((page, x, y)) => {
                        let p = self.tex.preview.as_mut().unwrap();
                        p.marker = Some((x, y));
                        p.zoom = 1.;
                        p.scroll = Default::default();
                        if page != p.page {
                            p.page = page;
                            self.request_page(w)
                        }
                    }
                    Err(e) => self.message = e,
                }
            }
            _ => {}
        }
    }
    fn install_pdf(&mut self, path: PathBuf, version: (u64, u64), result: Build, w: &mut Window) {
        if !self
            .docs
            .get(&path)
            .is_some_and(|d| (d.generation, d.buffer.revision()) == version)
        {
            return;
        }
        #[cfg(windows)]
        let result = result.map_err(|message| self.tr(&message).to_owned());
        let Some(p) = self.tex.preview.as_mut().filter(|p| p.source == path) else {
            return;
        };
        match result {
            Ok((pdf, first)) => {
                p.page = p.page.min(pdf.pages);
                p.revision = Some(version);
                p.pdf = Some(pdf);
                p.error = None;
                p.marker = None;
                self.show_pdf_page(w, first);
            }
            Err(e) => {
                let error = e.replacen("./main.tex:", &format!("{}:", filename(&path)), 1);
                p.error = Some(error.clone());
                self.message = error;
            }
        }
    }
    fn sync_available(&self) -> bool {
        let Some(p) = &self.tex.preview else {
            return false;
        };
        self.panes
            .get(self.active)
            .is_some_and(|pane| pane.path == p.source)
            && is_tex(&p.source)
            && p.revision == Some((self.current().generation, self.current().buffer.revision()))
    }
    fn sync_pdf(&mut self, at: Option<Point<Pixels>>) {
        if !self.sync_available() {
            self.message = "Compile the current revision first".into();
            return;
        }
        let p = self.tex.preview.as_ref().unwrap();
        let Some(pdf) = p.pdf.clone() else { return };
        let point = at.and_then(|pos| p.position(pos));
        if at.is_some() && point.is_none() {
            return;
        }
        let page = p.page;
        let line = self
            .current()
            .buffer
            .text()
            .byte_to_line(self.pane().cursor())
            + 1;
        let id = self.tex.request;
        if !self.jobs.submit(false, move |events| {
            let update = if let Some((x, y)) = point {
                Update::Source(id, pdf.reverse(page, x, y).map_err(|e| e.to_string()))
            } else {
                Update::Position(id, pdf.forward(line).map_err(|e| e.to_string()))
            };
            let _ = events.send_blocking(Event::Typeset(update));
        }) {
            self.message = "Sync queue busy".into()
        }
    }
    pub(super) fn pdf_command(&mut self, id: &str, w: &mut Window) {
        self.pdf_for(self.pane().path.clone(), id, w);
    }
    fn pdf_for(&mut self, path: PathBuf, id: &str, w: &mut Window) {
        if id == "typeset" {
            #[cfg(windows)]
            if path.is_absolute() && is_tex(&path) {
                let pdf = path.with_extension("pdf");
                if pdf.is_file() {
                    self.open(pdf, None, true, false);
                } else {
                    self.message = self
                        .tr("Compile externally and open the PDF next to the TeX source")
                        .into();
                }
                return;
            }
            if !path.is_absolute()
                || !(is_tex(&path) || is_pdf(&path))
                || self
                    .docs
                    .get(&path)
                    .is_none_or(|doc| is_tex(&path) && doc.len > ws::EDIT_LIMIT)
            {
                self.message = "Select a local TeX source or PDF".into();
                return;
            }
            if !self.showing_pdf(&path) {
                if self.switch_pdf_preview(&path, w) {
                    return;
                }
                self.tex.preview = Some(Preview {
                    source: path.clone(),
                    pdf: None,
                    page: self.docs[&path].reading.as_ref().map_or(1, |r| r.unit + 1),
                    region: Default::default(),
                    bitmap: None,
                    pending: false,
                    render_token: Cancel::default(),
                    continuous: is_pdf(&path) && self.config.pdf_continuous.unwrap_or(true),
                    hidden: false,
                    flow: Default::default(),
                    viewport: [0., 0.],
                    dpi: w.scale_factor(),
                    motion: Motion::default(),
                    tiles: Default::default(),
                    bounds: Default::default(),
                    zoom: 1.,
                    restore: None,
                    scroll: Default::default(),
                    marker: None,
                    text: Default::default(),
                    error: None,
                    revision: None,
                });
            }
            self.tex.delay = None;
            #[cfg(not(windows))]
            if self
                .docs
                .get(&path)
                .and_then(|d| d.reading.as_ref())
                .is_some_and(|r| r.waiting_for_pdf.is_some())
            {
                return;
            }
            self.queue_build(path);
            return;
        }
        if !self.showing_pdf(&path) {
            return;
        }
        if id == "pdf-flow" && is_pdf(&path) {
            let p = self.tex.preview.as_mut().unwrap();
            p.continuous = !p.continuous;
            p.flow.clear(w);
            self.config.pdf_continuous = Some(p.continuous);
            let change = settings::Change::PdfContinuous(p.continuous);
            self.persist_setting(Some(change));
            self.prefetch_pdf();
            return;
        }
        if id == "pdf-close" {
            self.close_preview(w);
            if is_pdf(&path) {
                self.close(&path, false)
            }
            return;
        }
        if matches!(id, "pdf-select" | "pdf-region") {
            let p = self.tex.preview.as_mut().unwrap();
            let enabled = id == "pdf-select" && (is_pdf(&p.source) || !p.text.enabled);
            if enabled == p.text.enabled {
                return;
            }
            p.region = Default::default();
            p.text.enabled = enabled;
            p.text.reset();
            if p.text.enabled {
                self.load_text()
            }
            return;
        }
        if id == "sync-pdf" {
            self.sync_pdf(None);
            return;
        }
        if matches!(id, "pdf-next" | "pdf-prev") && self.step_cached(id == "pdf-next", w) {
            return;
        }
        let p = self.tex.preview.as_mut().unwrap();
        let Some(pdf) = &p.pdf else { return };
        let old = p.page;
        match id {
            "pdf-prev" => p.page = p.page.saturating_sub(1).max(1),
            "pdf-next" => p.page = (p.page + 1).min(pdf.pages),
            "pdf-in" => p.zoom = (p.zoom * 1.25).min(4.),
            "pdf-out" => p.zoom = (p.zoom / 1.25).max(0.5),
            "pdf-fit" => {
                p.zoom = 1.;
                p.scroll = Default::default()
            }
            _ => {}
        }
        if old != p.page {
            p.marker = None;
            self.request_page(w)
        }
    }

    pub(crate) fn pdf_pages(&self) -> Option<usize> {
        self.tex.preview.as_ref()?.pdf.as_ref().map(|p| p.pages)
    }
    fn pdf_toolbar(
        &self,
        preview: &Preview,
        standalone: bool,
        index: usize,
        cx: &Context<Self>,
    ) -> Div {
        let t = self.theme;
        let width = if standalone {
            self.pane_width(index)
        } else {
            self.docks.frame.center * 0.5
        };
        let busy = if standalone {
            preview.pdf.is_none() && preview.error.is_none()
        } else {
            self.tex.running
        };
        let progress = match (standalone, busy, preview.pending) {
            (true, true, _) => self.tr("Opening PDF…"),
            (false, true, _) => self.tr("Building…"),
            (_, false, true) => self.tr("Loading page…"),
            _ => "",
        };
        let mut bar = div()
            .flex()
            .items_center()
            .h(px(34.))
            .px_1()
            .gap_1()
            .flex_shrink_0()
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .bg(rgb(t.paper))
            .overflow_hidden()
            .child(self.tool("pdf-prev", Icon::ChevronLeft, false, cx))
            .when_some(preview.pdf.as_ref(), |s, pdf| {
                if standalone {
                    s.child(self.unit_button(preview.page, pdf.pages, false, cx))
                } else {
                    s.child(format!("{} / {}", preview.page, pdf.pages))
                }
            })
            .child(self.tool("pdf-next", Icon::ChevronRight, false, cx))
            .when(standalone, |s| {
                s.child(if width > 960. {
                    self.text_tool(
                        "pdf-flow",
                        "Continuous scrolling",
                        Icon::Layers,
                        preview.continuous,
                        cx,
                    )
                } else {
                    self.tool("pdf-flow", Icon::Layers, preview.continuous, cx)
                })
            })
            .child(div().flex_1().min_w_0().truncate().child(progress));
        let width = width
            - if !standalone {
                0.
            } else if width <= 960. {
                32.
            } else if self.chinese() {
                92.
            } else {
                160.
            };
        bar = bar
            .when(width > 390., |s| {
                s.child(self.tool("pdf-find", Icon::Search, false, cx))
            })
            .when(width > 508., |s| {
                s.child(self.tool("pdf-contents", Icon::ListTree, false, cx))
            })
            .child(if width > 650. {
                self.text_tool(
                    "pdf-select",
                    "Select text",
                    Icon::TextSelect,
                    preview.text.enabled,
                    cx,
                )
            } else {
                self.tool("pdf-select", Icon::TextSelect, preview.text.enabled, cx)
            });
        if standalone {
            bar = bar.child(if width > 650. {
                self.text_tool(
                    "pdf-region",
                    "Area",
                    Icon::Square,
                    !preview.text.enabled,
                    cx,
                )
            } else {
                self.tool("pdf-region", Icon::Square, !preview.text.enabled, cx)
            });
            bar = self.annotation_tools(
                bar,
                width > if self.chinese() { 790. } else { 895. },
                width > 490.,
                cx,
            );
        }
        for (id, sym) in [
            ("pdf-out", Icon::Minus),
            ("pdf-fit", Icon::Maximize),
            ("pdf-in", Icon::Plus),
            ("pdf-close", Icon::X),
        ] {
            let cutoff = match id {
                "pdf-close" => 0.,
                "pdf-fit" => 518.,
                _ => 425.,
            };
            if width > cutoff {
                bar = bar.child(self.tool(id, sym, false, cx));
            }
        }
        bar
    }
    pub(super) fn pdf_pane(&self, standalone: bool, index: usize, cx: &Context<Self>) -> Div {
        let preview = self.tex.preview.as_ref().unwrap();
        let t = self.theme;
        let owner = self.panes[index].id;
        let bar = self
            .pdf_toolbar(preview, standalone, index, cx)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, w, cx| {
                    if v.panes.get(index).is_some_and(|p| p.id == owner)
                        && v.active != index
                        && v.ime.is_none()
                    {
                        v.active = index;
                        v.focus.focus(w, cx);
                        cx.notify();
                    }
                }),
            );
        let entity = cx.entity();
        let page = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                entity.update(cx, |v, cx| {
                    let Some(p) = &mut v.tex.preview else { return };
                    p.viewport = [bounds.size.width.into(), bounds.size.height.into()];
                    p.dpi = w.scale_factor();
                    let Some(rendered) = &mut p.bitmap else {
                        return;
                    };
                    let bmp = rendered.image.display();
                    if p.pending {
                        // Keep the last painted position even if navigation reset zoom/pan.
                        let rect = p.bounds;
                        if !rect.is_empty() {
                            w.with_content_mask(Some(ContentMask { bounds }), |w| {
                                let _ = w.paint_image(
                                    rect,
                                    rect,
                                    Default::default(),
                                    bmp.image.clone(),
                                    0,
                                    false,
                                );
                                p.tiles.paint_cached(rect, w);
                            });
                        }
                        return;
                    }
                    let dims = flow::dimensions(rendered, bounds, p.zoom);
                    p.position_page(dims);
                    let center = point(
                        (bounds.size.width - dims.width) * 0.5,
                        (bounds.size.height - dims.height) * 0.5,
                    );
                    p.scroll.x = p
                        .scroll
                        .x
                        .clamp(center.x.min(px(0.)), (-center.x).max(px(0.)));
                    if p.continuous {
                        p.layout_flow(bounds, dims.height);
                    } else {
                        p.scroll.y = p
                            .scroll
                            .y
                            .clamp(center.y.min(px(0.)), (-center.y).max(px(0.)));
                    }
                    let rect = Bounds::new(bounds.origin + center + p.scroll, dims);
                    p.bounds = rect;
                    w.with_content_mask(Some(ContentMask { bounds }), |w| {
                        let rendered = p.bitmap.as_mut().unwrap();
                        let points = if standalone {
                            (1., 1.)
                        } else {
                            rendered.points
                        };
                        let bmp = rendered.image.display();
                        let base = bmp.w.max(bmp.h);
                        let _ = w.paint_image(
                            rect,
                            rect,
                            Default::default(),
                            bmp.image.clone(),
                            0,
                            false,
                        );
                        if p.continuous {
                            p.paint_neighbors(
                                v.docs
                                    .get(&p.source)
                                    .and_then(|d| d.reading.as_ref())
                                    .map(|r| r.notes.as_ref()),
                                w,
                            );
                        }
                        let request = v.tex.request;
                        p.tiles.settle = p.motion.settle(Instant::now(), p.viewport[1]);
                        p.tiles.paint(rect, bounds, base, w, cx, move |v, key| {
                            if request != v.tex.request {
                                return;
                            }
                            let Some(p) = v.tex.preview.as_mut() else {
                                return;
                            };
                            let Some(pdf) = p.pdf.clone() else { return };
                            let page = p.page;
                            p.tiles.submit(key, &v.jobs, move |token| {
                                let tile = if token.stopped() {
                                    Err(String::new())
                                } else {
                                    pdf.render_tile(page, key, &token)
                                        .map_err(|e| e.to_string())
                                };
                                Event::Typeset(Update::Tile(request, key, tile))
                            });
                        });
                        if let Some(reader) =
                            v.docs.get(&p.source).and_then(|d| d.reading.as_deref())
                        {
                            annotations::paint(
                                p.page - 1,
                                &p.region,
                                &reader.notes,
                                rect,
                                bounds,
                                w,
                            );
                        }
                        p.text.paint(rect, w);
                        if let Some((x, y)) = p.marker {
                            let (width, height) = points;
                            let pos = rect.origin
                                + point(dims.width * (x / width), dims.height * (y / height));
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(rect.origin.x, pos.y - px(11.)),
                                    size(rect.size.width, px(15.)),
                                ),
                                rgba(0xd9775744),
                            ));
                            w.paint_quad(fill(
                                Bounds::new(point(pos.x, pos.y - px(11.)), size(px(2.), px(15.))),
                                rgb(t.accent),
                            ));
                        }
                    });
                });
            },
        )
        .size_full();
        let mut panel = div()
            .flex()
            .flex_col()
            .min_w_0()
            .h_full()
            .bg(rgb(t.panel))
            .overflow_hidden()
            .min_w_0()
            .when(standalone && index == 0 && self.panes.len() > 1, |d| {
                d.w(relative(self.split))
            })
            .when(standalone && (index > 0 || self.panes.len() == 1), |d| {
                d.flex_1()
            })
            .when(!standalone, |d| {
                d.w(relative(0.5))
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(rgb(t.line))
            })
            .child(bar);
        if let Some(err) = &preview.error {
            let line = engine::diagnostic(err).map(|item| item.0);
            panel = panel.child(
                div()
                    .id("tex-error")
                    .text_size(px(13.))
                    .p_2()
                    .text_color(rgb(t.accent))
                    .bg(rgb(t.raised))
                    .child(err.clone())
                    .when_some(line, |d, line| {
                        d.cursor_pointer().on_click(cx.listener(move |v, _, _, cx| {
                            let path = v.pane().path.clone();
                            v.switch(path, Some(line), false, true);
                            cx.notify();
                        }))
                    }),
            );
        }
        panel.child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(page)
                .on_scroll(cx.listener(|v, e: &ScrollEvent, w, cx| {
                    if let Some(p) = &mut v.tex.preview {
                        let delta = e.delta.pixel_delta(px(30.));
                        if p.continuous && !e.modifiers.shift {
                            p.scroll.x += delta.x;
                            let before = p.page;
                            v.scroll_pdf(delta.y.into(), w);
                            if let Some(cache) = &v.chrome
                                && v.tex.preview.as_ref().is_some_and(|p| p.page == before)
                            {
                                cache.scrolled(cx);
                            } else {
                                cx.notify();
                            }
                            return;
                        }
                        if !e.modifiers.shift
                            && p.zoom <= 1.
                            && p.ready()
                            && let Some(r) =
                                v.docs.get_mut(&p.source).and_then(|d| d.reading.as_mut())
                            && r.wheel.turn(delta.y.into(), true, Instant::now())
                        {
                            let path = p.source.clone();
                            v.pdf_for(
                                path,
                                if delta.y < px(0.) {
                                    "pdf-next"
                                } else {
                                    "pdf-prev"
                                },
                                w,
                            );
                            cx.notify();
                            return;
                        }
                        if e.modifiers.shift {
                            p.scroll.x += delta.y
                        } else {
                            p.scroll += delta
                        }
                        cx.notify();
                    }
                }))
                .when(standalone || preview.text.enabled, |d| {
                    d.cursor_text().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                            if !v.panes.get(index).is_some_and(|p| p.id == owner) || v.ime.is_some()
                            {
                                return;
                            }
                            if v.active != index {
                                v.dismiss();
                                v.active = index;
                                v.focus.focus(w, cx);
                                cx.notify();
                            }
                            v.focus_at(e.position, w);
                            if v.pdf_select(e.position, true) {
                                cx.notify();
                            }
                        }),
                    )
                })
                .when(!standalone && !preview.text.enabled, |d| {
                    d.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| {
                            v.sync_pdf(Some(e.position));
                            cx.notify();
                        }),
                    )
                }),
        )
    }
}
