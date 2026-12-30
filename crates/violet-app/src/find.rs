//! One bounded result set shared by the palette, repeat navigation and replace.
use super::*;
use commands::Kind;
use gpui::ScrollStrategy;
use violet_core::{
    Edit, Transaction,
    find::{self as matcher, Options},
};

#[derive(Clone, Copy, Eq, PartialEq)]
struct Version {
    generation: u64,
    revision: u64,
}

#[derive(Default)]
pub(super) struct DocumentSearch {
    pub query: String,
    pub options: Options,
    version: Option<Version>,
    hits: Vec<Range<usize>>,
}

impl DocumentSearch {
    pub fn invalidate(&mut self) {
        self.version = None;
        self.hits.clear();
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum SearchAction {
    List,
    Next,
    Previous,
}

pub(super) struct SearchResult {
    id: u64,
    version: Version,
    action: SearchAction,
    hits: Result<Vec<Range<usize>>, &'static str>,
}

impl Violet {
    pub(super) fn search_open_files(&mut self, query: String, id: u64) {
        // Snapshot ropes, not paths on disk: unsaved and remote edits must be visible.
        let buffers: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|path| {
                let d = self.docs.get(path)?;
                (!tex::is_pdf(path) && !image(path))
                    .then(|| (path.clone(), d.buffer.text().clone(), d.first_line()))
            })
            .collect();
        self.search = Cancel::default();
        let token = self.search.clone();
        if !self.jobs.submit(false, move |out| {
            let options = Options {
                ignore_case: !query.chars().any(char::is_uppercase),
                whole_word: false,
            };
            if token.stopped() {
                return;
            }
            let mut query = match matcher::Query::new(&query, options) {
                Ok(query) => query,
                Err(reason) => {
                    let _ = out.send_blocking(Event::Message(reason.into()));
                    let _ = out.send_blocking(Event::Hits(id, Vec::new(), true));
                    return;
                }
            };
            let mut batch = Vec::new();
            let mut count = 0;
            'files: for (path, text, base) in buffers {
                if token.stopped() {
                    return;
                }
                for hit in query.matches(&text, || token.stopped()) {
                    if token.stopped() {
                        return;
                    }
                    let (label, line, _) = matcher::preview(&text, &hit);
                    batch.push(Hit {
                        path: path.clone(),
                        line: base + line,
                        label,
                        score: 0,
                    });
                    count += 1;
                    if count == matcher::LIMIT {
                        break 'files;
                    }
                    if count == 1 || batch.len() == 64 {
                        let _ =
                            out.send_blocking(Event::Hits(id, std::mem::take(&mut batch), false));
                    }
                }
            }
            let _ = out.send_blocking(Event::Hits(id, batch, true));
        }) {
            self.search_error("Search queue busy");
        }
    }

