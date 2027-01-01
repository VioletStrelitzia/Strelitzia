//! A sparse, line-addressed index for files beyond the full projection budget.
//! Checkpoints own no Rope or file handle. Byte anchors are looked up in the
//! immutable source only when a region is about to enter the viewport.
use super::*;
mod frontier;
use frontier::{Features, Frontier};

const GOAL: usize = 8 << 10;
const REGION_LIMIT: usize = 32 << 10;
const LINE_LIMIT: usize = 16 << 10;
const MAX_REGIONS: usize = 16384;
const MAX_LINES: usize = 1024;
const MAX_TITLES: usize = 8192;
const TITLE_BUDGET: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default)]
struct Region {
    end: u32,
    raw: bool,
    definitions: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub lines: Range<usize>,
    pub source_only: bool,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Work {
    pub scanned_bytes: usize,
    pub reference_bytes: usize,
    pub rebuilt: usize,
    pub reused: usize,
}
#[derive(Clone, Default)]
pub struct Atlas {
    parts: Vec<Region>,
    refs: Arc<Definitions>,
    titles: Arc<Vec<(usize, String)>>,
    title_bytes: usize,
    ref_bytes: usize,
    done: bool,
    truncated: bool,
    pub work: Work,
}
struct Suffix<'a> {
    old: &'a Atlas,
    delta: isize,
    earliest: usize,
}

