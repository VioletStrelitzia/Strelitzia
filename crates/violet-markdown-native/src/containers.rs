//! Container prefixes are removed from line views, never from the document.
//! Track both indentation columns (tabs) and physical offsets (links/carets).
use super::source::spaces;
use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Marker {
    pub number: Option<u64>,
    pub width: usize,
    kind: u8,
}
pub(crate) fn marker(t: &str) -> Option<Marker> {
    let b = t.as_bytes();
    let mut n = 0;
    let number = if b.first()?.is_ascii_digit() {
        n = b.iter().take(10).take_while(|v| v.is_ascii_digit()).count();
        if n > 9 || !matches!(*b.get(n)?, b'.' | b')') {
            return None;
        }
        Some(t[..n].parse().ok()?)
    } else if matches!(b[0], b'-' | b'+' | b'*') {
        None
    } else {
        return None;
    };
    let kind = b[n];
    n += 1;
    if b.len() > n && !matches!(b[n], b' ' | b'\t') {
        return None;
    }
    Some(Marker {
        number,
        width: n,
        kind,
    })
}

fn task(src: &Source<'_>, head: &mut Line) -> Option<(bool, usize)> {
    let a = head.a as usize;
    let n = (head.z - head.a) as usize;
    if n < 3
        || src.byte(a) != b'['
        || src.byte(a + 2) != b']'
        || n > 3 && !matches!(src.byte(a + 3), b' ' | b'\t')
    {
        return None;
    }
    let v @ (b'x' | b'X' | b' ' | b'\t') = src.byte(a + 1) else {
        return None;
    };
    head.advance(3);
    *head = head.content(src).0;
    Some((matches!(v, b'x' | b'X'), a))
}

struct Item {
    source: Range<usize>,
    rows: Range<usize>,
    task: Option<(bool, usize)>,
}
#[derive(Default)]
pub(super) struct Scratch {
    lines: Vec<Line>,
    items: Vec<Item>,
}
pub(super) struct Items {
    lines: Rows,
    items: std::vec::IntoIter<Item>,
    scope: Scope,
}