    pub(super) fn select_next_occurrence(&mut self, cx: &mut Context<Self>) {
        let pane = self.pane();
        let selected = pane.sel.last().unwrap().range();
        let text = self.current().buffer.text();
        let end = text.len_bytes();
        let limit = boundary(text, selected.end + (64 << 10));
        if let Some(hit) =
            matcher::next_literal(text, selected.clone(), selected.end, limit, || false)
        {
            self.add_occurrence(hit);
            return;
        }
        if limit == end || selected.len() > end - selected.end {
            return;
        }
        let from = boundary(text, limit.saturating_sub(selected.len() - 1)).max(selected.end);
        let text = text.clone();
        let version = self.search_version();
        let active = self.active;
        let selections = pane.sel.clone();
        self.search.stop();
        self.search = Cancel::default();
        let token = self.search.clone();
        let worker = token.clone();
        let task = cx.background_executor().spawn(async move {
            matcher::next_literal(&text, selected, from, end, || worker.stopped())
        });
        cx.spawn(async move |this, cx| {
            if let Some(hit) = task.await {
                let _ = this.update(cx, |v, cx| {
                    if !token.stopped()
                        && v.search_version() == version
                        && v.active == active
                        && v.ime.is_none()
                        && v.dialog.is_none()
                        && v.pane().sel == selections
                    {
                        v.add_occurrence(hit);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn add_occurrence(&mut self, hit: Range<usize>) {
        let pane = self.pane_mut();
        pane.sel.push(Selection {
            anchor: hit.start,
            head: hit.end,
        });
        pane.highlight = None;
        pane.view.follow = true;
    }

    fn search_version(&self) -> Option<Version> {
        let file = self.docs.get(&self.panes.get(self.active)?.path)?;
        Some(Version {
            generation: file.generation,
            revision: file.buffer.revision(),
        })
    }

    fn current_hits(&self) -> &[Range<usize>] {
        if self.search_is_stale() {
            &[]
        } else {
            &self.find.hits
        }
    }

    pub(super) fn result_count(&self) -> usize {
        match &self.palette {
            Some(p) if p.kind.is_find() => self.current_hits().len().min(matcher::LIMIT),
            Some(p) => p.items.len(),
            None => 0,
        }
    }

    pub(super) fn match_preview(&self, index: usize) -> Option<(String, usize, usize)> {
        let hit = self.current_hits().get(index)?;
        Some(matcher::preview(self.current().buffer.text(), hit))
    }

    pub(super) fn search_is_stale(&self) -> bool {
        self.find.version.is_some() && self.find.version != self.search_version()
    }

    pub(super) fn toggle_find_option(&mut self, option: &str, cx: &mut Context<Self>) {
        if !self.palette.as_ref().is_some_and(|p| p.kind.is_find()) {
            return;
        }
        let options = &mut self.find.options;
        match option {
            "case" => options.ignore_case = !options.ignore_case,
            "word" => options.whole_word = !options.whole_word,
            _ => return,
        }
        self.find.invalidate();
        self.ime = None;
        self.update_query(cx);
    }

    pub(super) fn start_search(&mut self, action: SearchAction) {
        let Some(version) = self.search_version() else {
            return;
        };
        if self.find.version == Some(version) {
            self.show_matches(action);
            return;
        }
        let id = self.search_id;
        let text = self.current().buffer.text().clone();
        let query = self.find.query.clone();
        let options = self.find.options;
        let token = Cancel::default();
        self.search = token.clone();
        if let Some(p) = &mut self.palette {
            p.busy = true;
        }
        if !self.jobs.submit(true, move |events| {
            let hits = matcher::search(&text, &query, options, || token.stopped());
            if !token.stopped() {
                let _ = events.send_blocking(Event::Matches(SearchResult {
                    id,
                    version,
                    action,
                    hits,
                }));
            }
        }) {
            self.search_error("Search queue busy");
        }
    }

    fn search_error(&mut self, reason: &str) {
        if let Some(p) = &mut self.palette {
            p.busy = false;
            p.note = reason.into();
        } else {
            self.message = reason.into();
        }
    }

    pub(super) fn finish_search(&mut self, result: SearchResult) {
        if result.id != self.search_id {
            return;
        }
        if self.search_version() != Some(result.version) {
            self.search_error("Document changed");
            return;
        }
        match result.hits {
            Err(reason) => self.search_error(reason),
            Ok(hits) => {
                self.find.hits = hits;
                self.find.version = Some(result.version);
                self.show_matches(result.action);
            }
        }
    }

    fn show_matches(&mut self, action: SearchAction) {
        let truncated = self.find.hits.len() > matcher::LIMIT;
        if self.find.hits.is_empty() {
            self.search_error("No matches");
            return;
        }
        if truncated && action != SearchAction::List {
            self.search_error("Over 10,000 matches · narrow query");
            return;
        }
        let selection = self.pane().sel.last().unwrap().range();
        let hits = &self.find.hits[..self.find.hits.len().min(matcher::LIMIT)];
        let index = match action {
            SearchAction::Previous => hits
                .partition_point(|hit| hit.end <= selection.start)
                .checked_sub(1)
                .unwrap_or(hits.len() - 1),
            SearchAction::Next => {
                hits.partition_point(|hit| hit.start < selection.end) % hits.len()
            }
            SearchAction::List => {
                hits.partition_point(|hit| hit.start < selection.start) % hits.len()
            }
        };
        if action == SearchAction::List {
            if let Some(p) = &mut self.palette {
                p.busy = false;
                p.index = index;
                if truncated {
                    p.note = "10,000+ · narrow query".into();
                }
                self.query_scroll
                    .scroll_to_item(index, ScrollStrategy::Nearest);
            }
        } else {
            self.select_match(index);
        }
    }

    pub(super) fn select_match(&mut self, index: usize) {
        let Some(range) = self.current_hits().get(index).cloned() else {
            return;
        };
        let line = self.current().buffer.text().byte_to_line(range.start);
        let pane = self.pane_mut();
        if pane.sel.last().unwrap().range() != range {
            pane.back.push(pane.place());
            if pane.back.len() > 200 {
                pane.back.remove(0);
            }
            pane.forward.clear();
        }
        pane.sel = vec![Selection {
            anchor: range.start,
            head: range.end,
        }];
        pane.view.jump(line);
        pane.highlight = Some(range);
        self.message = if self.find.hits.len() > matcher::LIMIT {
            format!("{} / 10,000+", index + 1)
        } else {
            format!("{} / {}", index + 1, self.find.hits.len())
        };
        self.dismiss();
    }

    pub(super) fn replace_matches(&mut self, all: bool, cx: &mut Context<Self>) {
        let Some(p) = &self.palette else { return };
        if p.kind != Kind::Replace || p.busy {
            return;
        }
        let hits = self.current_hits();
        if hits.is_empty() || hits.len() > matcher::LIMIT {
            return;
        }
        if !self.writable() {
            self.search_error("Read only");
            cx.notify();
            return;
        }
        let selected = if all { hits } else { &hits[p.index..=p.index] };
        let value = p.fields[1].text();
        if value.len_bytes().saturating_mul(selected.len()) > 16 << 20 {
            self.search_error("Replacement exceeds 16 MiB");
            cx.notify();
            return;
        }
        let value = value.to_string();
        let edits = selected
            .iter()
            .map(|range| Edit {
                range: range.clone(),
                replacement: &value,
            })
            .collect();
        let pane = &mut self.panes[self.active];
        let buffer = &mut self.docs.get_mut(&pane.path).unwrap().buffer;
        let transaction = Transaction {
            base_revision: buffer.revision(),
            edits,
        };
        match buffer.apply(&mut pane.sel, transaction) {
            Ok(changes) => {
                pane.sel.truncate(1);
                let count = changes.len();
                self.after_edit(changes, cx);
                self.dismiss();
                self.message = if self.chinese() {
                    format!("已替换 {count} 处")
                } else {
                    format!("Replaced {count}")
                };
            }
            Err(reason) => self.search_error(reason),
        }
        cx.notify();
    }
}
