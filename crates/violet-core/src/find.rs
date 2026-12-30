//! Literal search on a Rope snapshot. Only visible matches need a text preview.
use crate::{Rope, boundary};
use regex::RegexBuilder;
use std::{borrow::Cow, ops::Range};

const BLOCK: usize = 64 << 10;
pub const LIMIT: usize = 10_000;

/// Return the next non-overlapping occurrence, stopping at `end` (exclusive).
/// Scan the first contiguous chunk in place, then carry only the possible prefix.
pub fn next_literal(
    text: &Rope,
    selected: Range<usize>,
    from: usize,
    end: usize,
    cancelled: impl Fn() -> bool,
) -> Option<Range<usize>> {
    let len = selected.len();
    if len == 0 || end.saturating_sub(from) < len || cancelled() {
        return None;
    }
    let needle: Cow<'_, str> = text.byte_slice(selected).into();
    let finder = memchr::memmem::Finder::new(needle.as_bytes());
    let mut chunks = text.byte_slice(from..end).chunks();
    let first = chunks.next()?.as_bytes();
    if let Some(i) = finder.find(first) {
        return Some(from + i..from + i + len);
    }
    let keep = first.len().min(len - 1);
    let mut base = from + first.len() - keep;
    let mut buf = Vec::with_capacity((end - base).min(BLOCK.max(len) + len));
    buf.extend_from_slice(&first[first.len() - keep..]);
    while base + len <= end {
        if cancelled() {
            return None;
        }
        for chunk in chunks.by_ref() {
            buf.extend_from_slice(chunk.as_bytes());
            if buf.len() >= BLOCK.max(len) + len - 1 {
                break;
            }
        }
        if let Some(i) = finder.find(&buf) {
            return Some(base + i..base + i + len);
        }
        let consumed = buf.len() - (len - 1);
        base += consumed;
        buf.copy_within(consumed.., 0);
        buf.truncate(len - 1);
    }
    None
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub ignore_case: bool,
    pub whole_word: bool,
}

pub fn search(
    text: &Rope,
    query: &str,
    options: Options,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<Range<usize>>, &'static str> {
    if query.is_empty() || cancelled() {
        return Ok(Vec::new());
    }
    Ok(Query::new(query, options)?.matches(text, cancelled))
}

/// A single scan job can reuse the compiled pattern and scratch space across files.
pub struct Query {
    matcher: regex::Regex,
    lookahead: usize,
    buffer: String,
}

impl Query {
    pub fn new(query: &str, options: Options) -> Result<Self, &'static str> {
        if query.is_empty() {
            return Err("Empty search");
        }
        if query.len() > 4096 {
            return Err("Query exceeds 4096 bytes");
        }
        if query.contains(['\r', '\n']) {
            return Err("Select a single line");
        }
        let mut pattern = regex::escape(query);
        if options.whole_word {
            pattern = format!(r"\b{{start-half}}{pattern}\b{{end-half}}");
        }
        let matcher = RegexBuilder::new(&pattern)
            .case_insensitive(options.ignore_case)
            .build()
            .map_err(|_| "Could not compile search")?;
        // A case-folded scalar can occupy four bytes. Keep a complete neighbor
        // on each side for word boundaries, but only emit starts in this block.
        let lookahead = if options.ignore_case {
            query.chars().count() * 4
        } else {
            query.len()
        } + 4;
        Ok(Self {
            matcher,
            lookahead,
            buffer: String::new(),
        })
    }

    /// Search within a single very large source field without materializing it.
    pub fn contains_in(
        &mut self,
        text: &Rope,
        range: Range<usize>,
        cancelled: impl Fn() -> bool,
    ) -> bool {
        if text.get_byte_slice(range.clone()).is_none() {
            return false;
        }
        let mut next = range.start;
        while next < range.end && !cancelled() {
            let base = boundary(text, next.saturating_sub(1)).max(range.start);
            let limit = boundary(text, next + BLOCK).min(range.end);
            let end = boundary(text, limit + self.lookahead).min(range.end);
            self.buffer.clear();
            self.buffer.extend(text.byte_slice(base..end).chunks());
            if self
                .matcher
                .find_at(&self.buffer, next - base)
                .is_some_and(|hit| base + hit.start() < limit)
            {
                return true;
            }
            next = limit;
        }
        false
    }

    // Keep one extra hit to distinguish exactly LIMIT results from a truncated list.
    pub fn matches(&mut self, text: &Rope, cancelled: impl Fn() -> bool) -> Vec<Range<usize>> {
        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.reserve(text.len_bytes().min(BLOCK + self.lookahead + 4));
        let mut ranges = Vec::new();
        let mut next = 0;
        while next < text.len_bytes() {
            if cancelled() {
                return Vec::new();
            }
            let base = boundary(text, next.saturating_sub(1));
            let limit = boundary(text, next + BLOCK);
            let end = boundary(text, limit + self.lookahead);
            buffer.clear();
            buffer.extend(text.byte_slice(base..end).chunks());
            while let Some(hit) = self.matcher.find_at(buffer, next - base) {
                let start = base + hit.start();
                if start >= limit {
                    break;
                }
                next = base + hit.end();
                ranges.push(start..next);
                if ranges.len() > LIMIT {
                    return ranges;
                }
            }
            next = next.max(limit);
        }
        ranges
    }
}