// Lazy paragraph continuations are not permitted after a heading, a literal
// block or a blank. Only a physical prefix can introduce a new nested block.
#[derive(Default)]
struct Tail {
    paragraph: bool,
    fence: Option<(u8, usize)>,
    inside_list: bool,
    // A table stays a table even when a row happens to contain no pipe.
    // Keep the nested quote depth, and only the possible previous header.
    table: Option<usize>,
    header: Option<(Line, usize)>,
}
impl Tail {
    fn blank(&mut self) {
        self.paragraph = false;
        self.header = None;
        self.table = None;
    }
    fn track(&mut self, src: &Source<'_>, row: Line) {
        let (start, n) = row.content(src);
        let text = start.raw(src);
        let mut t = text.as_ref();
        if let Some(delim) = self.fence {
            if n < 4 && block::closes(t, delim) {
                self.fence = None
            }
            return;
        }
        if t.is_empty() {
            self.blank();
            return;
        }
        let header = self.header.take();
        let mut depth = 0;
        while let Some(rest) = t.strip_prefix('>') {
            depth += 1;
            t = rest.trim_start_matches(spaces)
        }
        if self.table == Some(depth) && grid::body(t, n) {
            return;
        }
        self.table = None;
        if n >= 4 {
            return;
        }
        if let Some((candidate, level)) = header
            && depth == level
            && !row.is_lazy()
            && t.starts_with(['-', ':', '|'])
            && grid::check_separator(&candidate.raw(src), t).is_some()
        {
            self.table = Some(depth);
            self.paragraph = false;
            return;
        }
        if let Some(m) = marker(t)
            && !block::rule(t)
        {
            self.inside_list = true;
            t = t[m.width..].trim_start_matches(spaces);
        }
        self.fence = block::fence(t);
        self.paragraph = !(t.is_empty()
            || self.fence.is_some()
            || block::heading(t).is_some()
            || block::rule(t)
            || (self.paragraph && block::underline(t).is_some())
            || (t.starts_with('<') && html::block(t, self.paragraph).is_some()));
        if self.paragraph && grid::possible_header(t) {
            let mut candidate = start;
            candidate.advance(text.len() - t.len());
            self.header = Some((candidate, depth));
        }
    }
    fn permits(&mut self, src: &Source<'_>, row: Line, list: bool) -> bool {
        if !self.paragraph {
            return false;
        }
        let (line, n) = row.content(src);
        // A lazy continuation cannot be a table header or its separator.
        self.header = None;
        n >= 4 || !block::breaks(&line.raw(src), list)
    }
}
impl<'a> Parser<'a, '_> {
    // A single line of ordinary text cannot open a nested block. A task
    // marker already forces paragraph semantics on the first content line.
    fn simple_body(&self, row: Line, task: bool) -> Option<Line> {
        let (head, pad) = row.content(&self.source);
        if head.a == head.z {
            return None;
        }
        if !task
            && (pad >= 4
                || matches!(
                    self.source.byte(head.a as usize),
                    b'#' | b'`' | b'~' | b'*' | b'-' | b'+' | b'_' | b'>' | b'<' | b'[' | b'0'
                        ..=b'9'
                ))
        {
            return None;
        }
        Some(head)
    }
    pub(super) fn quote(&mut self, rows: Rows, scope: Scope, start: usize) {
        if rows.get(1).is_none_or(|l| l.a == l.z) {
            let mut head = rows[0].content(&self.source).0;
            head.advance(1);
            let inside = head.dedent(&self.source, 1);
            if let Some(line) = self.simple_body(inside, false)
                && line.range().len() < inline::WIDE
            {
                let span = start..head.after as usize;
                self.emit(Event::Start(Tag::BlockQuote), span.clone());
                self.single_paragraph(
                    line,
                    line.raw(&self.source),
                    line.a as usize,
                    scope.nested(),
                );
                self.emit(Event::End(TagEnd::BlockQuote), span);
                self.resume(rows, 1, scope);
                return;
            }
        }
        let mut body: Vec<Line> = Vec::new();
        let mut tail = Tail::default();
        for &row in rows.iter() {
            if self.check(body.len()) {
                return;
            }
            let (mut head, cols) = row.content(&self.source);
            if cols <= 3 && head.raw(&self.source).starts_with('>') {
                head.advance(1);
                let inside = head.dedent(&self.source, 1);
                tail.track(&self.source, inside);
                body.push(inside)
            } else if !row.blank(&self.source) && tail.permits(&self.source, row, true) {
                body.push(row.lazy())
            } else {
                break;
            }
        }
        let end = body.last().unwrap().after as usize;
        self.resume(rows, body.len(), scope);
        self.open(Tag::BlockQuote, start..end);
        self.tasks
            .push(Action::Blocks(Rows::from(body), scope.nested()))
    }
    pub(super) fn note(
        &mut self,
        rows: Rows,
        scope: Scope,
        mut first: Line,
        name: String,
        prefix: usize,
    ) {
        let a = first.a as usize;
        if self.collect {
            Arc::make_mut(&mut self.refs).add_note(&name, &mut self.scratch.key)
        }
        first.advance(prefix);
        first = first.content(&self.source).0;
        let mut body = vec![first];
        let mut tail = Tail::default();
        tail.track(&self.source, first);
        for &row in rows.iter().skip(1) {
            if self.check(body.len()) {
                return;
            }
            let (head, n) = row.content(&self.source);
            let text = head.raw(&self.source);
            if n < 4 && links::footnote(&text).is_some() {
                break;
            }
            if n >= 4 || text.is_empty() {
                let inside = row.dedent(&self.source, 4);
                tail.track(&self.source, inside);
                body.push(inside)
            } else if tail.permits(&self.source, row, false) {
                body.push(row.lazy())
            } else {
                break;
            }
        }
        let mut end = body.last().unwrap().after as usize;
        let cut = body[1..]
            .iter()
            .position(|l| links::footnote(&l.content(&self.source).0.raw(&self.source)).is_some())
            .map(|i| i + 1);
        if let Some(index) = cut {
            let later = body.split_off(index);
            end = later[0].content(&self.source).0.a as usize;
            let used = index + later.len();
            self.resume(rows, used, scope);
            self.tasks.push(Action::Blocks(Rows::from(later), scope));
        } else {
            self.resume(rows, body.len(), scope)
        }
        if links::footnote(&first.raw(&self.source)).is_some() {
            end = first.a as usize;
            self.tasks.push(Action::Blocks(Rows::from(body), scope))
        } else {
            self.open(Tag::FootnoteDefinition(name.into()), a..end);
            self.tasks
                .push(Action::Blocks(Rows::from(body), scope.nested()));
            return;
        }
        self.open(Tag::FootnoteDefinition(name.into()), a..end)
    }
    pub(super) fn list(&mut self, rows: Rows, scope: Scope, _start: usize, first: Marker) {
        let Scratch {
            lines: mut body,
            mut items,
        } = std::mem::take(&mut self.list_scratch);
        let mut loose = false;
        let mut i = 0;
        let mut separated = false;
        while i < rows.len() {
            if self.check(i) {
                return;
            }
            let start = (rows[i].a as usize).saturating_sub(rows[i].pad as usize);
            let (mut head, offset) = rows[i].content(&self.source);
            let raw = head.raw(&self.source);
            let Some(mark) = marker(&raw) else { break };
            if offset > 3 || mark.kind != first.kind || block::rule(&raw) {
                break;
            }
            if separated {
                loose = true
            }
            head.advance(mark.width);
            let (t, pad) = head.content(&self.source);
            let padding = if pad > 4 || t.a == t.z { 1 } else { pad };
            let indent = offset + mark.width + padding;
            let mut lead = head.dedent(&self.source, padding);
            let task_marker = task(&self.source, &mut lead);
            let mut tail = Tail::default();
            if task_marker.is_some() {
                tail.paragraph = !lead.blank(&self.source)
            } else {
                tail.track(&self.source, lead)
            }
            let begin = body.len();
            let empty = lead.blank(&self.source);
            body.push(lead);
            i += 1;
            separated = false;
            let mut end = lead.after;
            let mut has_content = !empty;
            while i < rows.len() {
                if self.check(i) {
                    return;
                }
                let row = rows[i];
                if row.blank(&self.source) {
                    separated = tail.fence.is_none();
                    if !has_content {
                        while i < rows.len() && rows[i].blank(&self.source) {
                            i += 1
                        }
                        if i == rows.len() {
                            end = rows[i - 1].after
                        }
                        break;
                    }
                    body.push(row.dedent(&self.source, indent));
                    tail.blank();
                } else if row.content(&self.source).1 >= indent {
                    let inside = row.dedent(&self.source, indent);
                    if separated && tail.fence.is_none() {
                        let (plain, spaces) = inside.content(&self.source);
                        if !tail.inside_list
                            || (spaces < 2 && marker(&plain.raw(&self.source)).is_none())
                        {
                            loose = true
                        }
                    }
                    has_content = true;
                    separated = false;
                    tail.track(&self.source, inside);
                    body.push(inside);
                } else if !separated && tail.permits(&self.source, row, true) {
                    body.push(row.lazy())
                } else {
                    break;
                }
                end = row.after;
                i += 1;
            }
            items.push(Item {
                source: start..end as usize,
                rows: begin..body.len(),
                task: task_marker,
            })
        }
        let mut z = rows[i - 1].after as usize;
        if let Some(&next) = rows.get(i) {
            let (line, pad) = next.content(&self.source);
            let raw = line.raw(&self.source);
            if pad <= 3 && marker(&raw).is_some() && !block::rule(&raw) {
                z = next.a as usize
            } else if pad <= 3 && !block::breaks(&raw, true) {
                z = line.a as usize;
                if raw.starts_with('[')
                    && links::footnote(&raw).is_none()
                    && let Some(skip) = self.definition(&rows[i..], line)
                    && let Some(after) = rows.get(i + skip)
                    && !after.blank(&self.source)
                {
                    z = after.content(&self.source).0.a as usize;
                } else if raw.starts_with('[') && self.definition(&rows[i..], line).is_some() {
                    z = rows[i - 1].after as usize
                }
            }
        }
        let range = items[0].source.start..z;
        self.resume(rows, i, scope);
        let inner = Scope {
            tight: !loose,
            ..scope.nested()
        };
        // Keep a short flat list in the current batch. No additional Arc or
        // continuations for its items. Limit both line count and output size.
        if body.len() <= 32
            && range.len() <= 2048
            && items.iter().all(|item| {
                let part = &body[item.rows.clone()];
                part[1..].iter().all(|l| l.a == l.z)
                    && self.simple_body(part[0], item.task.is_some()).is_some()
            })
        {
            if !self.collect {
                self.emit(Event::Start(Tag::List(first.number)), range.clone());
                for item in items.drain(..) {
                    self.emit(Event::Start(Tag::Item), item.source.clone());
                    let line = body[item.rows.start].content(&self.source).0;
                    self.single_paragraph(
                        line,
                        line.raw(&self.source),
                        line.a as usize,
                        Scope {
                            task: item.task,
                            ..inner
                        },
                    );
                    self.emit(Event::End(TagEnd::Item), item.source);
                }
                self.emit(Event::End(TagEnd::List(first.number.is_some())), range);
            } else {
                items.clear();
            }
            body.clear();
            self.list_scratch = Scratch { lines: body, items };
            return;
        }
        self.open(Tag::List(first.number), range);
        self.tasks.push(Action::Items(Items {
            lines: Rows::from(body),
            items: items.into_iter(),
            scope: inner,
        }));
    }
    pub(super) fn item(&mut self, mut list: Items) {
        let Some(item) = list.items.next() else {
            return;
        };
        let mut scope = list.scope;
        scope.task = item.task;
        let body = list.lines.sub(item.rows);
        if list.items.len() > 0 {
            self.tasks.push(Action::Items(list))
        }
        self.open(Tag::Item, item.source);
        if let Some((v, a)) = scope.task
            && body[0].blank(&self.source)
        {
            self.emit(Event::TaskListMarker(v), a..a + 3);
            scope.task = None;
        }
        self.tasks.push(Action::Blocks(body, scope));
    }
}
