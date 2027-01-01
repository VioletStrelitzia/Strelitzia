//! Share sparse pages between immutable parses. A page's byte shift applies to
//! whole ranges, including groups whose beginnings are on a different page.
use super::*;
mod assemble;
mod cold;
pub(super) use assemble::InlineRow;
mod pieces;
mod update;
use pieces::Piece;

const PAGE: usize = 128;
const GROUP_PAGES: usize = 32;

// Apply the same conservative eligibility check before and after an edit.
// Block syntax must also have been recognized as a standalone paragraph.
pub(super) fn paragraph_start(raw: &str) -> bool {
    raw.starts_with(char::is_alphabetic)
        || raw.starts_with('[')
        || (raw.starts_with("**") && !raw.starts_with("***"))
}

// Single-line edits copy one group of page descriptors. A suffix of whole
// groups only needs a byte shift, even when it contains many expanded blocks.
#[derive(Default, Clone)]
struct PageGroup {
    shift: isize,
    pages: Arc<BTreeMap<usize, Page>>,
}

#[derive(Default, Clone)]
struct Page {
    shift: isize,
    isolated: u128,
    hot: bool,
    rows: Arc<PageRows>,
}

#[derive(Default, Clone)]
struct PageRows {
    blocks: BTreeMap<u8, Row>,
    // At most one table per page uses the compact representation. Keep
    // additional tables and structural rows as full rows.
    table: Option<Arc<Table>>,
    // Storage and edit eligibility are independent. A reference may be
    // packed but cannot be reparsed without its external definitions.
    packed: u128,
    // Only pages containing a heading or a quote pay for this direct lookup.
    styles: Option<Box<[Style; PAGE]>>,
    marks: Vec<InlineMark>,
    // Keep parsed destinations, including escapes and reference resolutions.
    // Packed pages only lose marks on edits; their link offsets stay immutable.
    links: String,
    link_ends: Vec<u16>,
}

#[derive(Default, Clone, Copy)]
struct Style(u8);
impl Style {
    const QUOTE: u8 = 0x80;
    fn new(row: &Row) -> Self {
        Self(row.heading | if row.quote { Self::QUOTE } else { 0 })
    }
    fn heading(self) -> u8 {
        self.0 & !Self::QUOTE
    }
    fn quote(self) -> bool {
        self.0 & Self::QUOTE != 0
    }
}

// All byte offsets are relative to the physical line, including indentation.
#[derive(Clone)]
struct InlineMark {
    outer: Range<u16>,
    inner: Range<u16>,
    line: u8,
    ink: Ink,
    link: u16,
}

// Two tag bits avoid retaining an expanded Row for every line with inline math.
// The remaining 14 bits index the page-local UTF-8 payload arena.
const NO_LINK: u16 = u16::MAX;
const FORMULA: u16 = 1 << 15;
const DISPLAY: u16 = 1 << 14;
const SLOT: u16 = DISPLAY - 1;
const _: () = assert!(size_of::<InlineMark>() <= 12);

impl PageRows {
    fn pack(&mut self, line: u8, base: usize) {
        let Some(row) = self.blocks.get(&line) else {
            return;
        };
        if row.marks.is_empty() && row.table.is_none() || !self.fits(line, base, row) {
            return;
        }
        let mut row = self.blocks.remove(&line).unwrap();
        if self.table.is_none() {
            self.table = row.table.take();
        }
        self.store(line, base, &row);
    }

    fn fits(&self, line: u8, base: usize, row: &Row) -> bool {
        if row.code
            || row.fence
            || row
                .table
                .as_ref()
                .is_some_and(|t| self.table.as_ref().is_some_and(|p| !Arc::ptr_eq(p, t)))
            || row.header
            || row.separator
            || row.rule
            || row.group.is_some()
        {
            return false;
        }
        let marks = &row.marks;
        let mut link_bytes = self.links.len();
        self.link_ends.len() + marks.len() <= SLOT as usize
            && self.marks.last().is_none_or(|m| m.line < line)
            && !marks.iter().any(|m| {
                match (&m.media, &m.link) {
                    (Some(Media::Formula(value, _)), None) => link_bytes += value.len(),
                    (None, Some(target)) => link_bytes += target.len(),
                    (None, None) => (),
                    _ => return true,
                }
                link_bytes > u16::MAX as usize
                    || m.outer.start < base
                    || m.outer.end.saturating_sub(base) > u16::MAX as usize
                    || m.inner.start < m.outer.start
                    || m.inner.end > m.outer.end
                    || m.inner.start > m.inner.end
            })
    }

