//! Square brackets are provisional literal tokens. Closing a link commits
//! exactly the emphasis scope inside it. A failed link remains plain source.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Bracket {
    at: usize,
    body: usize,
    image: bool,
    slot: usize,
    floor: usize,
    pipe: Option<(usize, usize, usize)>,
}
impl<'a> Inline<'a, '_> {
    pub(super) fn bracket(&mut self, at: usize, image: bool) -> usize {
        let body = at + 1 + usize::from(image);
        let v = Bracket {
            at,
            body,
            image,
            slot: self.out.len(),
            floor: self.runs.len(),
            pipe: None,
        };
        if let Some(&outer) = self.brackets.last()
            && outer.body == at
            && !image
        {
            self.wiki_pair = Some((outer, v, self.brackets.len() - 1))
        }
        self.brackets.push(v);
        self.plain(at, body);
        body
    }
    pub(super) fn pipe(&mut self, i: usize) {
        if let Some((_, ref mut open, _)) = self.wiki_pair {
            open.pipe
                .get_or_insert((i, self.out.len() + 1, self.runs.len()));
        }
        if let Some(last) = self.brackets.last_mut() {
            last.pipe
                .get_or_insert((i, self.out.len() + 1, self.runs.len()));
        }
    }
    fn wiki(&mut self, outer: Bracket, inner: Bracket, at: usize) -> Option<usize> {
        if inner.image
            || outer.body != inner.at
            || self.text.value.as_bytes().get(at + 1) != Some(&b']')
            || inner.at < self.wiki_cutoff
        {
            return None;
        }
        // The target is verbatim. Only a leading escaped punctuation
        // shifts the first token, and an alias can begin inside an atom.
        let start = inner.body
            + usize::from(
                self.text.value[inner.body..at].starts_with('\\')
                    && self
                        .text
                        .value
                        .as_bytes()
                        .get(inner.body + 1)
                        .is_some_and(u8::is_ascii_punctuation),
            );
        let pipe = self.text.value[start.min(at)..at]
            .find('|')
            .map(|i| start + i);
        let end = pipe.unwrap_or(at);
        if end <= start {
            return None;
        }
        let dest = self.text.part(start..end);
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
        let span = self.text.range(outer.at..z);
        let stop = tag.end();
        self.out[outer.slot] = (Event::Start(tag), span.clone());
        if let Some(split) = pipe {
            let (slot, floor) =
                if let Some((_, slot, floor)) = inner.pipe.filter(|(at, ..)| *at == split) {
                    (slot, floor)
                } else {
                    let a = self.text.locate(split + 1);
                    let mut slot = inner.slot + 1;
                    while slot < self.out.len() && self.out[slot].1.end <= a {
                        slot += 1
                    }
                    if let Some((_, range)) = self.out.get_mut(slot) {
                        range.start = range.start.max(a)
                    }
                    (slot, self.runs.partition_point(|v| v.slot < slot))
                };
            self.pair(floor);
            for idx in outer.slot + 1..slot {
                self.out[idx] = empty()
            }
        } else {
            self.out.truncate(outer.slot + 1);
            self.emit(Event::Text(dest), start..end)
        }
        self.runs.truncate(outer.floor);
        self.out.push_back((Event::End(stop), span));
        self.wiki_cutoff = z;
        if !outer.image {
            self.link_cutoff = z
        }
        Some(z)
    }
    pub(super) fn close(&mut self, at: usize) -> Option<usize> {
        if self.text.value.as_bytes().get(at + 1) == Some(&b']')
            && let Some((outer, inner, keep)) = self.wiki_pair.take()
            && inner.at >= self.link_cutoff
            && outer.slot < self.out.len()
            && self.runs.len() >= inner.floor
            && inner
                .pipe
                .is_none_or(|(_, slot, floor)| slot <= self.out.len() && floor <= self.runs.len())
            && let Some(z) = self.wiki(outer, inner, at)
        {
            self.brackets.truncate(keep);
            return Some(z);
        }
        let b = self.brackets.pop()?;
        if !b.image && b.at < self.link_cutoff {
            return None;
        }

        let body = &self.text.value[b.body..at];
        let tail = &self.text.value[at + 1..];
        let target = links::direct(tail).or_else(|| self.refs.lookup(body, tail));
        let explicit = tail.starts_with('[')
            && !tail.starts_with("[]")
            && !tail.starts_with("[^")
            && tail.contains(']');
        if target.is_none()
            && !explicit
            && let Some(name) = self.refs.note(body)
        {
            self.runs.truncate(b.floor);
            self.out.truncate(b.slot);
            if b.image {
                self.plain(b.at, b.at + 1)
            }
            self.emit(Event::FootnoteReference(name.into()), b.body - 1..at + 1);
            return Some(at + 1);
        }
        let links::Target {
            kind: link_type,
            dest,
            title,
            extra,
            omit,
        } = target?;
        let z = at + 1 + extra;
        let span = self.text.range(b.at..z - omit);
        let tag = if b.image {
            Tag::Image {
                link_type,
                dest_url: dest.into(),
                title: title.into(),
            }
        } else {
            Tag::Link {
                link_type,
                dest_url: dest.into(),
                title: title.into(),
            }
        };
        self.pair(b.floor);
        self.out.push_back((Event::End(tag.end()), span.clone()));
        self.out[b.slot] = (Event::Start(tag), span);
        if self.wiki_pair.is_some_and(|(outer, ..)| outer.at >= b.at) {
            self.wiki_pair = None
        }
        if !b.image {
            self.link_cutoff = z
        }
        Some(z)
    }
}
