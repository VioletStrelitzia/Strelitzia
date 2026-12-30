//! Source locations for note navigation. Use the same CommonMark extensions
//! as the live projection so fenced code and escaped examples stay inert.
use super::{Event, Options, Parser, Tag};
use pulldown_cmark::LinkType;
use std::ops::Range;

#[derive(Debug)]
pub struct Link {
    pub target: String,
    pub range: Range<usize>,
    pub wiki: bool,
    pub inline: bool,
}

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_MATH
}

pub fn links(text: &str) -> impl Iterator<Item = Link> + '_ {
    Parser::new_ext(text, options())
        .into_offset_iter()
        .filter_map(move |(event, range)| {
            let Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) = event
            else {
                return None;
            };
            let raw = &text[range.clone()];
            let wiki = matches!(link_type, LinkType::WikiLink { .. });
            let inline = link_type == LinkType::Inline;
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
        })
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
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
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
