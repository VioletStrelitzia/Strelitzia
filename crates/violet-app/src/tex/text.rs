//! PDF content is requested explicitly. Only the active page's word boxes
//! survive a query. Coordinates are normalized to the displayed page.
use super::*;
use anyhow::{Context as _, Result, ensure};
use std::process::Command;
use ws::utility::{executable, run_tool};

const MAX_WORDS: usize = 65_535;
const MAX_MATCHES: usize = 512;
const MAX_PAGES: usize = 2048;
#[derive(Default)]
pub(super) struct Layer {
    words: Vec<Word>,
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

pub(crate) struct Word {
    label: String,
    coords: [f32; 4],
}

fn number(tag: &str, key: &str) -> Result<f32> {
    let (_, s) = tag.split_once(key).context("Missing coordinate")?;
    let n: f32 = s.split_once('"').context("Missing end quote")?.0.parse()?;
    ensure!(n.is_finite(), "Invalid coordinate");
    Ok(n)
}
fn pages(data: &str) -> Result<Vec<Vec<Word>>> {
    let mut pages = vec![];
    for chunk in data.split("<page ").skip(1) {
        let (content, _) = chunk.split_once("</page>").context("Incomplete page")?;
        let (tag, body) = content.split_once('>').context("Missing page size")?;
        let width = number(tag, "width=\"")?;
        let height = number(tag, "height=\"")?;
        ensure!(width > 0.0 && height > 0.0, "Invalid page bounds");
        let mut words = vec![];
        for row in body.split("<word ").skip(1) {
            let (tag, rest) = row.split_once('>').context("Invalid text layer")?;
            let (s, _) = rest.split_once("</word>").context("Missing word")?;
            let label = s
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&");
            let coords = [
                number(tag, "xMin=\"")? / width,
                number(tag, "yMin=\"")? / height,
                number(tag, "xMax=\"")? / width,
                number(tag, "yMax=\"")? / height,
            ];
            if coords.iter().all(|c| c.is_finite())
                && coords[0] < coords[2]
                && coords[1] < coords[3]
            {
                ensure!(words.len() < MAX_WORDS, "Too many words on this page");
                words.push(Word { label, coords });
            }
        }
        pages.push(words);
    }
    Ok(pages)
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

fn search(pdf: &Pdf, q: &str, stop: &Cancel) -> Result<Vec<Hit>> {
    ensure!(q.len() <= 4096, "Query too long");
    let needle = q.to_lowercase();
    let mut hits = vec![];
    let count = pdf.pages.min(MAX_PAGES);
    for first in (1..=count).step_by(16) {
        let batch = extract(pdf, first, (first + 15).min(count), stop)?;
        for (i, words) in batch.iter().enumerate() {
            if stop.stopped() {
                return Ok(vec![]);
            }
            let mut text = String::new();
            let mut offsets = vec![];
            for word in words {
                if !text.is_empty() {
                    text.push(' ')
                }
                offsets.push(text.len());
                text.push_str(&word.label.to_lowercase());
            }
            for (at, _) in text.match_indices(&needle) {
                let a = offsets.partition_point(|&p| p <= at).saturating_sub(1);
                let b = offsets
                    .partition_point(|&p| p < at + needle.len())
                    .saturating_sub(1);
                let label = words[a.saturating_sub(4)..words.len().min(b + 8)]
                    .iter()
                    .map(|w| w.label.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                hits.push(Hit {
                    path: pdf.path.clone(),
                    line: first + i,
                    score: ((a as u32 + 1) << 16) | (b as u32 + 1),
                    label: label.chars().take(200).collect(),
                });
                if hits.len() == MAX_MATCHES {
                    return Ok(hits);
                }
            }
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
        self.words.clear();
        self.lines.clear();
    }
    /// Build short runs in extraction order, then index their vertical
    /// extents. Preserve original word indices for copying and annotations.
    fn set_words(&mut self, words: Vec<Word>) {
        self.words = words;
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
        let mut quote = String::new();
        for word in &self.words[r] {
            let [x, y, right, bottom] = word.coords.map(|c| c.clamp(0., 1.));
            if x >= right || y >= bottom {
                continue;
            }
            if quote.len() < 1024 {
                if !quote.is_empty() {
                    quote.push(' ');
                }
                quote.extend(word.label.chars().take(160));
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
                search(&pdf, query.trim(), &token)
            };
            if !token.stopped() {
                let _ = tx.send_blocking(Event::Typeset(Update::Results(
                    id,
                    result.map_err(|e| e.to_string()),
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
        if !self.jobs.submit(false, move |tx| {
            if token.stopped() {
                return;
            }
            let result = extract(&pdf, page, page, &token)
                .map(|mut v| v.pop().unwrap_or_default())
                .map_err(|e| e.to_string());
            if !token.stopped() {
                let _ = tx.send_blocking(Event::Typeset(Update::Text(id, result)));
            }
        }) {
            self.message = "File queue busy".into()
        }
    }
    pub(super) fn set_text(&mut self, result: Result<Vec<Word>, String>) {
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
        let mut text = String::new();
        let mut last: Option<f32> = None;
        for w in &p.text.words[r] {
            if let Some(y) = last {
                text.push(if w.coords[1] > y { '\n' } else { ' ' })
            }
            text.push_str(&w.label);
            last = Some(w.coords[3]);
        }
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
        assert_eq!(items[0][0].label, "&<");
        assert_eq!(items[0][0].coords, [0.25, 0.5, 0.375, 0.6]);
        assert!(pages(&source.replace("300", "NaN")).is_err())
    }
}
