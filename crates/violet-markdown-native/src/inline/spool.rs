//! A late closing delimiter can still rewrite the first slot of a paragraph.
//! Keep the hot queue intact, spool only the unresolved tail and replay it
//! before the next parser action. No byte offset is a guessed syntax cut.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    Code,
    Math,
    Display,
    Soft,
    Hard,
    Emphasis,
    Strong,
    Strike,
    End(TagEnd),
}

enum Entry<'a> {
    Inline(u32, u32, Kind),
    Other(Box<Spanned<'a>>),
    Empty,
}

impl<'a> Entry<'a> {
    #[inline(never)]
    fn pack(item: Spanned<'a>, literal: bool) -> Self {
        let (ref event, ref r) = item;
        let tag = match event {
            Event::Text(t) if t.is_empty() => return Self::Empty,
            // Entity values can be as long as their source. Only trust
            // literals explicitly identified by the scanner.
            Event::Text(t) if literal && t.len() == r.len() => Kind::Text,
            Event::InlineMath(t) if t.len() + 2 == r.len() => Kind::Math,
            Event::DisplayMath(t) if t.len() + 4 == r.len() => Kind::Display,
            // A trimmed, multiline or multi-tick span cannot borrow this
            // exact interior. Line break normalization produces spaces.
            Event::Code(t) if t.len() + 2 == r.len() && !t.contains(' ') => Kind::Code,
            Event::SoftBreak => Kind::Soft,
            Event::HardBreak => Kind::Hard,
            Event::Start(Tag::Emphasis) => Kind::Emphasis,
            Event::Start(Tag::Strong) => Kind::Strong,
            Event::Start(Tag::Strikethrough) => Kind::Strike,
            Event::End(e) => Kind::End(*e),
            _ => return Self::Other(Box::new(item)),
        };
        Self::Inline(r.start as u32, r.end as u32, tag)
    }
    fn range(&self) -> Range<usize> {
        match self {
            Self::Inline(a, z, ..) => *a as usize..*z as usize,
            Self::Other(v) => v.1.clone(),
            Self::Empty => 0..0,
        }
    }
    fn unpack(self, source: &Source<'a>) -> Spanned<'a> {
        let (a, z, k) = match self {
            Self::Other(v) => return *v,
            Self::Empty => return empty(),
            Self::Inline(a, z, k) => (a as usize, z as usize, k),
        };
        let event = match k {
            Kind::Text => Event::Text(source.get(a, z)),
            Kind::Code => Event::Code(source.get(a + 1, z - 1)),
            Kind::Math => Event::InlineMath(source.get(a + 1, z - 1)),
            Kind::Display => Event::DisplayMath(source.get(a + 2, z - 2)),
            Kind::Soft => Event::SoftBreak,
            Kind::Hard => Event::HardBreak,
            Kind::Emphasis => Event::Start(Tag::Emphasis),
            Kind::Strong => Event::Start(Tag::Strong),
            Kind::Strike => Event::Start(Tag::Strikethrough),
            Kind::End(e) => Event::End(e),
        };
        (event, a..z)
    }
}

pub(crate) struct Spool<'a>(VecDeque<Entry<'a>>);

impl<'a> Parser<'a, '_> {
    // Return directly to the consumer: staging through the main queue
    // would copy a full-sized event twice more on every deferred token.
    pub(crate) fn replay_one(&mut self) -> Option<Spanned<'a>> {
        let spool = self.replay.as_mut()?;
        while let Some(entry) = spool.0.pop_front() {
            if spool.0.len() % 128 == 0 && (self.stop)() {
                self.cancelled = true;
                break;
            }
            if !matches!(entry, Entry::Empty) {
                return Some(entry.unpack(&self.source));
            }
        }
        self.replay = None;
        None
    }
}

pub(super) struct Queue<'p, 'a> {
    ready: &'p mut VecDeque<Spanned<'a>>,
    pub tail: Option<Box<Spool<'a>>>,
}
impl<'p, 'a> Queue<'p, 'a> {
    pub fn new(ready: &'p mut VecDeque<Spanned<'a>>) -> Self {
        Self { ready, tail: None }
    }
    pub fn defer(&mut self) {
        if self.tail.is_none() {
            self.tail = Some(Box::new(Spool(VecDeque::new())))
        }
    }
    pub fn len(&self) -> usize {
        self.ready.len() + self.tail.as_ref().map_or(0, |s| s.0.len())
    }
    pub fn range(&self, i: usize) -> Range<usize> {
        if let Some(v) = self.ready.get(i) {
            v.1.clone()
        } else {
            self.tail.as_ref().unwrap().0[i - self.ready.len()].range()
        }
    }
    #[inline(always)]
    pub fn store(&mut self, r: Range<usize>, kind: Kind) -> bool {
        if let Some(s) = self.tail.as_mut() {
            s.0.push_back(Entry::Inline(r.start as u32, r.end as u32, kind));
            return true;
        }
        false
    }
    #[inline(always)]
    pub fn push(&mut self, v: Spanned<'a>, literal: bool) {
        if let Some(s) = self.tail.as_mut() {
            s.0.push_back(Entry::pack(v, literal))
        } else {
            self.ready.push_back(v)
        }
    }
    #[inline]
    pub fn set(&mut self, i: usize, v: Spanned<'a>) {
        if let Some(slot) = self.ready.get_mut(i) {
            *slot = v
        } else {
            self.tail.as_mut().unwrap().0[i - self.ready.len()] = Entry::pack(v, false)
        }
    }
    pub fn truncate(&mut self, len: usize) {
        if let Some(s) = self.tail.as_mut() {
            s.0.truncate(len.saturating_sub(self.ready.len()))
        }
        self.ready.truncate(len)
    }
    // A wiki alias may start inside an existing atom. Adjust the reported
    // range and its matching end, without altering its semantic payload.
    pub fn clip(&mut self, slot: usize, first: usize, source: &Source<'a>) {
        if slot >= self.len() {
            return;
        }
        let old = self.range(slot);
        if old.start >= first {
            return;
        }
        let item = if let Some(v) = self.ready.get_mut(slot) {
            v
        } else {
            let entry = &mut self.tail.as_mut().unwrap().0[slot - self.ready.len()];
            let v = std::mem::replace(entry, Entry::Empty).unpack(source);
            *entry = Entry::Other(Box::new(v));
            let Entry::Other(v) = entry else {
                unreachable!()
            };
            v
        };
        item.1.start = first;
        let Event::Start(tag) = &item.0 else {
            return;
        };
        let close = Event::End(tag.end());
        for i in slot + 1..self.len() {
            if self.range(i) == old {
                let same = if let Some(v) = self.ready.get(i) {
                    v.0 == close
                } else {
                    match &self.tail.as_ref().unwrap().0[i - self.ready.len()] {
                        Entry::Other(v) => v.0 == close,
                        Entry::Inline(_, _, Kind::End(t)) => Event::End(*t) == close,
                        _ => false,
                    }
                };
                if same {
                    self.set(i, (close, first..old.end));
                    return;
                }
            }
        }
    }
}

#[test]
fn provisional_positions_stay_small() {
    assert!(size_of::<Entry<'_>>() <= 16);
}
