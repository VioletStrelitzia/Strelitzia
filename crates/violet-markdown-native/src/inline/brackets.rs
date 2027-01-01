//! Square brackets are provisional literal tokens. Closing a link commits
//! exactly the emphasis scope inside it. A failed link remains plain source.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Bracket {
    // The same u32 address space as physical lines. Each opener consumes
    // at least a byte. Unclosed brackets need no source text or event copy.
    at: u32,
    slot: u32,
    floor: u32,
    image: bool,
}
impl Bracket {
    fn start(self) -> usize {
        self.at as usize
    }
    fn content(self) -> usize {
        self.start() + 1 + usize::from(self.image)
    }
    fn event(self) -> usize {
        self.slot as usize
    }
    fn depth(self) -> usize {
        self.floor as usize
    }
}
impl<'a> Inline<'a, '_> {
    pub(super) fn bracket(&mut self, at: usize, image: bool) -> usize {
        let body = at + 1 + usize::from(image);
        let v = Bracket {
            at: at as u32,
            image,
            slot: self.out.len() as u32,
            floor: self.runs.len() as u32,
        };
        if let Some(&outer) = self.brackets.last()
            && outer.content() == at
            && !image
        {
            self.wiki_pair = Some((outer, v, self.brackets.len() - 1))
        }
        self.brackets.push(v);
        self.out.push(self.literal(at, body), true);
        body
    }
    fn wiki(&mut self, outer: Bracket, inner: Bracket, at: usize) -> Option<usize> {
        if inner.image
            || outer.content() != inner.start()
            || self.text.value.as_bytes().get(at + 1) != Some(&b']')
            || inner.start() < self.wiki_cutoff
        {
            return None;
        }
        // The target is verbatim. Only a leading escaped punctuation
        // shifts the first token, and an alias can begin inside an atom.
        let start = inner.content()
            + usize::from(
                self.text.value[inner.content()..at].starts_with('\\')
                    && self
                        .text
                        .value
                        .as_bytes()
                        .get(inner.content() + 1)
                        .is_some_and(u8::is_ascii_punctuation),
            );
        let pipe = self.text.value[start.min(at)..at]
            .find('|')
            .map(|i| start + i);
        let end = pipe.unwrap_or(at);
        if end <= start {
            return None;
        }
        let dest = self.part(start..end);
        let link_type = LinkType::WikiLink {
            has_pothole: pipe.is_some(),
        };

        let z = at + 2;
        let tag = if outer.image {
            Tag::Image {
                link_type,
                dest_url: dest.clone(),
                title: "".into(),
            }
        } else {
            Tag::Link {
                link_type,
                dest_url: dest.clone(),
                title: "".into(),
            }
        };
        let span = self.text.range(outer.start()..z);
        let stop = tag.end();
        self.out
            .set(outer.event(), (Event::Start(tag), span.clone()));
        if let Some(split) = pipe {
            // Resolve the alias *after* child spans have closed. A pipe
            // inside a code/math span or an image is not a token boundary.
            let first = self.text.locate(split + 1);
            let mut slot = inner.event() + 1;
            while slot < self.out.len() && self.out.range(slot).end <= first {
                slot += 1
            }
            self.out.clip(slot, first, self.source);
            let floor = self.runs.partition_point(|v| v.slot < slot);
            self.pair(floor);
            for idx in outer.event() + 1..slot {
                self.out.set(idx, empty())
            }
        } else {
            self.out.truncate(outer.event() + 1);
            self.emit(Event::Text(dest), start..end)
        }
        self.runs.truncate(outer.depth());
        self.out.push((Event::End(stop), span), false);
        self.wiki_cutoff = z;
        if !outer.image {
            self.link_cutoff = z
        }
        Some(z)
    }
    pub(super) fn terminal_label(&self, close: usize) -> Option<(usize, usize, Tag<'a>)> {
        let &[b] = self.brackets.as_slice() else {
            return None;
        };
        if b.depth() != 0 || (!b.image && b.start() < self.link_cutoff) {
            return None;
        }
        let target = links::direct(&self.text.value, close + 1)?;
        if target.omit != 0 || close + 1 + target.extra != self.text.value.len() {
            return None;
        }
        Some((b.event(), b.start(), link_tag(b.image, target)))
    }
    pub(super) fn close(&mut self, at: usize) -> Option<usize> {
        if self.text.value.as_bytes().get(at + 1) == Some(&b']')
            && let Some((outer, inner, keep)) = self.wiki_pair.take()
            && inner.start() >= self.link_cutoff
            && outer.event() < self.out.len()
            && self.runs.len() >= inner.depth()
            && let Some(z) = self.wiki(outer, inner, at)
        {
            self.brackets.truncate(keep);
            return Some(z);
        }
        let b = self.brackets.pop()?;
        if !b.image && b.start() < self.link_cutoff {
            return None;
        }

        let body = &self.text.value[b.content()..at];
        let tail = &self.text.value[at + 1..];
        let target = links::direct(&self.text.value, at + 1)
            .or_else(|| self.refs.lookup(body, tail, self.key));
        let explicit = tail.starts_with('[')
            && !tail.starts_with("[]")
            && !tail.starts_with("[^")
            && tail.contains(']');
        if target.is_none()
            && !explicit
            && let Some(name) = self.refs.note(body, self.key)
        {
            self.runs.truncate(b.depth());
            self.out.truncate(b.event());
            if b.image {
                self.plain(b.start(), b.start() + 1)
            }
            self.emit(
                Event::FootnoteReference(name.into()),
                b.content() - 1..at + 1,
            );
            return Some(at + 1);
        }
        let target = target?;
        let z = at + 1 + target.extra;
        let span = self.text.range(b.start()..z - target.omit);
        let tag = link_tag(b.image, target);
        self.pair(b.depth());
        self.out.push((Event::End(tag.end()), span.clone()), false);
        self.out.set(b.event(), (Event::Start(tag), span));
        if self
            .wiki_pair
            .is_some_and(|(outer, ..)| outer.start() >= b.start())
        {
            self.wiki_pair = None
        }
        if !b.image {
            self.link_cutoff = z
        }
        Some(z)
    }
}
fn link_tag(image: bool, target: links::Target<'_>) -> Tag<'_> {
    let links::Target {
        kind: link_type,
        dest: dest_url,
        title,
        ..
    } = target;
    if image {
        Tag::Image {
            link_type,
            dest_url,
            title,
        }
    } else {
        Tag::Link {
            link_type,
            dest_url,
            title,
        }
    }
}
