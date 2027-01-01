//! Reparse complete containers. An uncertain boundary or global dependency
//! deliberately returns to the cancellable full worker.
use super::*;
use violet_markdown::{BlockKind as Kind, Dependencies, LOCAL_BLOCKS, LOCAL_BYTES};

fn dependent(text: &str) -> bool {
    if !text.contains('[') {
        return false;
    }
    for line in text.lines() {
        let mut s = line;
        while let Some((head, tail)) = s.split_once('[') {
            if tail.starts_with('[')
                && let Some((_, end)) = tail.split_once("]]")
            {
                s = end;
                continue;
            }
            let Some((name, end)) = tail.split_once(']') else {
                return true;
            };
            let task = matches!(name, "x" | "X" | " ")
                && head.trim_end().ends_with(['-', '*', '+', '.', ')'])
                && end.starts_with(char::is_whitespace);
            if name.contains('[') || name.starts_with('^') || (!task && !end.starts_with('(')) {
                return true;
            }
            s = end;
        }
    }
    false
}
fn closed(kind: Kind, s: &str) -> bool {
    if kind == Kind::Fence {
        let mut it = s.trim().lines();
        let Some(open) = it.next() else {
            return false;
        };
        let Some(ch) = open.chars().next().filter(|c| matches!(c, '`' | '~')) else {
            return false;
        };
        let width = open.chars().take_while(|c| *c == ch).count();
        return width >= 3
            && it
                .next_back()
                .is_some_and(|l| l.trim().len() >= width && l.trim().chars().all(|c| c == ch));
    }
    !matches!(
        kind,
        Kind::Html | Kind::Definition | Kind::Blank | Kind::Math
    ) && !s.contains('<')
        && !dependent(s)
}

impl Document {
    pub fn update_markdown(
        &self,
        text: &Rope,
        pending: &Pending,
        cancelled: impl Fn() -> bool,
    ) -> MarkdownUpdate {
        #[cfg(feature = "md-native")]
        if window_limit(text.len_bytes()) || self.window_stats().is_some() {
            let top = pending.single_line().unwrap_or_default();
            let next = if window_limit(text.len_bytes()) {
                self.markdown_windows(text, pending, &[top..top + 64], &cancelled, |_| {})
            } else {
                Self::markdown(text, &cancelled)
            };
            let stats = next.parse_stats();
            return MarkdownUpdate {
                document: next,
                projection_unchanged: false,
                delta: ParseDelta {
                    previous: 0..self.md.as_ref().map_or(0, |m| m.text.len_lines()),
                    changed: 0..text.len_lines(),
                    stats,
                    ..Default::default()
                },
            };
        }
        let mut reason = Fallback::Initial;
        if self.md.is_some() && !cancelled() {
            if let Some(batch) = &pending.batch {
                if let Some(out) = self.batch_update(text, batch, &cancelled) {
                    return out;
                }
                reason = Fallback::Batch;
            } else if let Some(out) = self.reparse_line(text, pending, &cancelled) {
                return out;
            } else if pending.unchanged.is_some() {
                match self.container_update(text, pending, &cancelled) {
                    Ok(out) => return out,
                    Err(why) => {
                        reason = why;
                        #[cfg(feature = "md-native")]
                        if !cancelled()
                            && let Ok(restart) = self.restart_update(text, pending, &cancelled)
                        {
                            return restart;
                        }
                    }
                }
            } else {
                reason = Fallback::Batch
            }
        }
        let before = self.blocks().map_or(0, |x| x.len());
        let mut document = if cancelled() {
            Self::default()
        } else {
            Self::markdown(text, &cancelled)
        };
        let mut stats = document.parse_stats();
        if cancelled() {
            stats.fallback_reason = Fallback::Cancelled;
            stats.cancelled_work = stats.parsed_bytes;
        } else {
            stats.fallback_reason = reason;
        }
        if let Some(m) = &mut document.md {
            m.stats = stats;
        }
        let delta = ParseDelta {
            previous: 0..self.md.as_ref().map_or(0, |m| m.text.len_lines()),
            changed: 0..text.len_lines(),
            removed: before,
            inserted: stats.invalidated_blocks,
            stats,
            ..Default::default()
        };
        MarkdownUpdate {
            document,
            projection_unchanged: false,
            delta,
        }
    }