impl Atlas {
    pub fn is_complete(&self) -> bool {
        self.done
    }
    pub fn incomplete_index(&self) -> bool {
        self.truncated
    }
    pub fn checkpoints(&self) -> usize {
        self.parts.len()
    }
    pub fn through(&self) -> usize {
        self.parts.last().map_or(0, |r| r.end as usize)
    }
    pub fn references(&self) -> Arc<Definitions> {
        self.refs.clone()
    }
    pub fn titles(&self) -> Arc<Vec<(usize, String)>> {
        self.titles.clone()
    }
    pub fn without_titles(&self) -> usize {
        size_of::<Self>() + self.parts.capacity() * size_of::<Region>() + self.ref_bytes
    }
    pub fn storage(&self) -> usize {
        size_of::<Self>()
            + self.parts.capacity() * size_of::<Region>()
            + self.ref_bytes
            + self.title_bytes
            + self.titles.capacity() * size_of::<(usize, String)>()
    }
    pub fn select(&self, lines: Range<usize>) -> Vec<Window> {
        let first = self
            .parts
            .partition_point(|p| p.end as usize <= lines.start);
        let mut begin = self.start(first);
        let mut out = vec![];
        for part in &self.parts[first..] {
            if begin >= lines.end {
                break;
            }
            let end = part.end as usize;
            out.push(Window {
                lines: begin..end,
                source_only: part.raw,
            });
            begin = end;
        }
        out
    }
    fn start(&self, ordinal: usize) -> usize {
        if ordinal == 0 {
            0
        } else {
            self.parts[ordinal - 1].end as usize
        }
    }
    fn anchor(&mut self, line: usize, title: &str) {
        if self.titles.len() >= MAX_TITLES || self.title_bytes + title.len() > TITLE_BUDGET {
            self.truncated = true;
            return;
        }
        self.title_bytes += title.len();
        Arc::make_mut(&mut self.titles).push((line, title.to_owned()));
    }
    fn push(&mut self, end: usize, bytes: usize, features: &Features) {
        if end <= self.through() {
            return;
        }
        let lines = end - self.through();
        let raw = features.raw
            || bytes > REGION_LIMIT
            || lines > MAX_LINES
            || features.special > 2048
            || features.max_cols > 128
            || features.max_cols * lines > 16384;
        self.parts.push(Region {
            end: end as u32,
            raw,
            definitions: features.definitions,
        });
        self.work.scanned_bytes += bytes;
        self.work.rebuilt += 1;
    }
    fn tail(&mut self, next: usize, suffix: &Suffix<'_>) -> bool {
        let Suffix {
            old,
            delta,
            earliest,
        } = *suffix;
        if next < earliest {
            return false;
        }
        let Some(prior) = next.checked_add_signed(-delta) else {
            return false;
        };
        let Ok(pos) = old.parts.binary_search_by_key(&(prior as u32), |p| p.end) else {
            return false;
        };
        if self.parts.len() + old.parts.len() - pos > MAX_REGIONS {
            return false;
        }
        self.parts
            .extend(old.parts[pos + 1..].iter().map(|p| Region {
                end: (p.end as usize).saturating_add_signed(delta) as u32,
                ..*p
            }));
        self.work.reused += old.parts.len() - pos - 1;
        let title = old.titles.partition_point(|(n, _)| *n < prior);
        for (n, name) in &old.titles[title..] {
            self.anchor(n.saturating_add_signed(delta), name)
        }
        self.truncated |= old.truncated;
        true
    }
    /// Publish the first *complete* region before indexing distant text.
    /// Its reference map is empty so a reference with uncertain identity
    /// cannot become a clickable target until the second phase.
    pub fn build(
        text: &Rope,
        visible_end: usize,
        stop: &dyn Fn() -> bool,
        mut preview: impl FnMut(&Self),
    ) -> Option<Self> {
        let mut index = Self::default();
        index.extend(text, visible_end, None, stop, &mut preview)?;
        Some(index)
    }
    /// Resume on the same text snapshot after a jump. Only the last
    /// region of a provisional atlas can have an unconfirmed end.
    pub fn continued(
        &self,
        text: &Rope,
        visible_end: usize,
        stop: &dyn Fn() -> bool,
        mut ready: impl FnMut(&Self),
    ) -> Option<Self> {
        if self.done || self.through() > text.len_lines() {
            return None;
        }
        let count = self.parts.len() - usize::from(self.parts.last().is_some_and(|p| p.raw));
        let mut next = Self {
            parts: self.parts[..count].to_vec(),
            ..Default::default()
        };
        next.work.reused = count;
        let through = next.through();
        for (line, title) in self.titles.iter().take_while(|(line, _)| *line < through) {
            next.anchor(*line, title)
        }
        next.extend(text, visible_end, None, stop, &mut ready)?;
        Some(next)
    }
    /// Rewind one certified root before the edit. Only rejoin an unchanged
    /// suffix at its exact old line adjusted for the transaction's line delta.
    pub fn revise(
        &self,
        previous: &Rope,
        text: &Rope,
        prefix: usize,
        suffix: usize,
        stop: &dyn Fn() -> bool,
    ) -> Option<Self> {
        if !self.done || prefix.checked_add(suffix)? > text.len_bytes().min(previous.len_bytes()) {
            return None;
        }
        let before = previous.byte_to_line(prefix);
        let count = self
            .parts
            .partition_point(|p| p.end as usize <= before)
            .saturating_sub(1);
        let first = self.start(count);
        if previous.line_to_byte(first) != text.line_to_byte(first) {
            return None;
        }
        let mut index = Self {
            parts: self.parts[..count].to_vec(),
            ..Default::default()
        };
        index.work.reused = count;
        for (n, title) in self.titles.iter().take_while(|(n, _)| *n < first) {
            index.anchor(*n, title)
        }
        let join = Suffix {
            old: self,
            delta: text.len_lines() as isize - previous.len_lines() as isize,
            earliest: text.byte_to_line(text.len_bytes() - suffix) + 1,
        };
        index.extend(text, usize::MAX, Some(join), stop, &mut |_| {})?;
        Some(index)
    }
    fn extend(
        &mut self,
        text: &Rope,
        visible_end: usize,
        suffix: Option<Suffix<'_>>,
        stop: &dyn Fn() -> bool,
        ready: &mut dyn FnMut(&Self),
    ) -> Option<()> {
        let first = self.through();
        let mut state = Frontier::default();
        let mut feat = Features::default();
        let mut bytes = 0;
        let mut sent = false;
        let mut reused = false;
        let mut force_raw = false;
        let mut previous_title = None;
        for (offset, line) in text.lines_at(first).enumerate() {
            let line_no = first + offset;
            if offset & 63 == 0 && stop() {
                return None;
            }
            let len = line.len_bytes();
            let giant = len > LINE_LIMIT;
            let body: Cow<'_, str> = if giant {
                Cow::Borrowed(line.chunks().next().unwrap_or_default())
            } else {
                line.into()
            };
            let s = body.trim_end_matches(['\r', '\n']);
            // Confirm the next real block, even when a budget was exceeded.
            let wanted = bytes >= GOAL
                || line_no - self.through() >= MAX_LINES
                || suffix.as_ref().is_some_and(|cut| {
                    line_no >= cut.earliest
                        && line_no.checked_add_signed(-cut.delta).is_some_and(|prior| {
                            cut.old
                                .parts
                                .binary_search_by_key(&(prior as u32), |p| p.end)
                                .is_ok()
                        })
                });
            if wanted && state.accepts(s) {
                self.push(line_no, bytes, &feat);
                if suffix.as_ref().is_some_and(|cut| self.tail(line_no, cut)) {
                    reused = true;
                    break;
                }
                if !sent && line_no >= visible_end {
                    sent = true;
                    ready(self)
                }
                if self.parts.len() + 1 >= MAX_REGIONS {
                    self.parts.push(Region {
                        end: text.len_lines() as u32,
                        raw: true,
                        definitions: true,
                    });
                    self.truncated = true;
                    reused = true;
                    break;
                }
                feat = Features::default();
                bytes = 0;
                force_raw = false;
                previous_title = None;
            }
            // Keep a first preview bounded even if a malformed container
            // has no trusted exit. The temporary last region stays raw.
            if !sent && line_no >= visible_end && bytes >= REGION_LIMIT {
                let mut short = self.clone();
                short.push(
                    line_no,
                    bytes,
                    &Features {
                        raw: true,
                        ..Default::default()
                    },
                );
                ready(&short);
                sent = true
            }
            bytes += len;
            if giant {
                feat.raw = true;
                // A giant line can hide a definition or the end of a raw
                // HTML tag. Keep external targets unresolved if in doubt.
                feat.definitions = true;
            }
            if bytes > REGION_LIMIT {
                force_raw = true
            }
            if let Some(level) = state.consume(s, &mut feat) {
                let raw = s.trim_start_matches(source::spaces);
                if !force_raw && !giant {
                    self.anchor(
                        line_no,
                        raw[level as usize..]
                            .trim_start()
                            .trim_end_matches('#')
                            .trim_end(),
                    )
                }
            } else if let Some(n) = previous_title
                && state.can_underline(s)
                && !force_raw
            {
                let label = text.line(n);
                if label.len_bytes() <= LINE_LIMIT {
                    let raw: Cow<'_, str> = label.into();
                    self.anchor(n, raw.trim())
                }
            }
            previous_title = state.title_candidate().then_some(line_no);
        }
        if !reused {
            self.push(text.len_lines(), bytes, &feat)
        }
        if !sent && self.through() >= visible_end {
            ready(self)
        }
        if stop() {
            return None;
        }
        self.resolve(text, stop)?;
        self.done = true;
        Some(())
    }
    fn resolve(&mut self, text: &Rope, stop: &dyn Fn() -> bool) -> Option<()> {
        let mut refs = Definitions::default();
        let mut held = 0;
        for (i, segment) in self.parts.iter().enumerate().filter(|(_, v)| v.definitions) {
            if stop() {
                return None;
            }
            if segment.raw {
                self.truncated = true;
                return Some(());
            }
            let part =
                Rope::from(text.slice(
                    text.line_to_char(self.start(i))..text.line_to_char(segment.end as usize),
                ));
            self.work.reference_bytes += part.len_bytes();
            let worker = Parser::new(Source::Rope(violet_markdown::Cursor::new(&part)), stop);
            let names = Arc::unwrap_or_clone(worker.refs);
            if !refs.merge(names, &mut held) {
                self.truncated = true;
                return Some(());
            }
        }
        self.refs = Arc::new(refs);
        self.ref_bytes = held;
        Some(())
    }
}

pub fn check_exit(text: &Rope, lines: Range<usize>, stop: &dyn Fn() -> bool) -> bool {
    if lines.end > text.len_lines() || lines.is_empty() {
        return false;
    }
    let next = if lines.end == text.len_lines() {
        Cow::Borrowed("")
    } else {
        let row = text.line(lines.end);
        if row.len_bytes() > LINE_LIMIT {
            return false;
        }
        Cow::from(row)
    };
    frontier::stable(text, lines, &next, stop)
}
