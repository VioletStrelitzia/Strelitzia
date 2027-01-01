//! One block is classified at a time. An indented line can continue a
//! paragraph but cannot interrupt it. Only containers strip relative columns.
use super::*;
use source::spaces;

pub(crate) fn heading(s: &str) -> Option<u8> {
    if !s.starts_with('#') {
        return None;
    }
    let n = s
        .as_bytes()
        .iter()
        .take(7)
        .take_while(|&&c| c == b'#')
        .count();
    (n <= 6 && (s.len() == n || s[n..].starts_with(spaces))).then_some(n as u8)
}
pub(crate) fn rule(s: &str) -> bool {
    let Some(&c @ (b'_' | b'*' | b'-')) = s.as_bytes().first() else {
        return false;
    };
    let mut n = 0;
    for b in s.bytes() {
        if b == c {
            n += 1
        } else if !matches!(b, b' ' | b'\t') {
            return false;
        }
    }
    n >= 3
}
pub(crate) fn underline(s: &str) -> Option<u8> {
    let &c @ (b'=' | b'-') = s.as_bytes().first()? else {
        return None;
    };
    s.trim_end_matches(spaces)
        .bytes()
        .all(|b| b == c)
        .then_some(if c == b'=' { 1 } else { 2 })
}
pub(crate) fn fence(s: &str) -> Option<(u8, usize)> {
    let &c @ (b'~' | b'`') = s.as_bytes().first()? else {
        return None;
    };
    let count = s.bytes().take_while(|b| *b == c).count();
    (count >= 3 && (c == b'~' || !s[count..].contains('`'))).then_some((c, count))
}
pub(crate) fn closes(s: &str, (ch, n): (u8, usize)) -> bool {
    let count = s.bytes().take_while(|b| *b == ch).count();
    count >= n && s[count..].trim_matches(spaces).is_empty()
}
pub(crate) fn breaks(s: &str, new_item: bool) -> bool {
    match s.as_bytes().first().copied() {
        None | Some(b'>') => true,
        Some(b'#') => heading(s).is_some(),
        Some(b'`' | b'~') => fence(s).is_some(),
        Some(b'<') => html::block(s, true).is_some(),
        Some(b'_') => rule(s),
        Some(b'*' | b'-' | b'+' | b'0'..=b'9') => {
            rule(s)
                || containers::marker(s).is_some_and(|m| {
                    new_item
                        || (m.number.unwrap_or(1) == 1
                            && !s[m.width..].trim_matches(spaces).is_empty())
                })
        }
        Some(b'[') => links::footnote(s).is_some(),
        _ => false,
    }
}
impl<'a> Parser<'a, '_> {
    pub(super) fn flow(&mut self, mut rows: Rows, mut scope: Scope) {
        while let Some(head) = rows.first() {
            if !head.blank(&self.source) {
                break;
            }
            scope.after_def = false;
            rows.range.start += 1;
            if self.check(rows.range.start) {
                return;
            }
        }
        if rows.is_empty() {
            return;
        }
        let raw_start = rows[0].a as usize;
        let raw = rows[0].raw(&self.source);
        let (head, spaces) = rows[0].trim(raw.as_bytes());
        let start = head.a as usize;
        let s = &raw[(head.a - rows[0].a) as usize..];
        if scope.task.is_some()
            || scope.depth >= 128
            || (scope.after_def
                && !rows[0].is_lazy()
                && (spaces >= 4 || (!s.starts_with('[') && !breaks(s, false))))
        {
            self.paragraph(rows, head, scope);
            return;
        }
        if spaces >= 4 {
            self.indented(rows, scope);
            return;
        }
        if let Some(mark) = fence(s) {
            let mut count = 1;
            let mut info = Cow::Borrowed(&s[mark.1..]);
            while count < rows.len() && rows[count - 1].carriage(&self.source) {
                let more = rows[count].raw(&self.source);
                info.to_mut().push('\r');
                info.to_mut().push_str(&more);
                count += 1;
            }
            if mark.0 != b'`' || !info.contains('`') {
                self.fenced(
                    rows,
                    scope,
                    spaces,
                    mark,
                    start,
                    info.trim_matches(source::spaces)
                        .split('\r')
                        .map(unicode::decoded)
                        .collect::<String>(),
                    count,
                );
                return;
            }
        }
        if let Some(level) = heading(s) {
            let rest = s[level as usize..].trim_end_matches(' ');
            let mut end = rest.trim_end_matches('#');
            if !end.ends_with(' ') {
                end = rest
            }
            end = end.trim_end_matches(' ');
            let body = end.trim_start_matches(source::spaces);
            self.resume(rows, 1, scope);
            let z = start + level as usize + end.len();
            self.emit(Event::Start(Tag::Heading { level }), head.range());
            let span = z - body.len()..z;
            if span.len() >= inline::WIDE {
                self.tasks
                    .push(Action::End(TagEnd::Heading(level), head.range()));
                self.single_text(raw, span, raw_start);
            } else {
                self.single_text(raw, span, raw_start);
                self.emit(Event::End(TagEnd::Heading(level)), head.range());
            }
            return;
        }
        if rule(s) {
            self.resume(rows, 1, scope);
            self.emit(Event::Rule, head.range());
            return;
        }
        if s.starts_with('>') {
            self.quote(rows, scope, start);
            return;
        }
        if let Some(mark) = containers::marker(s) {
            self.list(rows, scope, start, mark);
            return;
        }
        if s.starts_with('<')
            && let Some(until) = html::block(s, false)
        {
            self.html(rows, scope, head, spaces, until);
            return;
        }
        if s.starts_with('[') {
            if let Some((name, prefix)) = links::footnote(s) {
                self.note(rows, scope, head, name, prefix);
                return;
            }
            if let Some(n) = self.definition(&rows, head) {
                if rows.len() > n {
                    rows.range.start += n;
                    scope.after_def = true;
                    self.tasks.push(Action::Blocks(rows, scope))
                }
                return;
            }
        }
        if rows.get(1).is_none_or(|l| l.a == l.z) {
            self.resume(rows, 1, scope);
            self.single_paragraph(head, raw, raw_start, scope);
            return;
        }
        if let Some(align) = grid::alignment(&self.source, rows[1], s) {
            self.table(rows, scope, head, align);
            return;
        }
        self.paragraph(rows, head, scope)
    }
    // Called only after excluding block syntax and continuations. Retain
    // the already read line across classification and tokenization.
    pub(super) fn single_paragraph(
        &mut self,
        line: Line,
        raw: Cow<'a, str>,
        base: usize,
        scope: Scope,
    ) {
        if self.collect {
            return;
        }
        if !scope.tight {
            self.emit(Event::Start(Tag::Paragraph), line.range());
        }
        if let Some((done, a)) = scope.task {
            self.emit(Event::TaskListMarker(done), a..a + 3)
        }
        let end = base + raw.trim_end_matches(spaces).len();
        let span = line.a as usize..end;
        if span.len() >= inline::WIDE {
            if !scope.tight {
                self.tasks
                    .push(Action::End(TagEnd::Paragraph, line.range()));
            }
            self.single_text(raw, span, base);
            return;
        }
        self.single_text(raw, span, base);
        if !scope.tight {
            self.emit(Event::End(TagEnd::Paragraph), line.range());
        }
    }
    fn paragraph(&mut self, rows: Rows, first: Line, scope: Scope) {
        let mut n = 1;
        let mut heading = None;
        while n < rows.len() {
            if self.check(n) {
                return;
            }
            let raw = rows[n].raw(&self.source);
            let (line, indent) = rows[n].trim(raw.as_bytes());
            let text = &raw[(line.a - rows[n].a) as usize..];
            if text.is_empty() {
                break;
            }
            if indent < 4 {
                if !line.is_lazy()
                    && let Some(level) = underline(text)
                {
                    heading = Some(level);
                    break;
                }
                if breaks(text, false) {
                    break;
                }
                if text.starts_with('|')
                    && n + 1 < rows.len()
                    && grid::alignment(&self.source, rows[n + 1], text).is_some()
                {
                    break;
                }
            }
            n += 1;
        }
        let count = n + usize::from(heading.is_some());
        if !self.collect {
            let r = first.a as usize..rows[count - 1].after as usize;
            let tag = if let Some(level) = heading {
                Some(Tag::Heading { level })
            } else if !scope.tight {
                Some(Tag::Paragraph)
            } else {
                None
            };
            if let Some(t) = tag.as_ref() {
                self.emit(Event::Start(t.clone()), r.clone())
            }
            if let Some((done, a)) = scope.task {
                self.emit(Event::TaskListMarker(done), a..a + 3)
            }
            if n >= 16 || r.len() >= inline::WIDE {
                let lines = rows.sub(0..n);
                self.resume(rows, count, scope);
                if let Some(t) = tag {
                    self.tasks.push(Action::End(t.end(), r));
                }
                if self.plain_lines(&lines) {
                    self.prose(lines);
                } else if !self.cancelled {
                    self.rich_lines(&lines);
                }
                return;
            }
            if n == 1 {
                self.inlines(&[first], false)
            } else {
                self.inlines(&rows[..n], false)
            }
            if let Some(t) = tag {
                self.emit(Event::End(t.end()), r)
            }
        }
        self.resume(rows, count, scope)
    }
    fn indented(&mut self, rows: Rows, scope: Scope) {
        let mut end = 1;
        for (n, line) in rows.iter().enumerate().skip(1) {
            if self.check(n) {
                return;
            }
            if rows[n - 1].carriage(&self.source) {
                end = n + 1;
                continue;
            }
            if line.blank(&self.source) {
                continue;
            }
            if line.content(&self.source).1 < 4 {
                break;
            }
            end = n + 1
        }
        let start = rows[0].dedent(&self.source, 4).a as usize;
        let body = rows.sub(0..end);
        self.resume(rows, end, scope);
        self.open(
            Tag::CodeBlock(CodeBlockKind::Indented),
            start..body.last().unwrap().after as usize,
        );
        if !self.collect {
            self.tasks.push(Action::Literal(body, 4, false))
        }
    }
    fn fenced(
        &mut self,
        rows: Rows,
        scope: Scope,
        spaces: usize,
        mark: (u8, usize),
        start: usize,
        info: String,
        first: usize,
    ) {
        let mut n = first;
        let mut end = rows.last().unwrap().after;
        while n < rows.len() {
            if self.check(n) {
                return;
            }
            let raw = rows[n].raw(&self.source);
            let (first, pad) = rows[n].trim(raw.as_bytes());
            if !rows[n - 1].carriage(&self.source)
                && pad <= 3
                && closes(&raw[(first.a - rows[n].a) as usize..], mark)
            {
                end = first.z;
                break;
            }
            n += 1;
        }
        let mut last = n;
        if n == rows.len() && last > first {
            let line = rows[last - 1];
            if line.after == line.z
                && line.z - line.a <= 3
                && line.raw(&self.source).bytes().all(|v| v == b' ')
            {
                last -= 1
            }
        }
        let body = rows.sub(first..last);
        self.resume(rows, n + 1, scope);
        self.open(
            Tag::CodeBlock(CodeBlockKind::Fenced(info.into())),
            start..end as usize,
        );
        if !self.collect && last > first {
            self.tasks.push(Action::Literal(body, spaces, false))
        }
    }
    fn html(&mut self, rows: Rows, scope: Scope, head: Line, spaces: usize, until: html::End) {
        let mut n = 0;
        for row in rows.iter() {
            if self.check(n) {
                return;
            }
            if matches!(until, html::End::Blank)
                && row.blank(&self.source)
                && (n == 0 || !rows[n - 1].carriage(&self.source))
            {
                break;
            }
            n += 1;
            if until.finished(&row.raw(&self.source)) {
                break;
            }
        }
        let body = rows.sub(0..n);
        self.resume(rows, n, scope);
        let a = head.a as usize;
        self.open(Tag::HtmlBlock, a..body.last().unwrap().after as usize);
        if !self.collect {
            if spaces > 0 {
                self.emit(Event::Text(" ".repeat(spaces).into()), a..a)
            }
            self.tasks.push(Action::Literal(body, spaces, true));
        }
    }
    pub(super) fn literal(&mut self, mut rows: Rows, indent: usize, html: bool) {
        let mut line = rows[0].dedent(&self.source, indent);
        rows.range.start += 1;
        while !rows.is_empty() && line.carriage(&self.source) {
            if rows[0].z == rows[0].after && rows[0].z - line.z == 2 && rows[0].a == line.after {
                line.after = rows[0].after;
                rows.range.start += 1;
                break;
            }
            line.z = rows[0].z;
            line.after = rows[0].after;
            rows.range.start += 1;
        }
        if !rows.is_empty() {
            self.tasks
                .push(Action::Literal(rows, if html { 0 } else { indent }, html))
        }
        let event = if html { Event::Html } else { Event::Text };
        let range = line.range();
        if line.pad != 0 {
            self.emit(
                Event::Text(" ".repeat(line.pad as usize).into()),
                range.start..range.start,
            )
        }
        if line.after == line.z + 2 {
            line.after = line.z;
            if line.z > line.a {
                self.emit(event(line.raw(&self.source)), line.range())
            }
            self.emit(
                event(self.source.get(range.end - 1, range.end)),
                range.end - 1..range.end,
            )
        } else if !range.is_empty() {
            let text = self.source.get(range.start, range.end);
            self.emit(event(text), range)
        }
    }
}
