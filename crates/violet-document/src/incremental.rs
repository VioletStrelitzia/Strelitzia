//! Share sparse pages between immutable parses. A page's byte shift applies to
//! whole ranges, including groups whose beginnings are on a different page.
use super::*;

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
    rows: Arc<PageRows>,
}

#[derive(Default, Clone)]
struct PageRows {
    blocks: BTreeMap<u8, Row>,
    // At most one table per page uses the compact representation. Keep
    // additional tables, complex rows and all headings as full rows.
    table: Option<Arc<Table>>,
    paragraphs: u128,
    marks: Vec<InlineMark>,
    // Keep parsed destinations, including escapes and reference resolutions.
    // Packed pages only lose marks on edits; their link offsets stay immutable.
    links: String,
    link_ends: Vec<u16>,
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

const NO_LINK: u16 = u16::MAX;
const _: () = assert!(size_of::<InlineMark>() <= 12);

impl PageRows {
    fn pack(&mut self, line: u8, base: usize) {
        let Some(row) = self.blocks.get(&line) else {
            return;
        };
        let mut link_bytes = self.links.len();
        if row.heading != 0
            || row.quote
            || row.code
            || row.fence
            || row
                .table
                .as_ref()
                .is_some_and(|t| self.table.as_ref().is_some_and(|p| !Arc::ptr_eq(p, t)))
            || row.header
            || row.separator
            || row.rule
            || row.group.is_some()
            || (row.marks.is_empty() && row.table.is_none())
            || self.link_ends.len() + row.marks.len() > NO_LINK as usize
            || row.marks.iter().any(|m| {
                link_bytes += m.link.as_ref().map_or(0, |target| target.len());
                link_bytes > u16::MAX as usize
                    || m.media.is_some()
                    || m.outer.start < base
                    || m.outer.end.saturating_sub(base) > u16::MAX as usize
                    || m.inner.start < m.outer.start
                    || m.inner.end > m.outer.end
                    || m.inner.start > m.inner.end
            })
        {
            return;
        }
        // Top-level paragraphs close in source order. Leave unusual cases expanded.
        if self.marks.last().is_some_and(|m| m.line >= line) {
            return;
        }
        let row = self.blocks.remove(&line).unwrap();
        if self.table.is_none() {
            self.table = row.table;
        }
        self.paragraphs |= 1 << line;
        let relative = |r: Range<usize>| (r.start - base) as u16..(r.end - base) as u16;
        self.marks.extend(row.marks.into_iter().map(|m| InlineMark {
            outer: relative(m.outer),
            inner: relative(m.inner),
            line,
            ink: m.ink,
            link: m.link.map_or(NO_LINK, |target| {
                let slot = self.link_ends.len() as u16;
                self.links.push_str(&target);
                self.link_ends.push(self.links.len() as u16);
                slot
            }),
        }));
    }

    fn table_at(&self, n: usize) -> Option<&Arc<Table>> {
        self.table.as_ref().filter(|t| t.lines.contains(&n))
    }

    fn project(&self, n: usize, base: usize, shift: isize) -> Option<Row> {
        let line = (n % PAGE) as u8;
        if self.paragraphs & (1 << line) == 0 {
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
                link: (m.link != NO_LINK).then(|| {
                    let slot = m.link as usize;
                    let start = if slot == 0 {
                        0
                    } else {
                        self.link_ends[slot - 1]
                    };
                    Arc::from(&self.links[start as usize..self.link_ends[slot] as usize])
                }),
                media: None,
            })
            .collect();
        Some(Row {
            marks,
            table: self.table_at(n).cloned(),
            ..Row::default()
        })
    }
}

#[derive(Default, Clone)]
pub struct Rows(BTreeMap<usize, PageGroup>);

