//! A small, movable read-only window. Rope joins preserve split lines and CRLF.
use super::*;

struct Request {
    id: u64,
    offset: u64,
    jump: bool,
    cancel: Cancel,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.cancel.stop();
    }
}

pub(super) struct Pages {
    chunks: BTreeMap<u64, Rope>,
    // A checkpoint counts line breaks before its page, not lines in isolation.
    starts: BTreeMap<u64, usize>,
    request: Option<Request>,
}

impl Pages {
    pub(super) fn cancel_request(&mut self) {
        self.request = None;
    }

    pub fn new(file: &ws::Loaded) -> Self {
        Self {
            chunks: BTreeMap::from([(file.offset, file.rope.clone())]),
            starts: BTreeMap::from([(file.offset, 0)]),
            request: None,
        }
    }
    fn byte(&self, offset: u64) -> usize {
        self.chunks
            .range(..offset)
            .map(|(_, r)| r.len_bytes())
            .sum()
    }
    fn page_at(&self, byte: usize) -> u64 {
        let mut end = 0;
        for (&offset, rope) in &self.chunks {
            end += rope.len_bytes();
            if byte < end {
                return offset;
            }
        }
        *self.chunks.last_key_value().unwrap().0
    }
    pub fn first_line(&self) -> usize {
        self.starts[self.chunks.first_key_value().unwrap().0]
    }
    fn join(&mut self, offset: u64, chunk: Rope, center: u64) -> (Rope, isize) {
        let first = *self.chunks.first_key_value().unwrap().0;
        let old_center = self.byte(center);
        self.chunks.insert(offset, chunk);
        let mut rope = Rope::new();
        if offset < first {
            let prev = &self.chunks[&offset];
            let crlf = prev.chars_at(prev.len_chars()).prev() == Some('\r')
                && self.chunks[&first].get_char(0) == Some('\n');
            self.starts.insert(
                offset,
                self.starts[&first].saturating_sub(prev.len_lines() - 1 - usize::from(crlf)),
            );
        }
        let base = self.first_line();
        for (&page, r) in &self.chunks {
            let at = rope.len_bytes();
            rope.append(r.clone());
            self.starts.insert(page, base + rope.byte_to_line(at));
        }
        // Discard the opposite end only after its successor has a checkpoint.
        if self.chunks.len() > 3 {
            if offset < first {
                self.chunks.pop_last();
            } else {
                self.chunks.pop_first();
            }
            rope = Rope::new();
            for chunk in self.chunks.values() {
                rope.append(chunk.clone());
            }
        }
        while self.starts.len() > 4096 {
            if offset < first {
                self.starts.pop_last();
            } else {
                self.starts.pop_first();
            }
        }
        (rope, self.byte(center) as isize - old_center as isize)
    }
}

impl FileDoc {
    pub(super) fn first_line(&self) -> usize {
        self.pages.as_deref().map_or(0, Pages::first_line)
    }
}

impl Violet {
    pub(super) fn page_scroll(&mut self, index: usize, forward: bool) {
        let pane = &self.panes[index];
        let d = &self.docs[&pane.path];
        let Some(pages) = &d.pages else { return };
        let text = d.buffer.text();
        let top = pane.view.top.min(text.len_lines() - 1);
        let offset = pages.page_at(text.line_to_byte(top));
        let distance = if forward { text.len_lines() - top } else { top };
        let screen =
            (f32::from(pane.view.bounds.size.height) / (self.fonts.code * 1.55)).ceil() as usize;
        let guard = (screen * if ws::remote(&pane.path) { 8 } else { 3 }).clamp(32, 512);
        let doc = self.docs.get_mut(&pane.path).unwrap();
        doc.offset = offset;
        if distance <= guard {
            self.request_chunk(index, forward, false);
        }
    }