    fn style(&self, line: u8) -> Style {
        self.styles
            .as_ref()
            .map_or(Style::default(), |s| s[line as usize])
    }

    fn store(&mut self, line: u8, base: usize, row: &Row) {
        let marks = &row.marks;
        let style = Style::new(row);
        if style.0 != 0 {
            self.styles
                .get_or_insert_with(|| Box::new([Style::default(); PAGE]))[line as usize] = style;
        }
        self.packed |= 1 << line;
        let relative = |r: Range<usize>| (r.start - base) as u16..(r.end - base) as u16;
        self.marks.reserve(marks.len());
        for m in marks {
            let link = match (&m.link, &m.media) {
                (Some(value), None) => self.payload(value, 0),
                (None, Some(Media::Formula(value, display))) => {
                    self.payload(value, FORMULA | if *display { DISPLAY } else { 0 })
                }
                _ => NO_LINK,
            };
            self.marks.push(InlineMark {
                outer: relative(m.outer.clone()),
                inner: relative(m.inner.clone()),
                line,
                ink: m.ink,
                link,
            })
        }
    }
    fn payload(&mut self, value: &str, flags: u16) -> u16 {
        let slot = self.link_ends.len() as u16;
        self.links.push_str(value);
        self.link_ends.push(self.links.len() as u16);
        slot | flags
    }
    fn value(&self, code: u16) -> &str {
        let slot = (code & SLOT) as usize;
        let start = if slot == 0 {
            0
        } else {
            self.link_ends[slot - 1]
        };
        &self.links[start as usize..self.link_ends[slot] as usize]
    }
    fn table_at(&self, n: usize) -> Option<&Arc<Table>> {
        self.table.as_ref().filter(|t| t.lines.contains(&n))
    }

    fn project(&self, n: usize, base: usize, shift: isize) -> Option<Row> {
        let line = (n % PAGE) as u8;
        if self.packed & (1 << line) == 0 {
            let mut row = self.blocks.get(&line)?.clone();
            row.shift(shift);
            return Some(row);
        }
        let start = self.marks.partition_point(|m| m.line < line);
        let marks = &self.marks[start..];
        let end = marks.partition_point(|m| m.line == line);
        let absolute = |r: &Range<u16>| base + r.start as usize..base + r.end as usize;
        let marks = marks[..end]
            .iter()
            .map(|m| Mark {
                outer: absolute(&m.outer),
                inner: absolute(&m.inner),
                ink: m.ink,
                link: (m.link != NO_LINK && m.link & FORMULA == 0)
                    .then(|| Arc::from(self.value(m.link))),
                media: (m.link != NO_LINK && m.link & FORMULA != 0)
                    .then(|| Media::Formula(self.value(m.link).into(), m.link & DISPLAY != 0)),
            })
            .collect();
        let style = self.style(line);
        Some(Row {
            marks,
            heading: style.heading(),
            quote: style.quote(),
            table: self.table_at(n).cloned(),
            ..Row::default()
        })
    }
}

#[derive(Default, Clone)]
pub struct Rows(
    BTreeMap<usize, PageGroup>,
    Option<Arc<Vec<Piece>>>,
    Arc<std::collections::BTreeSet<usize>>,
);

pub struct MarkdownUpdate {
    pub delta: ParseDelta,
    pub document: Document,
    /// True only when the pending projection already matches the new parse.
    pub projection_unchanged: bool,
}

impl Row {
    pub(super) fn shift(&mut self, delta: isize) {
        if delta == 0 {
            return;
        }
        for mark in &mut self.marks {
            mark.outer = shifted(&mark.outer, delta);
            mark.inner = shifted(&mark.inner, delta);
        }
        if let Some(group) = &mut self.group {
            *group = shifted(group, delta);
        }
    }
}