    fn batch_update(
        &self,
        text: &Rope,
        edits: &[Change],
        stop: &impl Fn() -> bool,
    ) -> Option<MarkdownUpdate> {
        let state = self.md.as_deref()?;
        let mut old = state.text.clone();
        let mut anchors = Vec::new();
        let mut delta = 0isize;
        let mut last = 0;
        let mut work = 0;
        for e in edits {
            if e.range.start < last || e.range.end > old.len_bytes() {
                return None;
            }
            let start = e.range.start.checked_add_signed(delta)?;
            let end = start.checked_add(e.inserted)?;
            if end > text.len_bytes() || end - start > LOCAL_BYTES {
                return None;
            }
            anchors.push((e, start..end));
            last = e.range.end;
            delta += e.inserted as isize - e.range.len() as isize;
        }
        let mut result = self.share_markdown();
        let mut stats = ParseStats::default();
        let mut first = usize::MAX;
        let mut through = 0;
        for (change, range) in anchors.into_iter().rev() {
            if stop() {
                return None;
            }
            let mut p = Pending::default();
            let n = old.len_lines();
            let a = old.byte_to_char(change.range.start);
            old.remove(a..old.byte_to_char(change.range.end));
            old.insert(a, &text.byte_slice(range).to_string());
            p.record(&old, n, std::slice::from_ref(change));
            let update = result
                .reparse_line(&old, &p, stop)
                .or_else(|| result.container_update(&old, &p, stop).ok())?;
            let obs = update.delta.stats;
            work += obs.parsed_bytes;
            if work > LOCAL_BYTES {
                return None;
            }
            stats.rebuilt_pages += obs.rebuilt_pages;
            stats.invalidated_blocks += obs.invalidated_blocks;
            stats.highlighted_bytes += obs.highlighted_bytes;
            first = first.min(update.delta.changed.start);
            through = through.max(update.delta.changed.end);
            result = update.document;
        }
        if old.len_bytes() != text.len_bytes() || edits.is_empty() {
            return None;
        }
        let md = result.md.as_mut()?;
        md.text = text.clone();
        stats.parsed_bytes = work;
        stats.reused_pages = result.rows.page_count().saturating_sub(stats.rebuilt_pages);
        md.stats = stats;
        Some(MarkdownUpdate {
            document: result,
            projection_unchanged: false,
            delta: ParseDelta {
                previous: first..through,
                changed: first..through,
                stats,
                ..Default::default()
            },
        })
    }

    fn container_update(
        &self,
        text: &Rope,
        pending: &Pending,
        stop: &impl Fn() -> bool,
    ) -> Result<MarkdownUpdate, Fallback> {
        let state = self.md.as_deref().ok_or(Fallback::Initial)?;
        let (prefix, suffix) = pending.unchanged.ok_or(Fallback::Batch)?;
        let old = &state.text;
        let old_end = old
            .len_bytes()
            .checked_sub(suffix)
            .ok_or(Fallback::Boundary)?;
        if old_end < prefix || text.len_bytes() < prefix + suffix {
            return Err(Fallback::Boundary);
        }
        let mut first = state
            .blocks
            .line(old.byte_to_line(prefix))
            .ok_or(Fallback::Boundary)?;
        let mut last = state
            .blocks
            .line(old.byte_to_line(old_end))
            .ok_or(Fallback::Boundary)?;
        let blank = |n| line_range(old, n).is_empty();
        while first.lines.start > 0 && !blank(first.lines.start - 1) {
            first = state
                .blocks
                .get(first.ordinal.checked_sub(1).ok_or(Fallback::Boundary)?)
                .ok_or(Fallback::Boundary)?;
            if last.source.end - first.source.start > LOCAL_BYTES {
                return Err(Fallback::Budget);
            }
        }
        while last.lines.end < old.len_lines() && !blank(last.lines.end - 1) {
            last = state
                .blocks
                .get(last.ordinal + 1)
                .ok_or(Fallback::Boundary)?;
            if last.source.end - first.source.start > LOCAL_BYTES {
                return Err(Fallback::Budget);
            }
        }
        let range = first.source.start..last.source.end;
        let cut = first.lines.start..last.lines.end;
        let count = last.ordinal - first.ordinal + 1;
        let diff = text.len_bytes() as isize - old.len_bytes() as isize;
        let line_delta = text.len_lines() as isize - old.len_lines() as isize;
        let end = range
            .end
            .checked_add_signed(diff)
            .ok_or(Fallback::Boundary)?;
        let n = cut
            .end
            .checked_add_signed(line_delta)
            .ok_or(Fallback::Boundary)?;
        if count > LOCAL_BLOCKS
            || range.len() > LOCAL_BYTES
            || end.saturating_sub(range.start) > LOCAL_BYTES
        {
            return Err(Fallback::Budget);
        }
        if end <= range.start
            || n <= cut.start
            || n > text.len_lines()
            || end != text.line_to_byte(n)
            || (n < text.len_lines() && !line_range(text, n - 1).is_empty())
            || range.start > prefix
            || range.end < old_end
            || text.line_to_byte(cut.start) != range.start
        {
            return Err(Fallback::Boundary);
        }
        if first.dependencies.0 & (Dependencies::REFERENCE | Dependencies::FOOTNOTE) != 0
            || matches!(first.kind, Kind::Table | Kind::Fence) && count != 1
        {
            return Err(Fallback::Dependencies);
        }
        let was: Cow<'_, str> = old.byte_slice(range.clone()).into();
        let now: Cow<'_, str> = text.byte_slice(range.start..end).into();
        if !closed(first.kind, &was) || !closed(first.kind, &now) || now.trim().is_empty() || stop()
        {
            return Err(Fallback::Dependencies);
        }
        if first.kind != Kind::Fence
            && (now.contains("```")
                || now.contains("~~~")
                || was.contains("```")
                || was.contains("~~~"))
        {
            return Err(Fallback::Boundary);
        }
        let fragment = Rope::from_str(&now);
        let mut portion = Self::markdown(&fragment, stop);
        let meta = portion.md.take().ok_or(Fallback::Cancelled)?;
        let mut blocks = meta.blocks;
        let tail = blocks.len().checked_sub(1).ok_or(Fallback::Structure)?;
        let l = blocks.get(0).unwrap();
        let r = blocks.get(tail).unwrap();
        if blocks.len() > LOCAL_BLOCKS
            || l.kind != first.kind
            || r.kind != last.kind
            || matches!(
                first.kind,
                Kind::List | Kind::Fence | Kind::Quote | Kind::Table
            ) && blocks.len() != 1
            || first.kind == Kind::List
                && was.trim_start().chars().next() != now.trim_start().chars().next()
        {
            return Err(Fallback::Structure);
        }
        let extra = fragment.len_lines() - (n - cut.start);
        if extra > 0 {
            blocks = blocks.resized_lines(tail, 0, -(extra as isize));
        }
        self.install(text, first, last, portion, blocks, meta.stats)
    }

