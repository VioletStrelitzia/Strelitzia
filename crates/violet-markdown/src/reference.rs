//! The only module allowed to depend on the upstream parser.
use super::*;
use pulldown_cmark as pd;
fn link(k: pd::LinkType) -> LinkType {
    use pd::LinkType as L;
    match k {
        L::Inline => LinkType::Inline,
        L::Autolink => LinkType::Autolink,
        L::Email => LinkType::Email,
        L::WikiLink { has_pothole } => LinkType::WikiLink { has_pothole },
        L::Shortcut | L::ShortcutUnknown => LinkType::Shortcut,
        L::Collapsed | L::CollapsedUnknown => LinkType::Collapsed,
        L::Reference | L::ReferenceUnknown => LinkType::Reference,
    }
}
fn start(t: pd::Tag<'_>) -> Tag<'_> {
    use pd::Tag as T;
    match t {
        T::Paragraph => Tag::Paragraph,
        T::Heading { level, .. } => Tag::Heading { level: level as u8 },
        T::BlockQuote(_) => Tag::BlockQuote,
        T::HtmlBlock => Tag::HtmlBlock,
        T::CodeBlock(kind) => Tag::CodeBlock(match kind {
            pd::CodeBlockKind::Indented => CodeBlockKind::Indented,
            pd::CodeBlockKind::Fenced(v) => CodeBlockKind::Fenced(v.into()),
        }),
        T::List(n) => Tag::List(n),
        T::Item => Tag::Item,
        T::FootnoteDefinition(s) => Tag::FootnoteDefinition(s.into()),
        T::Table(a) => Tag::Table(
            a.into_iter()
                .map(|v| match v {
                    pd::Alignment::None => Alignment::None,
                    pd::Alignment::Center => Alignment::Center,
                    pd::Alignment::Left => Alignment::Left,
                    pd::Alignment::Right => Alignment::Right,
                })
                .collect(),
        ),
        T::TableHead => Tag::TableHead,
        T::TableRow => Tag::TableRow,
        T::TableCell => Tag::TableCell,
        T::Emphasis => Tag::Emphasis,
        T::Strong => Tag::Strong,
        T::Strikethrough => Tag::Strikethrough,
        T::Link {
            link_type,
            dest_url,
            title,
            ..
        } => Tag::Link {
            link_type: link(link_type),
            dest_url: dest_url.into(),
            title: title.into(),
        },
        T::Image {
            link_type,
            dest_url,
            title,
            ..
        } => Tag::Image {
            link_type: link(link_type),
            dest_url: dest_url.into(),
            title: title.into(),
        },
        _ => unreachable!("disabled dialect"),
    }
}
fn end(t: pd::TagEnd) -> TagEnd {
    use pd::TagEnd as T;
    match t {
        T::Paragraph => TagEnd::Paragraph,
        T::Heading(l) => TagEnd::Heading(l as u8),
        T::BlockQuote(_) => TagEnd::BlockQuote,
        T::CodeBlock => TagEnd::CodeBlock,
        T::HtmlBlock => TagEnd::HtmlBlock,
        T::List(o) => TagEnd::List(o),
        T::Item => TagEnd::Item,
        T::FootnoteDefinition => TagEnd::FootnoteDefinition,
        T::Table => TagEnd::Table,
        T::TableHead => TagEnd::TableHead,
        T::TableRow => TagEnd::TableRow,
        T::TableCell => TagEnd::TableCell,
        T::Emphasis => TagEnd::Emphasis,
        T::Strong => TagEnd::Strong,
        T::Strikethrough => TagEnd::Strikethrough,
        T::Link => TagEnd::Link,
        T::Image => TagEnd::Image,
        _ => unreachable!("disabled dialect"),
    }
}
pub fn events(text: &str) -> impl Iterator<Item = Spanned<'_>> {
    use pd::{Event as E, Options as O};
    let opts = O::ENABLE_TABLES
        | O::ENABLE_STRIKETHROUGH
        | O::ENABLE_TASKLISTS
        | O::ENABLE_FOOTNOTES
        | O::ENABLE_WIKILINKS
        | O::ENABLE_MATH;
    pd::Parser::new_ext(text, opts)
        .into_offset_iter()
        .map(|(e, r)| {
            (
                match e {
                    E::Start(t) => Event::Start(start(t)),
                    E::End(t) => Event::End(end(t)),
                    E::Text(s) => Event::Text(s.into()),
                    E::Code(s) => Event::Code(s.into()),
                    E::InlineMath(s) => Event::InlineMath(s.into()),
                    E::DisplayMath(s) => Event::DisplayMath(s.into()),
                    E::Html(s) => Event::Html(s.into()),
                    E::InlineHtml(s) => Event::InlineHtml(s.into()),
                    E::FootnoteReference(s) => Event::FootnoteReference(s.into()),
                    E::SoftBreak => Event::SoftBreak,
                    E::HardBreak => Event::HardBreak,
                    E::Rule => Event::Rule,
                    E::TaskListMarker(b) => Event::TaskListMarker(b),
                },
                r,
            )
        })
}
