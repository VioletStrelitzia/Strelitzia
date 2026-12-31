//! Interactive text and search borrow the same bounded set of page boxes.
use super::*;
use anyhow::{Result, ensure};
use gpui::{fill, rgba};
use std::process::Command;
use ws::utility::{executable, run_tool};

pub(crate) use violet_reader::text::Word;
use violet_reader::text::{MAX_MATCHES, MAX_PAGES, SearchText, TextCache, join, pages};

#[derive(Default)]
pub(super) struct Words(std::sync::Mutex<TextCache>);
impl Words {
    pub fn get(&self, page: usize) -> Option<Arc<[Word]>> {
        self.0.lock().ok()?.get(page)
    }
    pub fn insert(&self, page: usize, words: Arc<[Word]>) {
        if let Ok(mut c) = self.0.lock() {
            c.insert(page, words)
        }
    }
    pub fn bytes(&self) -> usize {
        self.0.lock().map_or(0, |c| c.bytes())
    }
    pub fn clear(&self) {
        if let Ok(mut cache) = self.0.lock() {
            cache.clear()
        }
    }
}

#[derive(Default)]
pub(super) struct Layer {
    words: Arc<[Word]>,
    lines: Vec<Line>,
    selected: Option<(usize, usize)>,
    pub enabled: bool,
    token: Cancel,
    click: reading::geometry::Region,
    pending_drag: Option<[(f32, f32); 2]>,
}
impl Drop for Layer {
    fn drop(&mut self) {
        self.token.stop()
    }
}
struct Line {
    first: usize,
    end: usize,
    top: f32,
    bottom: f32,
    through: f32,
}

fn extract(pdf: &Pdf, from: usize, to: usize, stop: &Cancel) -> Result<Vec<Vec<Word>>> {
    ensure!(
        from >= 1 && to <= pdf.pages && from <= to,
        "Invalid page range"
    );
    let mut cmd = Command::new(executable("pdftotext")?);
    cmd.args([
        "-q",
        "-bbox",
        "-f",
        &from.to_string(),
        "-l",
        &to.to_string(),
    ])
    .arg(&pdf.path)
    .arg("-");
    tracing::info!(work_text_batches = 1, "PDF extract");
    let out = run_tool(cmd, None, 8 << 20, stop)?;
    let words = pages(std::str::from_utf8(&out)?)?;
    ensure!(words.len() == to - from + 1, "Unexpected PDF page count");
    Ok(words)
}

fn outline(pdf: &Pdf, stop: &Cancel) -> Result<Vec<Hit>> {
    let mut cmd = Command::new(executable("mutool")?);
    cmd.arg("show").arg(&pdf.path).arg("outline");
    let out = run_tool(cmd, None, 512 << 10, stop)?;
    let content = std::str::from_utf8(&out)?;
    let mut named = HashMap::new();
    if content.contains("#nameddest=") {
        let mut cmd = Command::new(executable("pdfinfo")?);
        cmd.arg("-dests").arg(&pdf.path);
        let raw = run_tool(cmd, None, 2 << 20, stop)?;
        for s in std::str::from_utf8(&raw)?.lines() {
            if let Some(n) = s
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                && let Some((_, name)) = s.split_once('"')
            {
                named.insert(name.trim_end_matches('"').to_owned(), n);
            }
        }
    }
    let mut entries = vec![];
    for line in content.lines() {
        let Some((_, s)) = line.split_once('"') else {
            continue;
        };
        let Some((title, dest)) = s.rsplit_once('"') else {
            continue;
        };
        let dest = dest.trim();
        let page = dest
            .strip_prefix("#page=")
            .and_then(|n| n.split('&').next()?.parse::<usize>().ok())
            .or_else(|| {
                dest.strip_prefix("#nameddest=")
                    .and_then(|key| named.get(key).copied())
            });
        if let Some(page) = page.filter(|n| (1..=pdf.pages).contains(n)) {
            entries.push(Hit {
                path: pdf.path.clone(),
                line: page,
                label: title.chars().take(200).collect(),
                score: 0,
            });
        }
        if entries.len() == 4096 {
            break;
        }
    }
    Ok(entries)
}