impl Rows {
    pub(super) fn compact(&mut self) {
        // After packing the final row BTreeMap still owns an empty root node.
        // Discard it only once per page, after all marks have been collected.
        for group in self.0.values_mut() {
            for page in Arc::make_mut(&mut group.pages).values_mut() {
                Arc::make_mut(&mut page.rows).shrink();
            }
        }
    }

    fn pages(&self) -> impl Iterator<Item = &Page> {
        self.0.values().flat_map(|g| g.pages.values())
    }
    fn page(&self, line: usize) -> Option<(&Page, isize)> {
        let index = line / PAGE;
        let group = self.0.get(&(index / GROUP_PAGES))?;
        let page = group.pages.get(&index)?;
        Some((page, group.shift + page.shift))
    }
    fn building_page(&mut self, line: usize) -> &mut Page {
        let index = line / PAGE;
        let group = self.0.entry(index / GROUP_PAGES).or_default();
        Arc::make_mut(&mut group.pages).entry(index).or_default()
    }
    pub(super) fn independent_paragraph(row: Option<&Row>, raw: &str, start: usize) -> bool {
        paragraph_start(raw)
            && !raw.contains('<')
            && !raw.contains('|')
            && Self::inline_set(row, raw, start)
    }
    // Only simple inline links are independent of definitions elsewhere. Check the
    // parser's actual spans, so references, footnotes and unmatched brackets fail closed.
    fn inline_set(row: Option<&Row>, raw: &str, start: usize) -> bool {
        if !raw.contains('[') && !raw.contains(']') {
            return true;
        }
        let Some(row) = row else { return false };
        let mut brackets = raw
            .bytes()
            .enumerate()
            .filter(|(_, c)| matches!(c, b'[' | b']'));
        for link in row.marks.iter().filter(|m| m.link.is_some()) {
            let Some((open, b'[')) = brackets.next() else {
                return false;
            };
            let Some((close, b']')) = brackets.next() else {
                return false;
            };
            if start + open != link.outer.start
                || start + close != link.inner.end
                || raw[open..].starts_with("[^")
                || link.outer.end <= start + close + 2
                || !raw[close..].starts_with("](")
            {
                return false;
            }
        }
        brackets.next().is_none()
    }
    pub(super) fn page_count(&self) -> usize {
        self.0.values().map(|g| g.pages.len()).sum::<usize>() + self.summed(Rows::page_count)
    }
    pub fn len(&self) -> usize {
        self.summed(Rows::len)
            + self
                .pages()
                .map(|p| p.rows.blocks.len() + p.rows.packed.count_ones() as usize)
                .sum::<usize>()
    }
    pub fn is_empty(&self) -> bool {
        self.1
            .as_ref()
            .is_none_or(|p| p.iter().all(|v| v.rows.is_empty()))
            && self
                .pages()
                .all(|p| p.rows.blocks.is_empty() && p.rows.packed == 0)
    }
    pub(super) fn storage_bytes(&self) -> usize {
        self.weight()
    }
    pub(super) fn finish_paragraph(&mut self, line: usize, base: usize) {
        let page = self.building_page(line);
        let at = (line % PAGE) as u8;
        page.isolated |= 1 << at;
        Arc::make_mut(&mut page.rows).pack(at, base);
    }
    /// A table usually spans many pages. Register its body with one
    /// bit mask per page. Only exceptional rows and cell marks allocate.
    pub(super) fn begin_table(
        &mut self,
        table: Arc<Table>,
        top: bool,
        cancelled: &impl Fn() -> bool,
    ) -> bool {
        let mut n = table.lines.start;
        while n < table.lines.end {
            if cancelled() {
                return false;
            }
            let end = ((n / PAGE + 1) * PAGE).min(table.lines.end);
            let page = self.building_page(n);
            let rows = Arc::make_mut(&mut page.rows);
            let compact = top && rows.table.is_none();
            let body = (table.lines.start + 2).max(n);
            if compact && body < end {
                let from = body % PAGE;
                let to = (end - 1) % PAGE;
                page.isolated |= (u128::MAX << from) & (u128::MAX >> (PAGE - 1 - to));
                rows.table = Some(table.clone())
            }
            for line in n..if compact { end.min(body) } else { end } {
                let row = rows.blocks.entry((line % PAGE) as u8).or_default();
                row.table = Some(table.clone());
                row.header = line == table.lines.start;
                row.separator = line == table.lines.start + 1;
            }
            if !compact && top {
                for line in body..end {
                    page.isolated |= 1 << (line % PAGE)
                }
            }
            n = end;
        }
        true
    }
    pub(super) fn finish_table_row(&mut self, line: usize, base: usize) {
        let id = line / PAGE;
        let Some(g) = self.0.get_mut(&(id / GROUP_PAGES)) else {
            return;
        };
        let Some(page) = Arc::make_mut(&mut g.pages).get_mut(&id) else {
            return;
        };
        let at = (line % PAGE) as u8;
        let rows = Arc::make_mut(&mut page.rows);
        if let Some(table) = rows.table_at(line).cloned() {
            if let Some(row) = rows.blocks.get_mut(&at) {
                row.table = Some(table);
            } else {
                rows.packed |= 1 << at;
                return;
            }
        }
        if rows.blocks.get(&at).is_some_and(|r| r.table.is_some()) {
            rows.pack(at, base)
        }
    }
    pub(super) fn row_mut(&mut self, line: usize) -> &mut Row {
        let page = self.building_page(line);
        Arc::make_mut(&mut page.rows)
            .blocks
            .entry((line % PAGE) as u8)
            .or_default()
    }
    pub(super) fn block(&self, line: &usize) -> Option<&Row> {
        if let Some(p) = self.piece(*line) {
            return p.rows.block(&p.local(*line));
        }
        self.page(*line)?.0.rows.blocks.get(&((line % PAGE) as u8))
    }
    pub fn heading(&self, line: usize) -> u8 {
        if let Some(p) = self.piece(line) {
            return p.rows.heading(p.local(line));
        }
        let Some((page, _)) = self.page(line) else {
            return 0;
        };
        let at = (line % PAGE) as u8;
        if page.rows.packed & (1 << at) != 0 {
            return page.rows.style(at).heading();
        }
        page.rows.blocks.get(&at).map_or(0, |row| row.heading)
    }
    pub(super) fn group_start(&self, line: usize) -> usize {
        if let Some(p) = self.piece(line) {
            return p
                .rows
                .group_start(p.local(line))
                .saturating_add_signed(p.delta);
        }
        let (page, shift) = self.page(line).expect("fenced code page");
        let row = &page.rows.blocks[&((line % PAGE) as u8)];
        row.group
            .as_ref()
            .expect("fenced code group")
            .start
            .saturating_add_signed(shift)
    }
    pub(super) fn projected(&self, line: usize, base: usize, delta: isize) -> Option<Row> {
        if let Some(p) = self.piece(line) {
            let mut r = p.rows.projected(p.local(line), base, p.delta + delta)?;
            if let Some(t) = &mut r.table
                && p.start != p.origin
            {
                let move_by = p.start as isize - p.origin as isize;
                Arc::make_mut(t).lines = shifted(&t.lines, move_by);
            }
            return Some(r);
        }
        let (page, shift) = self.page(line)?;
        page.rows.project(line, base, shift + delta)
    }
    fn replace(&mut self, line: usize, row: Option<Row>, delta: isize) {
        let index = line / PAGE;
        let at = (line % PAGE) as u8;
        let group_id = index / GROUP_PAGES;
        let group = self.0.get_mut(&group_id).unwrap();
        let pages = Arc::make_mut(&mut group.pages);
        let page = pages.get_mut(&index).unwrap();
        Arc::make_mut(&mut self.2).insert(index);
        page.hot = true;
        let rows = Arc::make_mut(&mut page.rows);
        // Keep the edited row expanded until the next full parse.
        rows.packed &= !(1 << at);
        rows.marks.retain(|m| m.line != at);
        let shift = group.shift + page.shift;
        for (&n, existing) in rows.blocks.iter_mut() {
            existing.shift(shift + if n > at { delta } else { 0 });
        }
        // This page now uses current absolute offsets, including the replacement.
        page.shift = -group.shift;
        if let Some(row) = row {
            rows.blocks.insert(at, row);
        } else {
            rows.blocks.remove(&at);
        }
        if delta != 0 {
            for (_, page) in pages.range_mut(index + 1..) {
                page.shift += delta;
            }
            for (_, group) in self.0.range_mut(group_id + 1..) {
                group.shift += delta;
            }
        }
    }
}