pub struct MarkdownUpdate {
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
                let rows = Arc::make_mut(&mut page.rows);
                if rows.blocks.is_empty() {
                    rows.blocks = BTreeMap::new();
                }
                rows.marks.shrink_to_fit();
                rows.links.shrink_to_fit();
                rows.link_ends.shrink_to_fit();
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
    // Only simple inline links are independent of definitions elsewhere. Check the
    // parser's actual spans, so references, footnotes and unmatched brackets fail closed.
    pub(super) fn local_links(&self, line: usize, raw: &str, start: usize) -> bool {
        let mut brackets = raw.match_indices(['[', ']']).peekable();
        if brackets.peek().is_none() {
            return true;
        }
        let Some(row) = self.block(&line) else {
            return false;
        };
        for link in row.marks.iter().filter(|m| m.link.is_some()) {
            let Some((open, "[")) = brackets.next() else {
                return false;
            };
            let Some((close, "]")) = brackets.next() else {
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
    pub fn len(&self) -> usize {
        self.pages()
            .map(|p| p.rows.blocks.len() + p.rows.paragraphs.count_ones() as usize)
            .sum()
    }
    pub fn is_empty(&self) -> bool {
        self.pages()
            .all(|p| p.rows.blocks.is_empty() && p.rows.paragraphs == 0)
    }
    pub(super) fn storage_bytes(&self) -> usize {
        self.0.len() * size_of::<PageGroup>()
            + self
                .pages()
                .map(|p| {
                    size_of::<Page>()
                        + size_of::<PageRows>()
                        + p.rows.blocks.len() * (size_of::<Row>() + 4 * size_of::<Mark>())
                        + p.rows.marks.capacity() * size_of::<InlineMark>()
                        + p.rows.links.capacity()
                        + p.rows.link_ends.capacity() * size_of::<u16>()
                })
                .sum::<usize>()
    }
    pub(super) fn finish_paragraph(&mut self, line: usize, base: usize) {
        let page = self.building_page(line);
        let at = (line % PAGE) as u8;
        page.isolated |= 1 << at;
        Arc::make_mut(&mut page.rows).pack(at, base);
    }
    pub(super) fn finish_table_row(&mut self, line: usize, base: usize) {
        if self.block(&line).is_some_and(|r| r.table.is_some()) {
            let page = self.building_page(line);
            Arc::make_mut(&mut page.rows).pack((line % PAGE) as u8, base);
        }
    }
    pub(super) fn mark_isolated(&mut self, line: usize) {
        self.building_page(line).isolated |= 1 << (line % PAGE);
    }
    pub(super) fn row_mut(&mut self, line: usize) -> &mut Row {
        let page = self.building_page(line);
        Arc::make_mut(&mut page.rows)
            .blocks
            .entry((line % PAGE) as u8)
            .or_default()
    }
    pub(super) fn block(&self, line: &usize) -> Option<&Row> {
        self.page(*line)?.0.rows.blocks.get(&((line % PAGE) as u8))
    }
    pub fn heading(&self, line: usize) -> u8 {
        self.block(&line).map_or(0, |row| row.heading)
    }
    pub(super) fn group_start(&self, line: usize) -> usize {
        let (page, shift) = self.page(line).expect("fenced code page");
        let row = &page.rows.blocks[&((line % PAGE) as u8)];
        row.group
            .as_ref()
            .expect("fenced code group")
            .start
            .saturating_add_signed(shift)
    }
    pub(super) fn projected(&self, line: usize, base: usize, delta: isize) -> Option<Row> {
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
        let rows = Arc::make_mut(&mut page.rows);
        // Keep the edited row expanded until the next full parse.
        rows.paragraphs &= !(1 << at);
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

    pub fn update_markdown(
        &self,
        text: &Rope,
        pending: &Pending,
        cancelled: impl Fn() -> bool,
    ) -> MarkdownUpdate {
        self.reparse_line(text, pending, &cancelled)
            .unwrap_or_else(|| MarkdownUpdate {
                document: if cancelled() {
                    Self::default()
                } else {
                    Self::markdown(text, cancelled)
                },
                projection_unchanged: false,
            })
    }

    fn reparse_line(
        &self,
        text: &Rope,
        pending: &Pending,
        cancelled: &impl Fn() -> bool,
    ) -> Option<MarkdownUpdate> {
        let (prefix, suffix) = pending.unchanged?;
        let n = pending.single_line()?;
        let (page, _) = self.rows.page(n)?;
        if cancelled() || page.isolated & (1 << (n % PAGE)) == 0 {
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
        let table = self
            .rows
            .block(&n)
            .and_then(|r| r.table.as_ref())
            .or_else(|| page.rows.table_at(n));
        let (sample, local) = if let Some(table) = table {
            // Sampled cells determine the column widths; refresh the table identity
            // for these edits so the viewport compares the new measurements.
            if n < table.lines.start + 12
                || !raw.starts_with('|')
                || !raw.ends_with('|')
                || raw.contains(['[', ']'])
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
        } else {
            if !paragraph_start(&raw) || raw.contains('|') {
                return None;
            }
            (Rope::from_str(&raw), 0)
        };
        let parsed = Self::markdown(&sample, cancelled);
        let mask = parsed.rows.page(local)?.0.isolated;
        if mask & (1 << local) == 0 {
            return None;
        }
        let mut replacement = parsed.rows.projected(
            local,
            range.start,
            range.start as isize - sample.line_to_byte(local) as isize,
        );
        if let Some(table) = table {
            let row = replacement.as_mut()?;
            let new = row.table.as_ref()?;
            if new.align != table.align || new.lines != (0..3) {
                return None;
            }
            row.table = Some(table.clone());
        }
        // Other rows only move by the byte delta, already applied by Pending::map.
        let projection_unchanged = self.pending_row(text, n, pending) == replacement;
        let delta = pending.edits.iter().map(|e| e.2).sum();
        let mut rows = self.rows.clone();
        rows.replace(n, replacement, delta);
        Some(MarkdownUpdate {
            document: Self {
                rows,
                colors: Vec::new(),
                fences: self.fences.clone(),
                outline: self.outline.clone(),
                folds: self.folds.clone(),
                diagrams: self.diagrams.clone(),
                syntax: None,
                data: None,
                json: None,
            },
            projection_unchanged,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_destinations_survive_page_edits_and_overflow() {
        let mut rows = Rows::default();
        let large = "a".repeat(u16::MAX as usize - "目标".len());
        let targets = [large.as_str(), "", "目标", "overflow"];
        for (n, target) in targets.iter().enumerate() {
            let mut m = mark(0..5, 1..2, Ink::Link);
            m.link = Some(Arc::from(*target));
            rows.row_mut(n).marks.push(m);
            rows.finish_paragraph(n, 0);
        }
        let old = rows.clone();
        rows.replace(0, None, 2);
        for (n, target) in targets.iter().enumerate() {
            let source = if n == 0 { &old } else { &rows };
            let row = source.projected(n, 0, 0).unwrap();
            assert_eq!(row.marks[0].link.as_deref(), Some(*target));
        }
    }

    #[test]
    fn packed_paragraphs_preserve_ranges_and_fallbacks() {
        let mut rows = Rows::default();
        let mut link = mark(32..49, 33..39, Ink::Link);
        link.link = Some("目标.md".into());
        let mut image = mark(80..96, 80..80, Ink::Link);
        image.media = Some(Media::Image("图.png".into()));
        let long = mark(100..65636, 102..65634, Ink::Strong);
        for (line, marks) in [
            (PAGE - 1, vec![mark(11..19, 13..17, Ink::Strong)]),
            (PAGE, vec![link, mark(52..58, 53..57, Ink::Code)]),
            (PAGE + 2, vec![image]),
            (PAGE + 4, vec![long]),
        ] {
            rows.row_mut(line).marks = marks;
            let mut original = rows.block(&line).unwrap().clone();
            rows.finish_paragraph(line, 10);
            assert_eq!(rows.block(&line).is_some(), line > PAGE);
            original.shift(3);
            assert_eq!(rows.projected(line, 13, 3), Some(original));
        }
        let snapshot = rows.clone();
        rows.replace(PAGE - 1, None, 3);
        rows.replace(PAGE + 2, None, -16);
        assert_eq!(rows.projected(PAGE, 13, 0), snapshot.projected(PAGE, 13, 3));
        assert_eq!(
            rows.projected(PAGE + 4, 0, 0),
            snapshot.projected(PAGE + 4, 0, -13)
        );
    }

    #[test]
    fn link_edits_and_relocated_rows_match_full_parse() {
        let initial = "[链接](a) 段落\n\n**中文** [next](b) $x$\n\n| A | B |\n|---|---|\n| [C](c) | D |\n\n[ref]: destination\n";
        let text = Rope::from_str(initial);
        let doc = Document::markdown(&text, || false);
        for (first, unchanged) in [
            ("[链接](a) 段落新", true),
            ("[链接](b) **段落**", false),
            ("[链接][ref]", false),
            ("[ref]: changed", false),
        ] {
            let next = Rope::from_str(&format!(
                "{first}{}",
                &initial[initial.find('\n').unwrap()..]
            ));
            let start = if unchanged {
                line_range(&text, 0).end
            } else {
                0
            };
            let mut pending = Pending::default();
            pending.record(
                &next,
                text.len_lines(),
                &[Change {
                    range: start..line_range(&text, 0).end,
                    inserted: first.len() - start,
                }],
            );
            let update = doc.update_markdown(&next, &pending, || false);
            assert_eq!(update.projection_unchanged, unchanged, "{first}");
            let full = Document::markdown(&next, || false);
            assert_eq!(
                update.document.rows.projected(0, 0, 0),
                full.rows.projected(0, 0, 0)
            );
            for n in [2, 4, 6] {
                let mut row = doc.line(&text, n, Mode::Live, None, 0);
                row.relocate(next.line_to_byte(n));
                assert_eq!(row, full.line(&next, n, Mode::Live, None, 0));
            }
        }
    }

    #[test]
    fn bold_initial_paragraphs_reparse_locally_until_structure_changes() {
        let prefix = "普通段落。\r\n\r\n".repeat(PAGE / 2);
        let suffix = "\r\n\r\n## 其后\r\n\r\n[链接](note.md)\r\n";
        let original = "**示例：还要确认？**这句话继续。";
        let input = Rope::from_str(&format!("{prefix}{original}{suffix}"));
        let doc = Document::markdown(&input, || false);
        for (new, eligible) in [
            ("**示例：还要重新确认？**这句话继续。", true),
            ("**示例：还要确认**？这句话继续。", true),
            ("**示例：还要确认？** 这句话继续。", true),
            ("**不完整", true),
            ("***", false),
            ("**注释**\n下一行", false),
            ("**说明** [id][ref]", false),
            ("# 标题", false),
        ] {
            let text = Rope::from_str(&format!("{prefix}{new}{suffix}"));
            let mut p = Pending::default();
            p.record(
                &text,
                input.len_lines(),
                &[Change {
                    range: prefix.len()..prefix.len() + original.len(),
                    inserted: new.len(),
                }],
            );
            let local = doc.reparse_line(&text, &p, &|| false);
            assert_eq!(local.is_some(), eligible, "{new}");
            let update = local
                .unwrap_or_else(|| doc.update_markdown(&text, &p, || false))
                .document;
            let full = Document::markdown(&text, || false);
            for line in PAGE - 1..text.len_lines() {
                for mode in [Mode::Source, Mode::Reading, Mode::Live] {
                    assert_eq!(
                        update.line(&text, line, mode, None, 0),
                        full.line(&text, line, mode, None, 0),
                        "{new}"
                    );
                }
            }
            assert_eq!(update.outline, full.outline);
        }
    }

    #[test]
    fn table_rows_share_geometry_without_losing_source_ranges() {
        let row = "| 中文 | **value** | `code` |\r\n";
        let header = "| 城市 | B | C |\r\n| --- | --- | --- |\r\n";
        let mut text = Rope::from_str(&format!(
            "{header}{}\r\n{header}{}\r\n末段 [link](file.md)\r\n",
            row.repeat(PAGE + 8),
            row.repeat(16)
        ));
        let mut doc = Document::markdown(&text, || false);
        assert!(doc.rows.block(&0).unwrap().header);
        assert!(doc.rows.block(&1).unwrap().separator);
        assert!(doc.rows.block(&20).is_none());
        let original = doc.line(&text, 20, Mode::Reading, None, 0);
        assert_eq!(original.cells.len(), 3);
        let shared = original.row.table.unwrap();
        for line in [20, PAGE - 1, PAGE, PAGE + 5] {
            let old_lines = text.len_lines();
            let at = text.line_to_byte(line) + 2;
            text.insert(text.byte_to_char(at), "新");
            let mut pending = Pending::default();
            pending.record(
                &text,
                old_lines,
                &[Change {
                    range: at..at,
                    inserted: 3,
                }],
            );
            let edited = doc.reparse_line(&text, &pending, &|| false).unwrap();
            doc = edited.document;
            let visible = doc.line(&text, line, Mode::Reading, None, 0);
            assert!(Arc::ptr_eq(visible.row.table.as_ref().unwrap(), &shared));
            let full = Document::markdown(&text, || false);
            for n in 0..text.len_lines() {
                for mode in [Mode::Source, Mode::Reading, Mode::Live] {
                    assert_eq!(
                        doc.line(&text, n, mode, Some(at), 0),
                        full.line(&text, n, mode, Some(at), 0),
                        "{n}"
                    );
                }
            }
        }
    }

    #[test]
    fn edits_match_full_parse_across_pages() {
        let sample = "# 示例\n\nHello **中文** [链接](目标.md)\n\n| A | B |\n|---|---|\n| *abc* | 2 |\n\n```rust\nfn main() {}\n```\n\n";
        let mut text = Rope::from_str(&sample.repeat(25));
        text.append(Rope::from_str(
            &"\n".repeat(PAGE * GROUP_PAGES + 1 - text.len_lines()),
        ));
        text.append(Rope::from_str(&sample.repeat(14)));
        let mut doc = Document::markdown(&text, || false);
        for (line, column, input, fast) in [
            (2, 9, "文", true),
            (PAGE * GROUP_PAGES + 2, 3, "字", true),
            (134, 3, "Z", true),
            (6, 4, "字", false),
            (2, 2, "[", false),
            (8, 0, "`", false),
            (14, 2, "\n", false),
        ] {
            let at = text.line_to_byte(line) + column;
            let lines = text.len_lines();
            text.insert(text.byte_to_char(at), input);
            let mut p = Pending::default();
            p.record(
                &text,
                lines,
                &[Change {
                    range: at..at,
                    inserted: input.len(),
                }],
            );
            let local = doc.reparse_line(&text, &p, &|| false);
            assert_eq!(local.is_some(), fast, "{line}");
            let update = local.unwrap_or_else(|| doc.update_markdown(&text, &p, || false));
            assert_eq!(update.projection_unchanged, fast);
            if fast {
                assert!(Arc::ptr_eq(&doc.fences, &update.document.fences));
            }
            doc = update.document;
            let full = Document::markdown(&text, || false);
            assert_eq!(doc.folds, full.folds);
            assert_eq!(doc.outline, full.outline);
            assert_eq!(doc.fences, full.fences);
            for n in 0..text.len_lines() {
                if doc.rows.block(&n).is_some_and(|r| r.code) {
                    for mode in [Mode::Source, Mode::Reading] {
                        assert_eq!(
                            doc.line(&text, n, mode, None, 0),
                            full.line(&text, n, mode, None, 0)
                        );
                    }
                }
                assert_eq!(
                    doc.rows.projected(n, text.line_to_byte(n), 0),
                    full.rows.projected(n, text.line_to_byte(n), 0),
                    "row {n}"
                );
            }
        }
        let mut text = Rope::from_str(&format!(
            "| a | b |\n|---|---|\n{}",
            "| 中 | **b** |\n".repeat(200)
        ));
        let doc = Document::markdown(&text, || false);
        let at = text.line_to_byte(125) + 2;
        text.insert(text.byte_to_char(at), "字");
        let mut pending = Pending::default();
        pending.record(
            &text,
            text.len_lines(),
            &[Change {
                range: at..at,
                inserted: 3,
            }],
        );
        let next = doc
            .reparse_line(&text, &pending, &|| false)
            .unwrap()
            .document;
        let full = Document::markdown(&text, || false);
        for n in 0..text.len_lines() {
            let base = text.line_to_byte(n);
            assert_eq!(
                next.rows.projected(n, base, 0),
                full.rows.projected(n, base, 0)
            );
        }
    }
}