fn search(
    pdf: &Pdf,
    q: &str,
    stop: &Cancel,
    mut publish: impl FnMut(Vec<Hit>),
) -> Result<Vec<Hit>> {
    ensure!(q.len() <= 4096 && !q.is_empty(), "Invalid query length");
    let needle = q.to_lowercase();
    let mut hits = Vec::new();
    let mut index = SearchText::default();
    let mut total = 0;
    let count = pdf.pages.min(MAX_PAGES);
    for first in (1..=count).step_by(16) {
        if stop.stopped() {
            break;
        }
        let last = (first + 15).min(count);
        let batch = extract(pdf, first, last, stop)?;
        for (i, words) in batch.into_iter().enumerate() {
            if stop.stopped() {
                return Ok(vec![]);
            }
            index.rebuild(&words);
            let page = first + i;
            let previous = total;
            for range in index.matches(&needle) {
                let (a, b) = (range.start, range.end - 1);
                let label = join(&words[a.saturating_sub(4)..words.len().min(b + 8)], 200)
                    .replace('\n', " ");
                hits.push(Hit {
                    path: pdf.path.clone(),
                    line: page,
                    score: ((a as u32 + 1) << 16) | (b as u32 + 1),
                    label,
                });
                total += 1;
                if total == MAX_MATCHES {
                    break;
                }
            }
            if previous != total {
                pdf.words.insert(page, words.into());
            }
            if total == MAX_MATCHES {
                return Ok(hits);
            }
            if previous == 0 && total > 0 && page < count {
                publish(std::mem::take(&mut hits))
            }
        }
        if !hits.is_empty() && last < count {
            publish(std::mem::take(&mut hits))
        }
    }
    Ok(hits)
}

impl Layer {
    pub(super) fn reset(&mut self) {
        self.token.stop();
        self.pending_drag = None;
        self.token = Cancel::default();
        self.selected = None;
        self.words = Arc::default();
        self.lines.clear();
    }
    /// Build short runs in extraction order, then index their vertical
    /// extents. Preserve original word indices for copying and annotations.
    fn set_words(&mut self, words: impl Into<Arc<[Word]>>) {
        self.words = words.into();
        self.lines.clear();
        for (i, word) in self.words.iter().enumerate() {
            let [_, top, _, bottom] = word.coords;
            if let Some(last) = self.lines.last_mut() {
                let overlap = last.bottom.min(bottom) - last.top.max(top);
                if overlap > 0.5 * (bottom - top).min(last.bottom - last.top) {
                    last.top = last.top.min(top);
                    last.bottom = last.bottom.max(bottom);
                    last.end = i + 1;
                    continue;
                }
            }
            self.lines.push(Line {
                first: i,
                end: i + 1,
                top,
                bottom,
                through: bottom,
            });
        }
        self.lines.sort_unstable_by(|a, b| a.top.total_cmp(&b.top));
        let mut through = f32::NEG_INFINITY;
        for line in &mut self.lines {
            through = through.max(line.bottom);
            line.through = through;
        }
    }

    /// Dragging beyond a short line should reach its last word, even when
    /// the header or a longer adjacent line is closer on the horizontal axis.
    fn nearest(&self, (x, y): (f32, f32), start: bool) -> Option<usize> {
        let split = self.lines.partition_point(|l| l.top <= y);
        let mut best = (f32::INFINITY, f32::INFINITY);
        let mut index = None;
        for above in [true, false] {
            let mut lines = if above {
                &self.lines[..split]
            } else {
                &self.lines[split..]
            };
            while let Some((line, rest)) = if above {
                lines.split_last()
            } else {
                lines.split_first()
            } {
                lines = rest;
                let limit = if start { best.0.min(0.012) } else { best.0 };
                if y - line.through > limit || line.top - y > limit {
                    break;
                }
                let dy = (y - y.clamp(line.top, line.bottom)).abs();
                if dy > best.0
                    || start && dy > (0.25 * (line.bottom - line.top)).clamp(0.003, 0.012)
                {
                    continue;
                }
                for (offset, word) in self.words[line.first..line.end].iter().enumerate() {
                    let [left, _, right, _] = word.coords;
                    let dx = (x - x.clamp(left, right)).abs();
                    if (!start || dx <= 0.025) && (dy, dx) < best {
                        best = (dy, dx);
                        index = Some(line.first + offset);
                        if best == (0., 0.) {
                            return index;
                        }
                    }
                }
            }
        }
        index
    }
    fn range(&self) -> Option<Range<usize>> {
        let (a, b) = self.selected?;
        (a.max(b) < self.words.len()).then(|| a.min(b)..a.max(b) + 1)
    }
    pub(super) fn passage(&self) -> Result<(reading::Anchor, String)> {
        let Some(r) = self.range() else {
            return Ok((reading::Anchor::Page, String::new()));
        };
        let mut boxes: Vec<[f32; 4]> = vec![];
        let quote = join(&self.words[r.clone()], 320);
        for word in &self.words[r] {
            let [x, y, right, bottom] = word.coords.map(|c| c.clamp(0., 1.));
            if x >= right || y >= bottom {
                continue;
            }
            if let Some(last) = boxes.last_mut()
                && (last[1] - y).abs() < 0.002
                && (last[3] - bottom).abs() < 0.002
                && x >= last[0]
                && x - last[2] < 0.025
            {
                last[2] = right.max(last[2]);
            } else {
                ensure!(boxes.len() < reading::MAX_BOXES, "Select a smaller passage");
                boxes.push([x, y, right, bottom]);
            }
        }
        ensure!(!boxes.is_empty(), "Select a passage to highlight");
        Ok((reading::Anchor::Pdf(boxes), quote))
    }
    pub(super) fn paint(&self, rect: Bounds<Pixels>, w: &mut Window) {
        let Some(r) = self.range() else { return };
        for word in &self.words[r] {
            let [x, y, right, bottom] = word.coords;
            let origin = rect.origin + point(rect.size.width * x, rect.size.height * y);
            w.paint_quad(fill(
                Bounds::new(
                    origin,
                    size(
                        rect.size.width * (right - x),
                        rect.size.height * (bottom - y),
                    ),
                ),
                rgba(0x528de860),
            ));
        }
    }
}

