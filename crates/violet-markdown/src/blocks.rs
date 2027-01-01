//! Persistent sequence of independent Markdown containers. Internal nodes
//! summarize lengths; a splice never rewrites the suffix's absolute offsets.
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};
const LEAF: usize = 32;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);
static SEQ: AtomicU32 = AtomicU32::new(1);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum BlockKind {
    #[default]
    Blank,
    Paragraph,
    List,
    Heading,
    Quote,
    Fence,
    Table,
    Rule,
    Html,
    Definition,
    Math,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Dependencies(pub u8);
impl Dependencies {
    pub const REFERENCE: u8 = 1;
    pub const LINK: u8 = 2;
    pub const FOOTNOTE: u8 = 4;
    pub const OPEN: u8 = 8;
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Checkpoint(pub u16);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub id: BlockId,
    pub kind: BlockKind,
    pub source: Range<usize>,
    pub lines: Range<usize>,
    pub incoming: Checkpoint,
    pub outgoing: Checkpoint,
    pub dependencies: Dependencies,
    pub inline_links: u16,
    pub revision: u32,
    pub ordinal: usize,
}
#[derive(Clone, Copy, Default)]
struct Item {
    id: BlockId,
    kind: BlockKind,
    deps: Dependencies,
    links: u16,
    enter: Checkpoint,
    exit: Checkpoint,
    rev: u32,
}
#[derive(Clone, Copy, Default)]
struct Run<T> {
    item: Item,
    bytes: T,
    lines: T,
}
type Span = Run<u32>;
impl Span {
    fn measure(self) -> Sum {
        Sum {
            bytes: self.bytes,
            lines: self.lines,
            blocks: 1,
        }
    }
    fn small(self) -> Run<u16> {
        Run {
            item: self.item,
            bytes: self.bytes as u16,
            lines: self.lines as u16,
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Sum {
    bytes: u32,
    lines: u32,
    blocks: u32,
}
impl std::ops::Add for Sum {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            bytes: self.bytes + b.bytes,
            lines: self.lines + b.lines,
            blocks: self.blocks + b.blocks,
        }
    }
}
type Link = Option<Arc<Node>>;
enum Body {
    Narrow(Box<[Run<u16>]>),
    Wide(Box<[Span]>),
    Pair(Arc<Node>, Arc<Node>),
}
struct Node {
    sum: Sum,
    depth: u8,
    allocation: usize,
    body: Body,
}
impl Node {
    fn at(&self, i: usize) -> Span {
        match &self.body {
            Body::Narrow(v) => Span {
                item: v[i].item,
                lines: v[i].lines.into(),
                bytes: v[i].bytes.into(),
            },
            Body::Wide(v) => v[i],
            Body::Pair(..) => unreachable!(),
        }
    }
    fn leaf(v: &[Span]) -> Arc<Self> {
        let sum = v.iter().fold(Sum::default(), |s, x| s + x.measure());
        let small = v.iter().all(|x| x.bytes <= 65535 && x.lines <= 65535);
        let body = if small {
            Body::Narrow(v.iter().map(|x| x.small()).collect())
        } else {
            Body::Wide(v.into())
        };
        let allocation = size_of::<Self>()
            + v.len()
                * if small {
                    size_of::<Run<u16>>()
                } else {
                    size_of::<Span>()
                };
        Arc::new(Self {
            body,
            sum,
            depth: 1,
            allocation,
        })
    }
    fn pair(l: Arc<Self>, r: Arc<Self>) -> Arc<Self> {
        Arc::new(Self {
            sum: l.sum + r.sum,
            depth: l.depth.max(r.depth) + 1,
            allocation: size_of::<Self>() + l.allocation + r.allocation,
            body: Body::Pair(l, r),
        })
    }
    fn children(&self) -> (Arc<Self>, Arc<Self>) {
        let Body::Pair(a, b) = &self.body else {
            unreachable!()
        };
        (a.clone(), b.clone())
    }
    fn balance(l: Arc<Self>, r: Arc<Self>) -> Arc<Self> {
        if l.depth > r.depth + 1 {
            let (a, b) = l.children();
            if a.depth >= b.depth {
                return Self::pair(a, Self::pair(b, r));
            }
            let (x, y) = b.children();
            return Self::pair(Self::pair(a, x), Self::pair(y, r));
        }
        if r.depth > l.depth + 1 {
            let (a, b) = r.children();
            if b.depth >= a.depth {
                return Self::pair(Self::pair(l, a), b);
            }
            let (x, y) = a.children();
            return Self::pair(Self::pair(l, x), Self::pair(y, b));
        }
        Self::pair(l, r)
    }
    fn join(l: Arc<Self>, r: Arc<Self>) -> Arc<Self> {
        if l.depth > r.depth + 1 {
            let (a, b) = l.children();
            return Self::balance(a, Self::join(b, r));
        }
        if r.depth > l.depth + 1 {
            let (a, b) = r.children();
            return Self::balance(Self::join(l, a), b);
        }
        if l.depth == 1 && r.depth == 1 && l.sum.blocks + r.sum.blocks <= LEAF as u32 {
            let mut buf = [Span::default(); LEAF];
            let mut n = 0;
            for leaf in [l, r] {
                for i in 0..leaf.sum.blocks as usize {
                    buf[n] = leaf.at(i);
                    n += 1;
                }
            }
            return Self::leaf(&buf[..n]);
        }
        Self::pair(l, r)
    }
    fn split(self: &Arc<Self>, at: u32) -> (Link, Link) {
        if at == 0 {
            return (None, Some(self.clone()));
        }
        if at >= self.sum.blocks {
            return (Some(self.clone()), None);
        }
        if let Body::Pair(a, b) = &self.body {
            if at < a.sum.blocks {
                let (x, y) = a.split(at);
                return (x, concat(y, Some(b.clone())));
            }
            let (x, y) = b.split(at - a.sum.blocks);
            return (concat(Some(a.clone()), x), y);
        }
        let mut buf = [Span::default(); LEAF];
        let n = self.sum.blocks as usize;
        for (i, v) in buf[..n].iter_mut().enumerate() {
            *v = self.at(i);
        }
        let (a, b) = buf[..n].split_at(at as usize);
        (Some(Self::leaf(a)), Some(Self::leaf(b)))
    }
    fn resize(
        self: &Arc<Self>,
        ordinal: u32,
        delta: isize,
        line_delta: isize,
        meta: Option<&Block>,
    ) -> Arc<Self> {
        if let Body::Pair(l, r) = &self.body {
            if ordinal < l.sum.blocks {
                return Self::pair(l.resize(ordinal, delta, line_delta, meta), r.clone());
            }
            return Self::pair(
                l.clone(),
                r.resize(ordinal - l.sum.blocks, delta, line_delta, meta),
            );
        }
        let mut buf = [Span::default(); LEAF];
        let n = self.sum.blocks as usize;
        for (i, v) in buf[..n].iter_mut().enumerate() {
            *v = self.at(i);
        }
        let cur = &mut buf[ordinal as usize];
        cur.bytes = (cur.bytes as usize).saturating_add_signed(delta) as u32;
        cur.lines = (cur.lines as usize).saturating_add_signed(line_delta) as u32;
        if let Some(updated) = meta {
            cur.item.links = updated.inline_links;
            cur.item.deps = updated.dependencies;
            cur.item.enter = updated.incoming;
            cur.item.exit = updated.outgoing;
        }
        cur.item.rev = cur.item.rev.wrapping_add(1);
        Self::leaf(&buf[..n])
    }
}
fn concat(a: Link, b: Link) -> Link {
    match (a, b) {
        (Some(l), Some(r)) => Some(Node::join(l, r)),
        (a, b) => a.or(b),
    }
}

#[derive(Default, Clone)]
pub struct BlockIndex(Link);
impl BlockIndex {
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |n| n.sum.blocks as usize)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
    pub fn storage_bytes(&self) -> usize {
        self.0.as_ref().map_or(0, |n| n.allocation)
    }
    pub fn line(&self, n: usize) -> Option<Block> {
        self.find(n, |s| s.lines)
    }
    pub fn get(&self, n: usize) -> Option<Block> {
        self.find(n, |s| s.blocks)
    }
    fn find(&self, n: usize, at: fn(Sum) -> u32) -> Option<Block> {
        let mut node = self.0.as_deref()?;
        let mut pos = Sum::default();
        if n >= at(node.sum) as usize {
            return None;
        }
        while let Body::Pair(left, right) = &node.body {
            if n < (at(pos) + at(left.sum)) as usize {
                node = left
            } else {
                pos = pos + left.sum;
                node = right
            }
        }
        for i in 0..node.sum.blocks as usize {
            let entry = node.at(i);
            let after = pos + entry.measure();
            if n < (at(after) as usize) {
                let e = entry.item;
                return Some(Block {
                    id: e.id,
                    kind: e.kind,
                    incoming: e.enter,
                    outgoing: e.exit,
                    dependencies: e.deps,
                    inline_links: e.links,
                    revision: e.rev,
                    source: pos.bytes as usize..after.bytes as usize,
                    lines: pos.lines as usize..after.lines as usize,
                    ordinal: pos.blocks as usize,
                });
            }
            pos = after;
        }
        None
    }
    pub fn resized(&self, ordinal: usize, bytes: isize) -> Self {
        self.resized_lines(ordinal, bytes, 0)
    }
    pub fn resized_lines(&self, ordinal: usize, bytes: isize, lines: isize) -> Self {
        Self(
            self.0
                .as_ref()
                .map(|root| root.resize(ordinal as u32, bytes, lines, None)),
        )
    }
    /// Keep the identity and revision chain, but refresh semantic flags when
    /// an edit adds or removes the final dependency of this container.
    pub fn revised(&self, ordinal: usize, bytes: isize, lines: isize, meta: &Block) -> Self {
        Self(
            self.0
                .as_ref()
                .map(|root| root.resize(ordinal as u32, bytes, lines, Some(meta))),
        )
    }
    pub fn splice(&self, ordinals: Range<usize>, other: Self) -> Self {
        let Some(root) = &self.0 else { return other };
        let (left, t) = root.split(ordinals.start as u32);
        let right = t.and_then(|n| n.split(ordinals.len() as u32).1);
        Self(concat(concat(left, other.0), right))
    }
}
#[derive(Default)]
pub struct Builder {
    leaves: Vec<Arc<Node>>,
    tail: Vec<Span>,
    pending: Option<(u32, u32, Item)>,
}
impl Builder {
    fn flush(&mut self) {
        if !self.tail.is_empty() {
            self.leaves.push(Node::leaf(&self.tail));
            self.tail.clear();
        }
    }
    pub fn start(&mut self, byte: usize, line: usize, kind: BlockKind, enter: Checkpoint) {
        if let Some((_, at, _)) = self.pending {
            if at == line as u32 {
                return;
            }
            self.close(byte, line);
        } else if line > 0 && self.leaves.is_empty() && self.tail.is_empty() {
            self.tail.push(Span {
                bytes: byte as u32,
                lines: line as u32,
                ..Span::default()
            });
        }
        let id = BlockId(SEQ.fetch_add(1, Ordering::Relaxed));
        self.pending = Some((
            byte as u32,
            line as u32,
            Item {
                id,
                kind,
                enter,
                ..Item::default()
            },
        ));
    }
    pub fn depend(&mut self, flags: u8) {
        if let Some((_, _, b)) = &mut self.pending {
            if flags & Dependencies::LINK != 0 {
                b.links = b.links.saturating_add(1)
            }
            b.deps.0 |= flags;
        }
    }
    pub fn exit(&mut self, s: Checkpoint) {
        if let Some((_, _, b)) = &mut self.pending {
            b.exit = s;
        }
    }
    fn close(&mut self, end: usize, line: usize) {
        if let Some((start, n, item)) = self.pending.take() {
            if line as u32 > n {
                self.tail.push(Span {
                    item,
                    bytes: end as u32 - start,
                    lines: line as u32 - n,
                });
                if self.tail.len() >= LEAF {
                    self.flush();
                }
            }
        }
    }
    pub fn finish(mut self, bytes: usize, lines: usize) -> BlockIndex {
        self.close(bytes, lines);
        if self.leaves.is_empty() && self.tail.is_empty() && lines > 0 {
            self.tail.push(Span {
                lines: lines as u32,
                bytes: bytes as u32,
                ..Span::default()
            });
        }
        self.flush();
        fn build(items: &[Arc<Node>]) -> Link {
            match items {
                [] => None,
                [only] => Some(only.clone()),
                _ => {
                    let (a, b) = items.split_at(items.len() / 2);
                    Some(Node::pair(build(a)?, build(b)?))
                }
            }
        }
        BlockIndex(build(&self.leaves))
    }
}
#[test]
fn splice_keeps_suffix_identity_and_counts() {
    let mut builder = Builder::default();
    for i in 0..5000 {
        builder.start(5 * i, i, BlockKind::Paragraph, Checkpoint(0));
    }
    let old = builder.finish(25000, 5000);
    let mut idx = old.clone();
    for n in 0..1000 {
        let mut b = Builder::default();
        b.start(0, 0, BlockKind::Quote, Checkpoint(0));
        idx = idx.splice(n..n + 1, b.finish(80000, 3));
    }
    let last = idx.line(6999).unwrap();
    assert_eq!(last.source.end, 80_020_000);
    assert_eq!(last.id, old.get(4999).unwrap().id);
    assert_eq!(old.line(4999).unwrap().source.end, 25000);
    assert!(idx.0.unwrap().depth < 15);
}
