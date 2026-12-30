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
    selected: Option<(usize, usize)>,
    pub enabled: bool,
    token: Cancel,
}
impl Drop for Layer {
    fn drop(&mut self) {
        self.token.stop()
    }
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
        self.token = Cancel::default();
        self.selected = None;
        self.words.clear();
    }
    fn nearest(&self, p: (f32, f32)) -> Option<usize> {
        let mut best = f32::MAX;
        let mut index = None;
        for (i, w) in self.words.iter().enumerate() {
            let [x, y, r, b] = w.coords;
            let dist = (p.0 - p.0.clamp(x, r)).abs() + 2. * (p.1 - p.1.clamp(y, b)).abs();
            if dist < best {
                index = Some(i);
                best = dist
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
            .is_some_and(|pdf| pdf.path == h.path && h.line <= pdf.pages)
        {
            return;
        }
        p.page = h.line;
        p.marker = None;
        p.zoom = 1.;
        if h.score != 0 {
            p.text.enabled = true;
        }
        self.request_page(w);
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
                    p.text.words = words;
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
        if !p.text.enabled {
            p.region
                .drag(((x / w).clamp(0., 1.), (y / h).clamp(0., 1.)), start);
            if start {
                self.drag = Some(Drag::Pdf);
            }
            return true;
        }
        let Some(index) = p.text.nearest((x / w, y / h)) else {
            return false;
        };
        if start {
            p.text.selected = Some((index, index));
            self.drag = Some(Drag::Pdf);
        } else if let Some((_, b)) = &mut p.text.selected {
            *b = index
        }
        true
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
            p.text.selected = None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_word_bounds_ignore_markup() {
        let source = r#"<page width="400" height="600"><word xMin="100" yMin="300" xMax="150" yMax="360">&amp;&lt;</word></page>"#;
        let items = pages(source).unwrap();
        assert_eq!(items[0][0].label, "&<");
        assert_eq!(items[0][0].coords, [0.25, 0.5, 0.375, 0.6]);
        assert!(pages(&source.replace("300", "NaN")).is_err())
    }
}