impl Violet {
    pub(crate) fn pdf_query(&mut self, id: u64, contents: bool, query: String) {
        let Some(p) = self.tex.preview.as_ref() else {
            return;
        };
        let Some(pdf) = p.pdf.clone() else { return };
        if !contents && query.trim().is_empty() {
            return;
        }
        let token = Cancel::default();
        self.search = token.clone();
        if let Some(p) = self.palette.as_mut() {
            p.busy = true
        }
        if !self.jobs.submit(false, move |tx| {
            if !contents {
                std::thread::sleep(Duration::from_millis(50))
            }
            if token.stopped() {
                return;
            }
            let result = if contents {
                outline(&pdf, &token).map(|mut items| {
                    let q = query.to_lowercase();
                    items.retain(|h| h.label.to_lowercase().contains(&q));
                    items
                })
            } else {
                search(&pdf, query.trim(), &token, |hits| {
                    if !token.stopped() {
                        let _ =
                            tx.send_blocking(Event::Typeset(Update::Results(id, Ok(hits), false)));
                    }
                })
            };
            if !token.stopped() {
                let _ = tx.send_blocking(Event::Typeset(Update::Results(
                    id,
                    result.map_err(|e| e.to_string()),
                    true,
                )));
            }
        }) && let Some(p) = self.palette.as_mut()
        {
            p.busy = false;
            p.note = "Search queue busy".into()
        }
    }
    pub(crate) fn pdf_visit(&mut self, h: Hit, w: &mut Window) {
        self.dismiss();
        let Some(p) = self.tex.preview.as_mut() else {
            return;
        };
        if !p
            .pdf
            .as_ref()
            .is_some_and(|pdf| pdf.path == h.path && (1..=pdf.pages).contains(&h.line))
        {
            return;
        }
        let need_text =
            h.score != 0 && !p.text.enabled && p.page == h.line && (p.ready() || p.pending);
        p.text.enabled |= h.score != 0;
        // A search result, a note and a typed page number can reuse the same
        // bitmap. Only a newly activated text layer needs another request.
        self.visit_pdf_note(h.line, w);
        if need_text {
            self.load_text();
        }
        if h.score != 0
            && let Some(p) = &mut self.tex.preview
        {
            p.text.selected = Some((
                ((h.score >> 16) - 1) as usize,
                ((h.score & 65535) - 1) as usize,
            ));
        }
    }
    pub(super) fn load_text(&mut self) {
        let Some(p) = &mut self.tex.preview else {
            return;
        };
        let Some(pdf) = p.pdf.clone() else { return };
        let id = self.tex.request;
        let token = p.text.token.clone();
        let page = p.page;
        if let Some(words) = pdf.words.get(page) {
            tracing::info!(work_text_reuse = 1, "PDF reusable text");
            self.set_text(Ok(words));
            return;
        }
        if !self.jobs.submit(true, move |tx| {
            if token.stopped() {
                return;
            }
            let result = extract(&pdf, page, page, &token)
                .map(|mut v| Arc::from(v.pop().unwrap_or_default()))
                .map_err(|e| e.to_string());
            if !token.stopped() {
                let _ = tx.send_blocking(Event::Typeset(Update::Text(id, result)));
            }
        }) {
            self.message = "File queue busy".into()
        }
    }
    pub(super) fn set_text(&mut self, result: Result<Arc<[Word]>, String>) {
        if let Some(p) = &mut self.tex.preview
            && p.text.enabled
        {
            match result {
                Ok(words) => {
                    tracing::info!(page = p.page, words = words.len(), "PDF text layer");
                    if words.is_empty() {
                        if is_pdf(&p.source) {
                            p.text.enabled = false;
                        }
                        self.message = "No text layer on this page".into()
                    }
                    if let Some(pdf) = &p.pdf {
                        pdf.words.insert(p.page, words.clone());
                    }
                    p.text.set_words(words);
                    if let Some([start, end]) = p.text.pending_drag.take() {
                        p.text.selected = p
                            .text
                            .nearest(start, true)
                            .map(|a| (a, p.text.nearest(end, false).unwrap_or(a)));
                    }
                }
                Err(e) => {
                    if is_pdf(&p.source) {
                        p.text.enabled = false;
                    }
                    self.message = e;
                }
            }
        }
    }
    pub(crate) fn pdf_select(&mut self, pos: Point<Pixels>, start: bool) -> bool {
        let Some(p) = self
            .tex
            .preview
            .as_mut()
            .filter(|p| p.text.enabled || is_pdf(&p.source))
        else {
            return false;
        };
        let Some((x, y)) = p.position(pos) else {
            return false;
        };
        let Some((w, h)) = p.bitmap.as_ref().map(|b| b.points) else {
            return false;
        };
        p.text.click.drag((x / w, y / h), start);
        if !p.text.enabled {
            p.region
                .drag(((x / w).clamp(0., 1.), (y / h).clamp(0., 1.)), start);
            if start {
                self.drag = Some(Drag::Pdf);
            }
            return true;
        }
        // A drag on an adjacent page can start before extraction finishes.
        if p.text.words.is_empty() {
            let at = (x / w, y / h);
            if start {
                p.text.pending_drag = Some([at, at]);
            } else if let Some(pair) = &mut p.text.pending_drag {
                pair[1] = at;
            }
        }
        let Some(index) = p.text.nearest((x / w, y / h), start) else {
            if start {
                p.text.selected = None;
                self.drag = Some(Drag::Pdf);
            }
            return start;
        };
        if start {
            p.text.selected = Some((index, index));
            self.drag = Some(Drag::Pdf);
        } else if let Some((_, b)) = &mut p.text.selected {
            *b = index
        }
        true
    }
    pub(crate) fn pdf_click(&self) -> Option<(f32, f32)> {
        self.tex.preview.as_ref()?.text.click.click()
    }
    pub(crate) fn pdf_copy(&self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.tex.preview.as_ref().filter(|p| {
            p.text.enabled
                && self
                    .panes
                    .get(self.active)
                    .is_some_and(|a| a.path == p.source)
        }) else {
            return false;
        };
        let Some(r) = p.text.range() else {
            return false;
        };
        let text = join(&p.text.words[r], usize::MAX);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        true
    }
    pub(crate) fn clear_pdf_selection(&mut self) {
        if let Some(p) = &mut self.tex.preview {
            p.region = Default::default();
            p.text.pending_drag = None;
            p.text.selected = None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_past_a_short_title_stays_on_that_line_and_blank_clicks_clear() {
        let mut layer = Layer::default();
        let word = |text: &str, coords| Word {
            label: text.into(),
            coords,
            aspect: 1.,
        };
        layer.set_words(vec![
            word("HEADER", [0.81, 0.05, 0.92, 0.07]),
            word("A", [0.08, 0.13, 0.12, 0.17]),
            word("title", [0.14, 0.13, 0.67, 0.17]),
            word("Paragraph", [0.08, 0.20, 0.90, 0.23]),
        ]);
        assert_eq!(layer.nearest((0.09, 0.15), true), Some(1));
        assert_eq!(layer.nearest((0.92, 0.15), false), Some(2));
        assert_eq!(layer.nearest((0.92, 0.15), true), None);
        assert_eq!(layer.nearest((0.1, 0.22), true), Some(3));
        assert_eq!(layer.nearest((0.5, 0.72), true), None);
        layer.reset();
        assert_eq!(layer.nearest((0.2, 0.15), false), None);
    }

    #[test]
    fn normalized_word_bounds_ignore_markup() {
        let source = r#"<page width="400" height="600"><word xMin="100" yMin="300" xMax="150" yMax="360">&amp;&lt;</word></page>"#;
        let items = pages(source).unwrap();
        assert_eq!(&*items[0][0].label, "&<");
        assert_eq!(items[0][0].coords, [0.25, 0.5, 0.375, 0.6]);
        assert!(pages(&source.replace("300", "NaN")).is_err())
    }
}
