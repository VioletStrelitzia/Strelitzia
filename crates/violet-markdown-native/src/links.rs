//! Small, per-snapshot reference store. A cheap byte probe avoids the
//! definition pass altogether for input without any definition candidates.
use super::*;
use source::spaces;
use std::collections::{HashMap, HashSet};
use unicase::UniCase;
use unicode::decoded;

#[derive(Default, Clone)]
pub struct Definitions {
    links: HashMap<UniCase<String>, (String, String)>,
    notes: HashSet<UniCase<String>>,
}

fn label(s: &str) -> Option<String> {
    let s = s.trim_matches([' ', '\t', '\n', '\r']);
    if s.is_empty() || s.len() > 3996 || s.chars().count() > 999 {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    for part in s.split_ascii_whitespace() {
        if !out.is_empty() {
            out.push(' ')
        }
        out.push_str(part)
    }
    Some(out)
}
fn right(s: &str) -> Option<usize> {
    let mut quote = false;
    for (n, b) in s.bytes().take(3997).enumerate() {
        if quote {
            quote = false;
            continue;
        }
        match b {
            b'\\' => quote = true,
            b'[' => return None,
            b']' => return Some(n),
            _ => (),
        }
    }
    None
}
pub(super) fn footnote(s: &str) -> Option<(String, usize)> {
    let sample = s.strip_prefix("[^")?;
    let end = right(sample)?;
    if sample.as_bytes().get(end + 1) != Some(&b':') {
        return None;
    }
    Some((label(&sample[..end])?, end + 4))
}

fn url(s: &str) -> Option<(Range<usize>, usize)> {
    let b = s.as_bytes();
    let framed = b.first() == Some(&b'<');
    let a = usize::from(framed);
    let mut i = a;
    let mut depth = 0;
    while let Some(&c) = b.get(i) {
        if c == b'\\' && b.get(i + 1).is_some_and(u8::is_ascii_punctuation) {
            i += 2;
            continue;
        }
        if framed {
            match c {
                b'>' => return Some((a..i, i + 1)),
                b'<' | b'\r' | b'\n' => return None,
                _ => (),
            }
        } else {
            match c {
                b'(' => {
                    depth += 1;
                    if depth > 32 {
                        return None;
                    }
                }
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                0..=32 | 127 => break,
                _ => (),
            }
        }
        i += 1
    }
    (!framed && depth == 0).then_some((a..i, i))
}
fn title(s: &str) -> Option<(&str, usize)> {
    let end = match *s.as_bytes().first()? {
        b'(' => b')',
        b @ (b'"' | b'\'') => b,
        _ => return None,
    };
    let mut esc = false;
    for (i, b) in s.bytes().enumerate().skip(1) {
        if esc {
            esc = false;
            continue;
        }
        if b == end {
            return Some((&s[1..i], i + 1));
        }
        if b == b'(' && end == b')' {
            return None;
        }
        esc = b == b'\\'
    }
    None
}
fn skip(s: &str) -> &str {
    let tail = s.trim_start_matches(spaces);
    if let Some(rest) = tail
        .strip_prefix("\r\n")
        .or_else(|| tail.strip_prefix(['\r', '\n']))
    {
        rest.trim_start_matches(spaces)
    } else {
        tail
    }
}
pub(super) struct Target<'a> {
    pub kind: LinkType,
    pub dest: Cow<'a, str>,
    pub title: Cow<'a, str>,
    pub extra: usize,
    pub omit: usize,
}
/// A leaf-contained direct target is valid for the lifetime of the source.
pub(super) fn direct<'a>(s: &Cow<'a, str>, at: usize) -> Option<Target<'a>> {
    match s {
        Cow::Borrowed(s) => parse_direct(&s[at..]),
        Cow::Owned(s) => {
            let t = parse_direct(&s[at..])?;
            Some(Target {
                kind: t.kind,
                dest: t.dest.into_owned().into(),
                title: t.title.into_owned().into(),
                extra: t.extra,
                omit: t.omit,
            })
        }
    }
}
fn parse_direct(tail: &str) -> Option<Target<'_>> {
    let raw = skip(tail.strip_prefix('(')?);
    let (r, n) = url(raw)?;
    let mut rest = skip(&raw[n..]);
    let mut tooltip = "";
    if !rest.starts_with(')') && rest.len() < raw.len() - n {
        let (text, len) = title(rest)?;
        tooltip = text;
        rest = skip(&rest[len..]);
    }
    if !rest.starts_with(')') {
        return None;
    }
    Some(Target {
        kind: LinkType::Inline,
        dest: decoded(&raw[r]),
        title: decoded(tooltip),
        extra: tail.len() - rest.len() + 1,
        omit: 0,
    })
}
impl Definitions {
    pub(super) fn add_note(&mut self, name: &str) {
        self.notes.insert(UniCase::new(name.to_owned()));
    }
    pub(super) fn note(&self, text: &str) -> Option<String> {
        if self.notes.is_empty() || text.contains('\n') {
            return None;
        }
        let name = label(text.strip_prefix('^')?)?;
        self.notes
            .contains(&UniCase::new(name.clone()))
            .then_some(name)
    }
    pub(super) fn lookup(&self, inner: &str, tail: &str) -> Option<Target<'static>> {
        if self.links.is_empty() {
            return None;
        }
        let mut kind = LinkType::Shortcut;
        let mut more = 0;
        let mut key = inner;
        if let Some(reference) = tail.strip_prefix('[')
            && let Some(n) = right(reference)
        {
            more = n + 2;
            if n == 0 {
                kind = LinkType::Collapsed
            } else if !reference.starts_with('^') {
                kind = LinkType::Reference;
                key = &reference[..n]
            } else {
                more = 0
            }
        }
        let (dest, title) = self.links.get(&UniCase::new(label(key)?))?;
        Some(Target {
            kind,
            dest: dest.clone().into(),
            title: title.clone().into(),
            extra: more,
            omit: if kind == LinkType::Collapsed { more } else { 0 },
        })
    }
}
impl<'a> Parser<'a, '_> {
    pub(super) fn definition(&mut self, rows: &[Line], first: Line) -> Option<usize> {
        let raw = first.raw(&self.source);
        if let Some(i) = right(&raw[1..]) {
            if raw.as_bytes().get(i + 2) != Some(&b':') {
                return None;
            }
        } else if raw.contains('[') && raw[1..].contains('[') {
            return None;
        }
        // Bound lookahead even for a malformed multiline label. A title
        // starts on the same or the next line, and never spans a blank.
        let mut buf = raw.into_owned();
        for (i, &line) in rows.iter().enumerate().skip(1) {
            if line.blank(&self.source) || buf.len() > 64 * 1024 || self.check(i) {
                break;
            }
            let (content, indent) = line.content(&self.source);
            let next = content.raw(&self.source);
            if indent <= 3 && (block::breaks(&next, false) || block::underline(&next).is_some()) {
                break;
            }
            if i >= 2
                && buf.contains("]:")
                && !buf.contains(['"', '\'', '('])
                && !line
                    .raw(&self.source)
                    .trim_start_matches(spaces)
                    .starts_with(['"', '\'', '('])
            {
                break;
            }
            buf.push('\n');
            buf.push_str(&next)
        }
        let s = &buf[1..];
        let end = right(s)?;
        let key = label(&s[..end])?;
        let rest = skip(s[end + 1..].strip_prefix(':')?);
        let (r, k) = url(rest)?;
        if k == 0 {
            return None;
        }
        let mut after = rest[k..].trim_start_matches(spaces);
        let start = skip(&rest[k..]);
        let mut title_text = "";
        if start.len() < rest.len() - k
            && let Some((cap, n)) = title(start)
        {
            let tail = start[n..].trim_start_matches(spaces);
            if tail.is_empty() || tail.starts_with('\n') {
                title_text = cap;
                after = tail
            }
        }
        if !after.is_empty() && !after.starts_with('\n') {
            return None;
        }
        if self.collect {
            Arc::make_mut(&mut self.refs)
                .links
                .entry(UniCase::new(key))
                .or_insert_with(|| {
                    (
                        decoded(&rest[r]).into_owned(),
                        decoded(title_text).into_owned(),
                    )
                });
        }
        Some(memchr::memchr_iter(b'\n', &buf.as_bytes()[..buf.len() - after.len()]).count() + 1)
    }
}

// Only the large-file index uses these bounds. Excess definitions disable
// resolution for the snapshot, so a partial map can never pick a wrong target.
impl Definitions {
    pub fn storage_bytes(&self) -> usize {
        self.links.capacity() * size_of::<(UniCase<String>, (String, String))>()
            + self.notes.capacity() * size_of::<UniCase<String>>()
            + self
                .links
                .iter()
                .map(|(k, (v, t))| k.capacity() + v.capacity() + t.capacity())
                .sum::<usize>()
            + self.notes.iter().map(|v| v.capacity()).sum::<usize>()
    }
    pub(crate) fn merge(&mut self, other: Self, bytes: &mut usize) -> bool {
        const LIMIT: usize = 1 << 20;
        for (key, (dest, title)) in other.links {
            if self.links.contains_key(&key) {
                continue;
            }
            *bytes += key.len() + dest.len() + title.len() + 224;
            if *bytes > LIMIT || dest.len() + title.len() > 1024 {
                return false;
            }
            self.links.insert(key, (dest, title));
        }
        for note in other.notes {
            if self.notes.contains(&note) {
                continue;
            }
            *bytes += note.len() + 144;
            if *bytes > LIMIT {
                return false;
            }
            self.notes.insert(note);
        }
        true
    }
}