    #[cfg(feature = "md-native")]
    fn restart_update(
        &self,
        text: &Rope,
        pending: &Pending,
        stop: &impl Fn() -> bool,
    ) -> Result<MarkdownUpdate, Fallback> {
        let state = self.md.as_ref().ok_or(Fallback::Initial)?;
        let (prefix, suffix) = pending.unchanged.ok_or(Fallback::Batch)?;
        let plan = violet_markdown_native::restart(
            &state.text,
            text,
            &state.blocks,
            prefix,
            suffix,
            stop,
        )?;
        let fragment = Rope::from(text.byte_slice(plan.current));
        let mut part = Self::parse_document(
            &fragment,
            stop,
            progressive::Progress {
                visible: 0..0,
                emit: None,
                sent: false,
                jobs: vec![],
                references: state.defs.clone(),
            },
        );
        let meta = part.md.take().ok_or(Fallback::Cancelled)?;
        let mut blocks = meta.blocks;
        if blocks.is_empty()
            || blocks.len() > LOCAL_BLOCKS
            || blocks.get(0).unwrap().kind == Kind::Blank
        {
            return Err(Fallback::Structure);
        }
        let extra = fragment.len_lines() - plan.new_lines.len();
        if extra > 0 {
            blocks = blocks.resized_lines(blocks.len() - 1, 0, -(extra as isize))
        }
        self.install(text, plan.first, plan.last, part, blocks, meta.stats)
    }

    fn install(
        &self,
        text: &Rope,
        first: violet_markdown::Block,
        last: violet_markdown::Block,
        mut portion: Self,
        blocks: violet_markdown::BlockIndex,
        mut stats: ParseStats,
    ) -> Result<MarkdownUpdate, Fallback> {
        let state = self.md.as_ref().ok_or(Fallback::Initial)?;
        let old = &state.text;
        let cut = first.lines.start..last.lines.end;
        let range = first.source.start..last.source.end;
        let count = last.ordinal - first.ordinal + 1;
        let diff = text.len_bytes() as isize - old.len_bytes() as isize;
        let line_delta = text.len_lines() as isize - old.len_lines() as isize;
        let n = cut
            .end
            .checked_add_signed(line_delta)
            .ok_or(Fallback::Boundary)?;
        let l = blocks.get(0).ok_or(Fallback::Structure)?;
        let updated = if count == 1 && blocks.len() == 1 && l.kind == first.kind {
            state.blocks.revised(first.ordinal, diff, line_delta, &l)
        } else {
            state
                .blocks
                .splice(first.ordinal..last.ordinal + 1, blocks.clone())
        };
        let mut out = self.share_markdown();
        let changed = cut.start..n;
        // Even a single unstyled paragraph can be absent from sparse storage.
        // Only reparse_line has established that a mutable page exists.
        let title_only = line_delta == 0
            && count == 1
            && first.kind == Kind::Heading
            && blocks.len() == 1
            && self.rows.heading(cut.start) == portion.rows.heading(0);
        out.rows = self
            .rows
            .splice(
                cut.clone(),
                old.len_lines(),
                changed.len(),
                std::mem::take(&mut portion.rows),
                range.start,
                diff,
            )
            .ok_or(Fallback::Budget)?;
        if title_only && let Some((_, title)) = portion.outline.first() {
            let i = out
                .outline
                .binary_search_by_key(&cut.start, |r| r.0)
                .map_err(|_| Fallback::Structure)?;
            Arc::make_mut(&mut out.outline)[i].1.clone_from(title);
        } else {
            out.splice_outline(&portion, cut.clone(), line_delta, text.len_lines());
        }
        stats.invalidated_blocks = count;
        stats.reused_pages = self
            .rows
            .page_count()
            .saturating_sub(cut.len().div_ceil(PAGE));
        let md = out.md.as_mut().unwrap();
        md.text = text.clone();
        md.blocks = updated;
        md.stats = stats;
        md.samples = md.samples.wrapping_add(1);
        let delta = ParseDelta {
            previous: cut,
            changed,
            inserted: blocks.len(),
            removed: count,
            reused: state.blocks.len() - count,
            stats,
        };
        Ok(MarkdownUpdate {
            document: out,
            projection_unchanged: false,
            delta,
        })
    }

