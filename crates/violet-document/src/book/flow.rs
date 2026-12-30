//! Project inert XML text directly into the native read-only layout. Book
//! content is never interpreted as Markdown, an OS path, a script or a URL.
pub(super) mod palm;
use super::{Chapter, Document, Toc};
use crate::{Ink, Mark, Media, Row};
use anyhow::{Result, ensure};
use roxmltree::Node;
use std::{collections::HashMap, sync::Arc};
use violet_core::Rope;

#[derive(Clone, Default)]
struct Style {
    heading: u8,
    quote: bool,
    pre: bool,
    ink: Ink,
    link: Option<Arc<str>>,
}

pub(super) struct Resolver<'a> {
    pub image: &'a dyn Fn(&str) -> Option<usize>,
    pub link: &'a dyn Fn(&str) -> Option<String>,
    pub key: u64,
}

#[derive(Default)]
struct Flow {
    text: String,
    view: Document,
    line: usize,
    start: usize,
    row: Row,
    space: bool,
    anchors: HashMap<String, usize>,
    marks: usize,
}

pub(super) fn attribute<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

impl Flow {
    fn newline(&mut self) {
        self.space = false;
        if self.text.len() == self.start {
            return;
        }
        if self.row.heading != 0 {
            let label = self.text[self.start..].chars().take(160).collect();
            Arc::make_mut(&mut self.view.outline).push((self.line, label));
        }
        if self.row.heading != 0 || self.row.quote || self.row.code || !self.row.marks.is_empty() {
            *self.view.rows.row_mut(self.line) = std::mem::take(&mut self.row);
            self.view.rows.finish_paragraph(self.line, self.start);
        }
        self.text.push('\n');
        self.start = self.text.len();
        self.line += 1;
    }

    fn fragment(&mut self, s: &str, style: &Style) {
        let begin = self.text.len();
        if style.pre {
            self.text.push_str(s);
        } else {
            for c in s.chars() {
                if c.is_ascii_whitespace() {
                    self.space = true;
                    continue;
                }
                if self.space && self.text.len() != self.start {
                    self.text.push(' ');
                }
                self.space = false;
                self.text.push(c);
            }
        }
        let bytes = begin..self.text.len();
        if bytes.is_empty() {
            return;
        }
        self.row.heading = style.heading;
        self.row.code |= style.pre;
        self.row.quote |= style.quote;
        if style.ink != Ink::Normal || style.link.is_some() {
            self.marks += 1;
            self.row.marks.push(Mark {
                outer: bytes.clone(),
                inner: bytes,
                ink: if style.link.is_some() {
                    Ink::Link
                } else {
                    style.ink
                },
                link: style.link.clone(),
                media: None,
            });
        }
    }

    fn text(&mut self, mut s: &str, style: &Style) {
        // Keep every projected paragraph inside the viewport's long-line limit.
        while !s.is_empty() {
            let remaining =
                (crate::LONG_LINE_BYTES - 8).saturating_sub(self.text.len() - self.start);
            if remaining < 4 {
                self.newline();
                continue;
            }
            let mut end = s.floor_char_boundary(remaining.min(s.len()));
            if style.pre
                && let Some(i) = s[..end].find('\n')
            {
                end = i;
            }
            self.fragment(&s[..end], style);
            s = &s[end..];
            if !s.is_empty() {
                self.newline();
                if style.pre
                    && let Some(rest) = s.strip_prefix('\n')
                {
                    s = rest;
                }
            }
        }
    }

    fn illustration(&mut self, key: u64, index: usize, label: &str) {
        self.newline();
        let start = self.text.len();
        self.text
            .push_str(if label.is_empty() { "\u{fffc}" } else { label });
        let range = start..self.text.len();
        self.row.marks.push(Mark {
            inner: range.clone(),
            outer: range,
            ink: Ink::Object,
            link: None,
            media: Some(Media::BookImage {
                key,
                index: index as u32,
            }),
        });
        self.marks += 1;
        self.newline();
    }