pub fn preview(text: &Rope, range: &Range<usize>) -> (String, usize, usize) {
    let (text, line, column, _) = preview_span(text, range);
    (text, line, column)
}

/// Byte span in the rendered excerpt, including the optional ellipsis. Derive it
/// from the original range so case folding and repeated words stay unambiguous.
pub fn preview_span(text: &Rope, range: &Range<usize>) -> (String, usize, usize, Range<usize>) {
    let line = text.byte_to_line(range.start);
    let first = text.line_to_char(line);
    let at = text.byte_to_char(range.start);
    let start = first.max(at.saturating_sub(14));
    let end = text.line_to_char(line + 1).min(start + 160);
    let mut snippet = String::new();
    if start > first {
        snippet.push('…');
    }
    snippet.extend(text.slice(start..end).chunks());
    snippet.truncate(snippet.trim_end_matches(['\r', '\n']).len());
    let offset =
        range.start - text.char_to_byte(start) + if start > first { '…'.len_utf8() } else { 0 };
    let focus = offset.min(snippet.len())..(offset + range.len()).min(snippet.len());
    (snippet, line + 1, at - first + 1, focus)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_literal_crosses_chunks_without_splitting_unicode() {
        for needle in ["中𠀀\r\n".to_owned(), "字".repeat(24_000)] {
            let source = format!("{needle}{}{needle}", "x".repeat(3 << 20));
            let text = Rope::from_str(&source);
            let n = needle.len();
            let end = source.len();
            assert_eq!(
                next_literal(&text, 0..n, n, end, || false),
                Some(end - n..end)
            );
            assert_eq!(next_literal(&text, 0..n, n, end, || true), None);
            assert_eq!(next_literal(&text, 0..n, n, end - n, || false), None);
        }
    }

    #[test]
    fn block_edges_preserve_word_boundaries_and_utf8_offsets() {
        let source = format!("{} K.中 k.中_\r\nK.中", "x".repeat(BLOCK - 2));
        let text = Rope::from_str(&source);
        let options = Options {
            ignore_case: true,
            whole_word: true,
        };
        let hits = search(&text, "k.中", options, || false).unwrap();
        assert_eq!(
            hits.iter().map(|r| &source[r.clone()]).collect::<Vec<_>>(),
            ["K.中", "K.中"]
        );
        assert!(preview(&text, &hits[0]).0.contains("K.中"));
        assert_eq!(preview(&text, &hits[1]), ("K.中".into(), 2, 1));
        assert!(
            search(
                &text,
                "k.中",
                Options {
                    ignore_case: false,
                    ..options
                },
                || false
            )
            .unwrap()
            .is_empty()
        );
    }
    #[test]
    fn literal_matches_are_nonoverlapping_across_blocks() {
        let source = format!("{}aaaaaa\r\n{}", "x".repeat(BLOCK - 1), "a".repeat(3000));
        let hits = search(&Rope::from_str(&source), "aaa", Options::default(), || {
            false
        })
        .unwrap();
        assert!(
            hits.iter()
                .map(|r| r.start)
                .eq(source.match_indices("aaa").map(|(i, _)| i))
        );
    }
}
