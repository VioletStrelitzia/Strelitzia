//! MOBI 6 uses old HTML, often with unquoted attributes and unclosed
//! break tags. Interpret a small set of visual styles, with no HTML engine,
//! scripts, external links, embedded stylesheets, or arbitrary resource names.
use super::*;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};

pub(in crate::book) fn plain(text: &str) -> Chapter {
    let mut flow = Flow::default();
    for line in text.split(['\r', '\n']) {
        flow.text(line, &Style::default());
        flow.newline();
    }
    flow.finish()
}

fn attr(tag: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    let v = tag
        .html_attributes()
        .with_checks(false)
        .take(64)
        .flatten()
        .find(|a| a.key.as_ref().eq_ignore_ascii_case(key))?
        .value;
    (v.len() <= 512).then(|| String::from_utf8_lossy(&v).into_owned())
}

fn reference(name: &str) -> &str {
    match name {
        "nbsp" | "emsp" | "ensp" => " ",
        "ldquo" => "“",
        "rdquo" => "”",
        "lsquo" => "‘",
        "rsquo" => "’",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "copy" => "©",
        _ => quick_xml::escape::resolve_predefined_entity(name).unwrap_or("�"),
    }
}

fn reader(text: &str) -> Reader<&[u8]> {
    let mut rd = Reader::from_str(text);
    let c = rd.config_mut();
    c.allow_unmatched_ends = true;
    c.check_end_names = false;
    c.allow_dangling_amp = true;
    rd
}

pub(in crate::book) fn label(text: &str) -> Result<String> {
    let mut rd = reader(text);
    let mut out = String::new();
    let mut hidden = false;
    while out.len() < 240 {
        match rd.read_event()? {
            Event::Eof => break,
            Event::Start(ref s) | Event::Empty(ref s) => {
                let name = s.name();
                if [b"head".as_slice(), b"script", b"style"]
                    .iter()
                    .any(|n| name.as_ref().eq_ignore_ascii_case(n))
                {
                    hidden = true;
                } else if !hidden && name.as_ref().eq_ignore_ascii_case(b"img") && out.is_empty() {
                    out = attr(s, b"alt")
                        .filter(|v| !v.trim().is_empty())
                        .unwrap_or_else(|| "▧".into());
                }
            }
            Event::End(e) => {
                let name = e.name();
                if [b"head".as_slice(), b"script", b"style"]
                    .iter()
                    .any(|n| name.as_ref().eq_ignore_ascii_case(n))
                {
                    hidden = false;
                } else if !out.trim().is_empty()
                    && [b"p".as_slice(), b"h1", b"h2", b"h3"]
                        .iter()
                        .any(|n| name.as_ref().eq_ignore_ascii_case(n))
                {
                    break;
                }
            }
            Event::Text(s) if !hidden => {
                let t = s.decode()?;
                if !t.trim().is_empty() {
                    if !out.is_empty() {
                        out.push(' ')
                    }
                    out.extend(t.trim().chars().take(88));
                }
            }
            Event::GeneralRef(r) if !hidden => {
                if let Some(c) = r.resolve_char_ref()? {
                    out.push(c)
                } else {
                    out.push_str(reference(&r.decode()?))
                }
            }
            _ => (),
        }
    }
    Ok(out
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(76)
        .collect())
}

pub(in crate::book) fn html(text: &str, targets: Resolver<'_>) -> Result<Chapter> {
    let mut flow = Flow::default();
    let mut rd = reader(text);
    let mut style = Style::default();
    let mut stack: Vec<(String, Style)> = Vec::new();
    let mut hidden = None::<String>;
    loop {
        ensure!(
            flow.line <= 120_000 && flow.marks <= 120_000 && flow.text.len() <= 4 << 20,
            "Book chapter too complex"
        );
        let ev = rd.read_event()?;
        match &ev {
            Event::Eof => break,
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if let Some(stop) = &hidden {
                    if stop == &name {
                        hidden = None;
                    }
                    continue;
                }
                if matches!(
                    name.as_str(),
                    "p" | "div" | "li" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "pre" | "tr"
                ) {
                    flow.newline();
                }
                if let Some(i) = stack.iter().rposition(|(tag, _)| *tag == name) {
                    style = stack[i].1.clone();
                    stack.truncate(i);
                }
            }
            _ if hidden.is_some() => continue,
            Event::Text(t) => flow.text(&t.decode()?, &style),
            Event::CData(t) => flow.text(&t.decode()?, &style),
            Event::GeneralRef(r) => {
                if let Some(c) = r.resolve_char_ref()? {
                    flow.text(c.encode_utf8(&mut [0; 4]), &style);
                } else {
                    flow.text(reference(&r.decode()?), &style)
                }
            }
            Event::Empty(s) | Event::Start(s) => {
                let tag = String::from_utf8_lossy(s.name().as_ref()).to_ascii_lowercase();
                if matches!(
                    tag.as_str(),
                    "head" | "style" | "script" | "object" | "iframe"
                ) {
                    if matches!(ev, Event::Start(_)) {
                        hidden = Some(tag)
                    }
                    continue;
                }
                if matches!(
                    tag.as_str(),
                    "p" | "div"
                        | "li"
                        | "blockquote"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "pre"
                        | "tr"
                        | "br"
                        | "hr"
                        | "mbp:pagebreak"
                ) {
                    flow.newline()
                }
                let mut next = style.clone();
                match tag.as_str() {
                    "img" => {
                        let alt = attr(s, b"alt").unwrap_or_default();
                        if let Some(index) = attr(s, b"recindex").as_deref().and_then(targets.image)
                        {
                            let label = alt.split_whitespace().collect::<Vec<_>>().join(" ");
                            flow.illustration(targets.key, index, &label)
                        } else {
                            flow.text(&alt, &style)
                        }
                        continue;
                    }
                    "a" => {
                        next.link = attr(s, b"filepos")
                            .as_deref()
                            .and_then(targets.link)
                            .map(Into::into)
                    }
                    "li" => {
                        flow.text("•  ", &style);
                        continue;
                    }
                    "b" | "strong" => next.ink = Ink::Strong,
                    "i" | "em" => next.ink = Ink::Italic,
                    "code" | "tt" => next.ink = Ink::Code,
                    "blockquote" => next.quote = true,
                    "pre" => next.pre = true,
                    "h1" => next.heading = 1,
                    "h2" => next.heading = 2,
                    "h3" | "h4" => next.heading = 3,
                    "font" => {
                        if let Some(n) = attr(s, b"size").and_then(|s| s.parse::<u8>().ok())
                            && (5..=7).contains(&n)
                        {
                            next.heading = 8 - n;
                        } else {
                            continue;
                        }
                    }
                    _ => continue,
                }
                if matches!(ev, Event::Start(_)) {
                    ensure!(stack.len() < 96, "Book chapter too complex");
                    stack.push((tag, style));
                    style = next;
                }
            }
            _ => (),
        }
    }
    Ok(flow.finish())
}
