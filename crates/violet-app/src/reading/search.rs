//! A single cancellable, bounded scan. Never cache decompressed chapters or
//! book text as palette entries. Keep the true byte range, including when
//! Unicode case folding changes the size of a match.
use super::*;
use violet_core::find::{Options, Query};

const MAX_HITS: usize = 512;
const SCAN_BYTES: u64 = 160 << 20;

#[derive(Default)]
pub(crate) struct Matches {
    pub query: String,
    hits: Vec<(usize, Range<usize>)>,
    selected: usize,
}

impl Violet {
    pub(crate) fn choose_book_match(&mut self) {
        let Some(p) = self.palette.as_ref() else {
            return;
        };
        let Some(pane) = self.panes.get(self.active) else {
            return;
        };
        let Some(r) = self
            .docs
            .get_mut(&pane.path)
            .and_then(|d| d.reading.as_mut())
        else {
            return;
        };
        r.search.hits = p
            .items
            .iter()
            .filter_map(|item| {
                if let commands::Choice::Chapter { unit, range, .. } = item {
                    Some((*unit, range.clone()))
                } else {
                    None
                }
            })
            .collect();
        r.search.query = p.query();
        r.search.selected = p.index;
        self.dismiss();
        self.repeat_book_match(None);
    }
    pub(crate) fn repeat_book_match(&mut self, next: Option<bool>) -> bool {
        let Some(pane) = self.panes.get(self.active) else {
            return false;
        };
        let Some(r) = self
            .docs
            .get_mut(&pane.path)
            .and_then(|d| d.reading.as_mut())
        else {
            return false;
        };
        let state = &mut r.search;
        let n = state.hits.len();
        if n == 0 {
            return false;
        }
        if let Some(next) = next {
            state.selected = (state.selected + if next { 1 } else { n - 1 }) % n;
        }
        let (unit, range) = state.hits[state.selected].clone();
        self.visit_chapter(
            unit,
            Destination {
                range,
                ..Default::default()
            },
        );
        true
    }
    pub(crate) fn book_query(&mut self, id: u64, q: String, cx: &mut Context<Self>) {
        let Some(book) = self.reading().and_then(|r| r.book.clone()) else {
            return;
        };
        let Some(p) = &mut self.palette else { return };
        if q.is_empty() {
            return;
        }
        let mut query = match Query::new(
            &q,
            Options {
                ignore_case: true,
                whole_word: false,
            },
        ) {
            Ok(q) => q,
            Err(message) => {
                p.note = message.into();
                return;
            }
        };
        if book.format == "CBZ" {
            let name = q.to_lowercase();
            for page in &book.contents {
                if page.label.to_lowercase().contains(&name) {
                    if p.items.len() == MAX_HITS {
                        p.note = "Limited results".into();
                        break;
                    }
                    p.items.push(commands::Choice::Chapter {
                        unit: page.section,
                        range: 0..0,
                        label: page.label.clone(),
                    });
                }
            }
            return;
        }
        p.busy = true;
        let token = Cancel::default();
        self.search = token.clone();

        let pause = cx.background_executor().timer(Duration::from_millis(120));
        cx.spawn(async move |this, cx| {
            pause.await;
            if token.stopped() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                if app.search_id != id {
                    return;
                }
                if !app.jobs.submit(false, move |tx| {
                    let mut hits = vec![];
                    let mut bytes = 0u64;
                    let mut limited = false;
                    'scan: for unit in 0..book.sections() {
                        if token.stopped() {
                            return;
                        }
                        bytes = bytes.saturating_add(book.size_hint(unit));
                        if bytes > SCAN_BYTES {
                            limited = true;
                            break;
                        }
                        let Ok(chapter) = book.chapter(unit) else {
                            limited = true;
                            continue;
                        };
                        for range in query.matches(&chapter.text, || token.stopped()) {
                            if hits.len() == MAX_HITS {
                                limited = true;
                                break 'scan;
                            }
                            let label = violet_core::find::preview(&chapter.text, &range).0;
                            hits.push(commands::Choice::Chapter { unit, range, label });
                        }
                    }
                    if !token.stopped() {
                        let _ = tx.send_blocking(Event::Reading(Box::new(Update::Results(
                            id, hits, limited,
                        ))));
                    }
                }) {
                    if let Some(p) = &mut app.palette {
                        p.busy = false;
                        p.note = "Search queue busy".into();
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