    pub(super) fn request_chunk(&mut self, index: usize, forward: bool, jump: bool) {
        let path = self.panes[index].path.clone();
        let d = self.docs.get_mut(&path).unwrap();
        if d.conflict || d.unsaved() || d.saving {
            return;
        }
        let Some(pages) = d.pages.as_mut() else {
            return;
        };
        let current = if jump {
            d.offset
        } else if forward {
            *pages.chunks.last_key_value().unwrap().0
        } else {
            *pages.chunks.first_key_value().unwrap().0
        };
        let offset = if forward {
            current.saturating_add(ws::PAGE)
        } else {
            current.saturating_sub(ws::PAGE)
        };
        if offset >= d.len || offset == current {
            if jump {
                pages.request = None;
            }
            return;
        }
        if pages.chunks.contains_key(&offset) {
            pages.request = None;
            d.offset = offset;
            let n = d.buffer.text().byte_to_line(pages.byte(offset));
            self.panes[index].jump(d.buffer.text(), n + 1);
            tracing::info!(offset, "page hit");
            return;
        }
        if let Some(request) = &mut pages.request {
            if request.offset == offset {
                request.jump |= jump;
                return;
            }
            if !jump && request.jump {
                return;
            }
        }
        self.serial += 1;
        let id = self.serial;
        let cancel = Cancel::default();
        let token = cancel.clone();
        let generation = d.generation;
        let remote = ws::remote(&path);
        if self.jobs.files(remote, jump, move |fs, out| {
            if token.stopped() {
                return;
            }
            let result = fs.load(&path, offset, &token).map_err(|e| e.to_string());
            if !token.stopped() {
                let _ = out.send_blocking(Event::Page(path, generation, id, index, result));
            }
        }) {
            pages.request = Some(Request {
                id,
                offset,
                jump,
                cancel,
            });
            tracing::info!(offset, jump, "page requested");
        } else if jump {
            self.message = "File queue busy".into();
        }
    }

    pub(super) fn page_ready(
        &mut self,
        path: PathBuf,
        generation: u64,
        id: u64,
        index: usize,
        result: Result<ws::Loaded, String>,
    ) {
        let Some(d) = self
            .docs
            .get_mut(&path)
            .filter(|d| d.generation == generation && !d.unsaved() && !d.saving && !d.conflict)
        else {
            return;
        };
        let Some(pages) = d.pages.as_mut() else {
            return;
        };
        if !pages.request.as_ref().is_some_and(|r| r.id == id) {
            return;
        }
        let request = pages.request.take().unwrap();
        let f = match result {
            Ok(f)
                if f.path == path && f.len == d.len && f.readonly && f.offset == request.offset =>
            {
                f
            }
            Ok(_) => {
                d.conflict = true;
                self.message = "File changed · reload to continue".into();
                return;
            }
            Err(e) => {
                if request.jump {
                    self.message = e;
                }
                return;
            }
        };
        if !self.panes.get(index).is_some_and(|p| p.path == path) {
            return;
        }
        if !request.jump
            && pages.chunks.len() >= 3
            && d.offset.abs_diff(request.offset) > 2 * ws::PAGE
        {
            return;
        }
        let (text, shift) = pages.join(f.offset, f.rope, d.offset);
        let adjust = |b: usize| boundary(&text, b.saturating_add_signed(shift));
        for (i, pane) in self
            .panes
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| p.path == path)
        {
            let old = d.buffer.text();
            let anchor = old.line_to_byte(pane.view.top.min(old.len_lines() - 1));
            pane.view.invalidate();
            pane.view.top = text.byte_to_line(adjust(anchor));
            pane.view.anchor = text.line_to_byte(pane.view.top);
            pane.highlight = None;
            for s in &mut pane.sel {
                s.head = adjust(s.head);
                s.anchor = adjust(s.anchor);
            }
            if i == index && request.jump {
                d.offset = f.offset;
                pane.jump(&text, text.byte_to_line(pages.byte(f.offset)) + 1);
            }
        }
        self.serial += 1;
        d.generation = self.serial;
        d.lines = text.len_lines();
        d.buffer = Buffer::new(text);
        tracing::info!(offset = f.offset, first = d.first_line(), "page joined");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rolling_window_preserves_split_lines() {
        let parts = ["a\r", "\n中", "文\nsecond\n", "third\n", "last"];
        let file = ws::Loaded {
            paged: true,
            path: "test".into(),
            rope: Rope::from_str(parts[0]),
            len: ws::EDIT_LIMIT + 1,
            offset: 0,
            hash: [0; 32],
            readonly: true,
            bom: false,
        };
        let mut pages = Pages::new(&file);
        let mut prev = 0;
        for i in [1usize, 2, 3, 4, 1, 0] {
            let (window, _) = pages.join(i as u64 * ws::PAGE, Rope::from_str(parts[i]), prev);
            let first = (*pages.chunks.first_key_value().unwrap().0 / ws::PAGE) as usize;
            let last = (*pages.chunks.last_key_value().unwrap().0 / ws::PAGE) as usize;
            assert_eq!(window, parts[first..=last].concat());
            assert_eq!(pages.first_line(), [0, 0, 1, 3, 4][first]);
            assert!(pages.chunks.len() <= 3);
            prev = i as u64 * ws::PAGE;
        }
    }
}