    fn splice_outline(&mut self, local: &Self, cut: Range<usize>, lines: isize, total: usize) {
        let shift = |n: usize| {
            if n >= cut.end {
                n.saturating_add_signed(lines)
            } else {
                n
            }
        };
        let a = self.outline.partition_point(|v| v.0 < cut.start);
        let b = self.outline.partition_point(|v| v.0 < cut.end);
        let same_levels = a == b && local.outline.is_empty();
        if !same_levels || lines != 0 {
            self.outline = Arc::new(
                self.outline[..a]
                    .iter()
                    .cloned()
                    .chain(
                        local
                            .outline
                            .iter()
                            .map(|(i, s)| (i + cut.start, s.clone())),
                    )
                    .chain(
                        self.outline[b..]
                            .iter()
                            .map(|(n, s)| (shift(*n), s.clone())),
                    )
                    .collect(),
            );
        }
        self.shift_unpainted(&cut, lines);
        if lines != 0
            || !local.fences.is_empty()
            || self.fences.iter().any(|f| cut.contains(&f.lines.start))
        {
            self.fences = Arc::new(
                self.fences
                    .iter()
                    .filter(|f| f.lines.start < cut.start)
                    .cloned()
                    .chain(local.fences.iter().map(|f| FenceHighlights {
                        lines: shifted(&f.lines, cut.start as isize),
                        spans: f.spans.clone(),
                        offset: f.offset,
                    }))
                    .chain(
                        self.fences
                            .iter()
                            .filter(|f| f.lines.start >= cut.end)
                            .map(|f| FenceHighlights {
                                lines: shifted(&f.lines, lines),
                                spans: f.spans.clone(),
                                offset: f.offset,
                            }),
                    )
                    .collect(),
            );
        }
        if lines != 0
            || !local.diagrams.is_empty()
            || self.diagrams.range(cut.clone()).next().is_some()
        {
            self.diagrams = Arc::new(
                self.diagrams
                    .iter()
                    .filter(|(n, _)| !cut.contains(n))
                    .map(|(&n, (k, v))| (shift(n), (shift(*k), v.clone())))
                    .chain(
                        local
                            .diagrams
                            .iter()
                            .map(|(n, (k, v))| (n + cut.start, (k + cut.start, v.clone()))),
                    )
                    .collect(),
            );
        }
        if lines == 0
            && same_levels
            && self.folds.range(cut.clone()).next().is_none()
            && local.folds.is_empty()
        {
            return;
        }
        // The source is ordered already. Insert directly, avoiding a
        // temporary sorted vector and a second tree-wide heading walk.
        let mut folds = BTreeMap::new();
        for (&start, &end) in self.folds.iter() {
            if !cut.contains(&start) {
                let latter = if same_levels && end + 1 == cut.end {
                    end.saturating_add_signed(lines)
                } else {
                    shift(end)
                };
                if latter > shift(start) {
                    folds.insert(shift(start), latter);
                }
            }
        }
        for (a, b) in local.folds.iter() {
            folds.insert(cut.start + a, cut.start + b);
        }
        if !same_levels {
            let mut ends = [total; 7];
            for (line, _) in self.outline.iter().rev() {
                let level = self.rows.heading(*line) as usize;
                let end = ends[level].saturating_sub(1);
                folds.remove(line);
                if end > *line {
                    folds.insert(*line, end);
                }
                ends[level..].fill(*line);
            }
            folds.retain(|&n, _| {
                self.rows.heading(n) > 0 || self.rows.block(&n).is_some_and(|r| r.code)
            });
        }
        self.folds = Arc::new(folds);
    }
}