    fn node(
        &mut self,
        node: Node<'_, '_>,
        level: usize,
        mut style: Style,
        targets: &Resolver<'_>,
    ) -> Result<()> {
        ensure!(
            level <= 96
                && self.line <= 120_000
                && self.marks <= 120_000
                && self.text.len() <= 12 << 20,
            "Book chapter too complex"
        );
        if node.is_text() {
            self.text(node.text().unwrap_or_default(), &style);
            return Ok(());
        }
        if !node.is_element() {
            return Ok(());
        }
        let tag = node.tag_name().name();
        if matches!(
            tag,
            "script"
                | "style"
                | "head"
                | "iframe"
                | "object"
                | "embed"
                | "binary"
                | "audio"
                | "video"
                | "canvas"
                | "template"
                | "noscript"
                | "foreignObject"
        ) || node.has_attribute("hidden")
            || node.attribute("aria-hidden") == Some("true")
        {
            return Ok(());
        }
        let block = matches!(
            tag,
            "section"
                | "article"
                | "header"
                | "footer"
                | "main"
                | "div"
                | "p"
                | "pre"
                | "blockquote"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "li"
                | "dt"
                | "dd"
                | "br"
                | "hr"
                | "tr"
                | "figcaption"
                | "title"
                | "subtitle"
                | "cite"
                | "epigraph"
                | "stanza"
                | "v"
                | "empty-line"
        );
        if block {
            self.newline();
        }
        if let Some(id) = attribute(node, "id").or_else(|| node.attribute("name"))
            && !id.is_empty()
            && id.len() <= 1024
        {
            self.anchors.entry(id.to_owned()).or_insert(self.text.len());
        }
        match tag {
            "h1" | "title" => style.heading = 1,
            "h2" | "subtitle" => style.heading = 2,
            "h3" => style.heading = 3,
            "h4" | "h5" | "h6" => style.heading = 4,
            "strong" | "b" => style.ink = Ink::Strong,
            "em" | "i" | "emphasis" => style.ink = Ink::Italic,
            "del" | "s" | "strikethrough" => style.ink = Ink::Strike,
            "code" | "kbd" | "tt" => style.ink = Ink::Code,
            "blockquote" | "cite" | "epigraph" => style.quote = true,
            "pre" => style.pre = true,
            "li" => self.text("•  ", &style),
            "td" | "th" => {
                if self.start != self.text.len() {
                    self.text("  ·  ", &style);
                }
                if tag == "th" {
                    style.ink = Ink::Strong;
                }
            }
            "a" => {
                style.link = attribute(node, "href")
                    .and_then(targets.link)
                    .map(Into::into)
            }
            "img" | "image" => {
                let alt: String = node
                    .attribute("alt")
                    .unwrap_or_default()
                    .chars()
                    .take(160)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                let src = node.attribute("src").or_else(|| attribute(node, "href"));
                if let Some(index) = src.and_then(targets.image) {
                    self.illustration(targets.key, index, &alt);
                } else if !alt.is_empty() {
                    self.text(&alt, &style);
                }
                return Ok(());
            }
            _ => (),
        }
        for child in node.children() {
            self.node(child, level + 1, style.clone(), targets)?;
        }
        if block {
            self.newline();
        }
        Ok(())
    }

    fn finish(mut self) -> Chapter {
        self.newline();
        if self.text.ends_with('\n') {
            self.text.pop();
        }
        self.view.rows.compact();
        Chapter {
            text: Rope::from_str(&self.text),
            view: Arc::new(self.view),
            anchors: Arc::new(self.anchors),
        }
    }
}

pub(super) fn read<'a, 'input: 'a>(
    nodes: impl Iterator<Item = Node<'a, 'input>>,
    links: Resolver<'_>,
) -> Result<Chapter> {
    let mut flow = Flow::default();
    for node in nodes {
        flow.node(node, 0, Style::default(), &links)?;
    }
    Ok(flow.finish())
}

pub(super) fn comic(key: u64, index: usize) -> Chapter {
    let mut flow = Flow::default();
    flow.illustration(key, index, "");
    flow.finish()
}

pub(super) fn headings(chapter: &Chapter) -> Vec<Toc> {
    chapter
        .view
        .outline
        .iter()
        .map(|(line, title)| Toc {
            section: 0,
            fragment: String::new(),
            label: title.clone(),
            offset: chapter.text.line_to_byte(*line),
            depth: chapter.view.rows.heading(*line).saturating_sub(1),
        })
        .collect()
}