impl Document {
    /// A closed fence can be hidden in reading mode, or visible while editing.
    /// The scroll track belongs below the last *visible* row of the block.
    pub fn fence_at(&self, line: usize, pending: &Pending) -> bool {
        pending
            .map(line)
            .and_then(|(n, _)| self.rows.block(&n))
            .is_some_and(|row| row.fence)
    }

    // During debounce or IME preedit, project unchanged marks on the dirty row.
    // The prefix and suffix refer to the parsed snapshot and the current text.
    pub(super) fn pending_row(&self, text: &Rope, line: usize, pending: &Pending) -> Option<Row> {
        let (prefix, suffix) = pending.unchanged?;
        let mut delta = 0;
        for (dirty, lines, bytes) in &pending.edits {
            if *lines != 0 || !dirty.contains(&line) {
                return None;
            }
            delta += bytes;
        }
        let mut row = self.rows.projected(line, text.line_to_byte(line), 0)?;
        // A single-line edit inside a code block keeps the surrounding group
        // and its horizontal position until the new parse arrives.
        if row.code && !row.fence && !row.quote {
            let group = row.group.as_mut()?;
            group.end = group.end.saturating_add_signed(delta);
            return Some(row);
        }
        if row.table.is_none() && (row.marks.is_empty() || row.group.is_some() || row.code) {
            return None;
        }
        let tail = (text.len_bytes() - suffix).saturating_add_signed(-delta);
        row.marks.retain_mut(|m| {
            if m.outer.start >= tail {
                m.outer = shifted(&m.outer, delta);
                m.inner = shifted(&m.inner, delta);
                true
            } else if m.media.is_none() && m.inner.start <= prefix && tail <= m.inner.end {
                m.outer.end = m.outer.end.saturating_add_signed(delta);
                m.inner.end = m.inner.end.saturating_add_signed(delta);
                true
            } else {
                m.outer.end <= prefix
            }
        });
        Some(row)
    }

