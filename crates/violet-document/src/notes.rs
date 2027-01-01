//! Source locations for note navigation. Use the same CommonMark extensions
//! as the live projection so fenced code and escaped examples stay inert.
use super::{Event, Tag, events};
use std::ops::Range;
use violet_markdown::LinkType;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub range: Range<usize>,
    pub wiki: bool,
    pub inline: bool,
}

pub fn links(text: &str) -> impl Iterator<Item = Link> + '_ {
    events(text).filter_map(move |(event, range)| as_link(&text[range.clone()], &event, range))
}
fn as_link(raw: &str, event: &Event<'_>, range: Range<usize>) -> Option<Link> {
    let Event::Start(Tag::Link {
        link_type,
        dest_url,
        ..
    }) = event
    else {
        return None;
    };
    let wiki = matches!(link_type, LinkType::WikiLink { .. });
    let inline = *link_type == LinkType::Inline;
    if !wiki && !inline {
        return None;
    }
    let target = dest_url.to_string();
    if target.contains("://")
        || target.starts_with("mailto:")
        || target.starts_with("data:")
        || target.starts_with("tel:")
    {
        return None;
    }
    let dest = if wiki { 2 } else { raw.rfind("](")? + 2 };
    let exact = raw[dest..]
        .find(&target)
        .map(|offset| range.start + dest + offset);
    let position = exact.map_or(range.clone(), |p| p..p + target.len());
    Some(Link {
        target,
        range: position,
        wiki,
        inline: exact.is_some(),
    })
}

#[derive(Default, Debug)]
pub struct SemanticIndex {
    pub links: Vec<Link>,
    pub headings: Vec<(Range<usize>, String, String)>,
    pub references: Vec<Range<usize>>,
    pub footnotes: Vec<Range<usize>>,
    pub tables: Vec<Range<usize>>,
    pub tasks: Vec<Range<usize>>,
    pub fences: Vec<Range<usize>>,
}
impl SemanticIndex {
    pub fn build(input: &str, stop: &impl Fn() -> bool) -> Option<Self> {
        Self::collect(
            events(input),
            |r| std::borrow::Cow::Borrowed(&input[r]),
            stop,
        )
    }
    pub fn from_rope(rope: &violet_core::Rope, stop: &impl Fn() -> bool) -> Option<Self> {
        let source = super::Input::new(rope);
        Self::collect(source.events(stop), |r| source.slice(r), stop)
    }
    fn collect<'s>(
        stream: impl Iterator<Item = violet_markdown::Spanned<'s>>,
        slice: impl Fn(Range<usize>) -> std::borrow::Cow<'s, str>,
        stop: &impl Fn() -> bool,
    ) -> Option<Self> {
        let mut index = Self::default();
        let mut title = None;
        for (i, (event, r)) in stream.enumerate() {
            if i % 256 == 0 && stop() {
                return None;
            }
            match &event {
                Event::Start(Tag::Link { link_type, .. }) => {
                    if let Some(link) = as_link(&slice(r.clone()), &event, r.clone()) {
                        index.links.push(link);
                    }
                    if matches!(
                        link_type,
                        LinkType::Reference | LinkType::Shortcut | LinkType::Collapsed
                    ) {
                        index.references.push(r)
                    }
                }
                Event::Start(Tag::Heading { .. }) => title = Some((r, String::new())),
                Event::Text(v) | Event::Code(v) | Event::InlineMath(v) => {
                    if let Some((_, t)) = &mut title {
                        t.push_str(v)
                    }
                }
                Event::End(super::TagEnd::Heading(_)) => {
                    if let Some((r, s)) = title.take() {
                        let slug = anchor(&s);
                        index.headings.push((r, s, slug))
                    }
                }
                Event::Start(Tag::Table(_)) => index.tables.push(r),
                Event::Start(Tag::CodeBlock(_)) => index.fences.push(r),
                Event::Start(Tag::FootnoteDefinition(_)) | Event::FootnoteReference(_) => {
                    index.footnotes.push(r)
                }
                Event::TaskListMarker(_) => index.tasks.push(r),
                _ => {}
            }
        }
        (!stop()).then_some(index)
    }
    pub fn heading(&self, name: &str) -> Option<Range<usize>> {
        let slug = anchor(name);
        self.headings
            .iter()
            .find(|(_, s, k)| s == name || (!slug.is_empty() && *k == slug))
            .map(|x| x.0.clone())
    }
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.links.capacity() * size_of::<Link>()
            + self
                .links
                .iter()
                .map(|l| l.target.capacity())
                .sum::<usize>()
            + self.headings.capacity() * size_of::<(Range<usize>, String, String)>()
            + self
                .headings
                .iter()
                .map(|(_, a, b)| a.capacity() + b.capacity())
                .sum::<usize>()
            + [
                &self.references,
                &self.footnotes,
                &self.tables,
                &self.tasks,
                &self.fences,
            ]
            .iter()
            .map(|v| v.capacity() * size_of::<Range<usize>>())
            .sum::<usize>()
    }
}
fn anchor(s: &str) -> String {
    s.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}
pub fn heading(text: &str, wanted: &str) -> Option<Range<usize>> {
    let slug = anchor(wanted);
    let mut title = None;
    for (event, range) in events(text) {
        match event {
            Event::Start(Tag::Heading { .. }) => title = Some((range, String::new())),
            Event::Text(s) | Event::Code(s) | Event::InlineMath(s) => {
                if let Some((_, v)) = &mut title {
                    v.push_str(&s)
                }
            }
            Event::End(super::TagEnd::Heading(_)) => {
                if let Some((range, s)) = title.take()
                    && (wanted == s || (!slug.is_empty() && anchor(&s) == slug))
                {
                    return Some(range);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Mode, Rope};

    #[test]
    fn links_keep_aliases_anchors_and_utf8_source_ranges() {
        let input = "阅读 [[笔记#坐标|示例]] 或 [[Paper]]，[说明](note%20a.md#intro)。\n\n`[[ignore]]`\n\n```\n[[skip]]\n```\n\n## **标题** A\n";
        let items: Vec<_> = links(input).collect();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].target, "笔记#坐标");
        assert_eq!(&input[items[0].range.clone()], "笔记#坐标");
        assert_eq!(&input[items[2].range.clone()], "note%20a.md#intro");
        assert!(heading(input, "标题-a").is_some());
        let rope = Rope::from_str(input);
        let doc = Document::markdown(&rope, || false);
        let line = doc.line(&rope, 0, Mode::Reading, None, 0);
        assert_eq!(line.text, "阅读 示例 或 Paper，说明。");
        assert_eq!(line.row.marks[0].link.as_deref(), Some("\0wiki笔记#坐标"));
        assert_eq!(
            doc.line(&rope, 0, Mode::Source, None, 0).text,
            input.lines().next().unwrap()
        );
    }
}