    pub(super) fn reparse_line(
        &self,
        text: &Rope,
        pending: &Pending,
        cancelled: &impl Fn() -> bool,
    ) -> Option<MarkdownUpdate> {
        let (prefix, suffix) = pending.unchanged?;
        let n = pending.single_line()?;
        let state = self.md.as_deref()?;
        let block = state.blocks.line(n)?;
        let (storage, index) = self
            .rows
            .piece(n)
            .map_or((&self.rows, n), |p| (&*p.rows, p.local(n)));
        let (page, _) = storage.page(index)?;
        if cancelled() || page.isolated & (1 << (index % PAGE)) == 0 {
            return None;
        }
        let range = line_range(text, n);
        if range.len() > 16384 || prefix < range.start || text.len_bytes() - suffix > range.end {
            return None;
        }
        let raw: Cow<'_, str> = text.byte_slice(range.clone()).into();
        // Link definitions, footnotes and HTML can depend on distant blocks.
        if raw.contains(['<', '\r', '\n']) {
            return None;
        }
        let prior = self.rows.projected(n, state.text.line_to_byte(n), 0);
        let table = prior.as_ref().and_then(|row| row.table.as_ref());
        let quoted = prior.as_ref().is_some_and(|row| row.quote);
        let mut body = range.start;
        let mut sampled = false;
        let (sample, local) = if let Some(table) = table {
            // Sampled cells determine the column widths; refresh the table identity
            // for these edits so the viewport compares the new measurements.
            sampled = n < table.lines.start + 12;
            let old = line_range(&state.text, n);
            let was: Cow<'_, str> = state.text.byte_slice(old.clone()).into();
            if !Rows::inline_set(prior.as_ref(), &was, old.start)
                || n < table.lines.start + 2
                || !raw.starts_with('|')
                || !raw.ends_with('|')
                || raw.matches('|').count() != was.matches('|').count()
            {
                return None;
            }
            let header =
                text.line_to_byte(table.lines.start)..text.line_to_byte(table.lines.start + 2);
            if header.len() > 16384 {
                return None;
            }
            let mut sample = text.byte_slice(header).to_string();
            sample.push_str(&raw);
            (Rope::from_str(&sample), 2)
        } else if quoted {
            // The separators belong to the same quote and must survive the
            // edit. A new marker, a lazy continuation or a definition forces
            // a normal container update. No independent offset is guessed.
            let old = &state.text;
            if block.kind != violet_markdown::BlockKind::Quote
                || n == 0
                || n + 1 >= old.len_lines()
                || old.line_to_byte(n) != range.start
                || ![n - 1, n + 1].into_iter().all(|at| {
                    let lr = line_range(old, at);
                    lr.len() <= 8 && matches!(old.byte_slice(lr).as_str(), Some(">" | "> "))
                })
            {
                return None;
            }
            let content = raw.strip_prefix("> ")?;
            body += 2;
            if !paragraph_start(content) || content.contains('|') {
                return None;
            }
            (Rope::from_str(content), 0)
        } else {
            if !paragraph_start(&raw) || raw.contains('|') {
                return None;
            }
            (Rope::from_str(&raw), 0)
        };
        let parsed = Self::full_markdown(&sample, cancelled);
        let mask = parsed.rows.page(local)?.0.isolated;
        if mask & (1 << local) == 0 {
            return None;
        }
        let mut replacement = parsed.rows.projected(
            local,
            body,
            body as isize - sample.line_to_byte(local) as isize,
        );
        if quoted {
            let row = replacement.get_or_insert_with(Row::default);
            row.quote = true;
            row.marks
                .insert(0, mark(range.clone(), body..range.end, Ink::Normal));
        }
        if let Some(table) = table {
            let row = replacement.as_mut()?;
            if !Rows::inline_set(Some(row), &raw, range.start) {
                return None;
            }
            let new = row.table.as_ref()?;
            if new.align != table.align || new.lines != (0..3) {
                return None;
            }
            row.table = Some(table.clone());
        }
        // Other rows only move by the byte delta, already applied by Pending::map.
        let mut metadata = parsed.blocks()?.line(local)?;
        if table.is_some() || quoted {
            let links = |r: Option<&Row>| {
                r.map_or(0, |v| v.marks.iter().filter(|m| m.link.is_some()).count()) as u16
            };
            let before = links(prior.as_ref());
            let after = links(replacement.as_ref());
            if block.inline_links == u16::MAX && before != after {
                return None;
            }
            metadata = block.clone();
            metadata.inline_links = block
                .inline_links
                .checked_sub(before)?
                .saturating_add(after);
            let flag = violet_markdown::Dependencies::LINK;
            if metadata.inline_links == 0 {
                metadata.dependencies.0 &= !flag
            } else {
                metadata.dependencies.0 |= flag
            }
        }
        let projection_unchanged = self.pending_row(text, n, pending) == replacement;
        let delta = pending.edits.iter().map(|e| e.2).sum();
        let mut document = self.share_markdown();
        document.rows.replace_piece(n, replacement, delta);
        let md = document.md.as_mut().unwrap();
        md.text = text.clone();
        md.blocks = state.blocks.revised(block.ordinal, delta, 0, &metadata);
        if sampled {
            md.samples = md.samples.wrapping_add(1);
        }
        md.stats = ParseStats {
            parsed_bytes: sample.len_bytes(),
            invalidated_blocks: 1,
            rebuilt_pages: 1,
            reused_pages: self.rows.page_count().saturating_sub(1),
            ..Default::default()
        };
        Some(MarkdownUpdate {
            delta: ParseDelta {
                previous: n..n + 1,
                changed: n..n + 1,
                inserted: 1,
                removed: 1,
                reused: md.blocks.len() - 1,
                stats: md.stats,
            },
            document,
            projection_unchanged: projection_unchanged && !sampled,
        })
    }
}

#[cfg(test)]
mod tests;
