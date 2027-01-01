//! Map paragraph offsets to source bytes. An end at a continuation boundary
//! belongs to the previous line, a start there belongs to the next one.
use super::*;

#[derive(Clone, Copy)]
struct Segment {
    start: u32,
    origin: u32,
}
#[derive(Default)]
pub(super) struct Text<'a> {
    pub value: Cow<'a, str>,
    pub cell: bool,
    origin: usize,
    map: Vec<Segment>,
}
impl<'a> Text<'a> {
    pub fn flat_text(value: Cow<'a, str>, origin: usize, cell: bool) -> Self {
        Self {
            value,
            origin,
            cell,
            map: Vec::new(),
        }
    }
    pub fn new(src: &Source<'a>, lines: &[Line], cell: bool) -> Self {
        let first = lines[0].content(src).0;
        let origin = first.a as usize;
        let mut map = Vec::new();
        let last = lines.last().unwrap().z as usize;
        // A newline is verbatim text. Only deleted container prefixes need
        // a coordinate jump. The original bytes are borrowable between jumps.
        let mut cursor = origin;
        let mut stitched = String::new();
        for pair in lines.windows(2) {
            let next = pair[1].a;
            if next == pair[0].after {
                continue;
            }
            if map.is_empty() {
                map.push(Segment {
                    start: 0,
                    origin: first.a,
                });
                stitched.reserve((last - origin).min(32768));
            }
            src.append(&mut stitched, cursor..pair[0].after as usize);
            cursor = next as usize;
            map.push(Segment {
                start: stitched.len() as u32,
                origin: next,
            });
        }
        let mut value = if map.is_empty() {
            src.get(origin, last)
        } else {
            src.append(&mut stitched, cursor..last);
            Cow::Owned(stitched)
        };
        let z = value.trim_end_matches(source::spaces).len();
        match &mut value {
            Cow::Borrowed(raw) => *raw = &raw[..z],
            Cow::Owned(raw) => raw.truncate(z),
        }
        // A backslash immediately before a table pipe belongs to the grid,
        // including in code spans and link destinations.
        if cell && value.contains("\\|") {
            let mut literal = String::with_capacity(value.len());
            map.push(Segment {
                start: 0,
                origin: first.a,
            });
            let mut a = 0;
            for (i, _) in value.match_indices("\\|") {
                literal.push_str(&value[a..i]);
                map.push(Segment {
                    start: literal.len() as u32,
                    origin: first.a + i as u32 + 1,
                });
                a = i + 1;
            }
            literal.push_str(&value[a..]);
            value = Cow::Owned(literal);
        }
        Self {
            value,
            cell,
            origin,
            map,
        }
    }
    pub fn flat(&self) -> bool {
        self.map.is_empty()
    }
    pub fn pieces(&self, a: usize, z: usize) -> impl Iterator<Item = usize> + '_ {
        let first = self.map.partition_point(|s| s.start as usize <= a);
        self.map[first..]
            .iter()
            .map(|s| s.start as usize)
            .take_while(move |&start| start < z)
            .chain(std::iter::once(z))
    }
    pub fn locate(&self, at: usize) -> usize {
        if self.map.is_empty() {
            return self.origin + at;
        }
        let p = self.map.partition_point(|v| v.start as usize <= at);
        let seg = self.map[p - 1];
        seg.origin as usize + at - seg.start as usize
    }
    #[inline]
    pub fn range(&self, r: Range<usize>) -> Range<usize> {
        if self.map.is_empty() {
            return self.origin + r.start..self.origin + r.end;
        }
        let next = self.map.partition_point(|s| s.start as usize <= r.start);
        let seg = self.map[next - 1];
        let a = seg.origin as usize + r.start - seg.start as usize;
        if self.map.get(next).is_none_or(|s| s.start as usize >= r.end) {
            return a..a + r.len();
        }
        let crossed = self.map[next..].partition_point(|s| (s.start as usize) < r.end);
        let final_seg = self.map[next + crossed - 1];
        a..final_seg.origin as usize + r.end - final_seg.start as usize
    }
    pub fn part(&self, r: Range<usize>) -> Cow<'a, str> {
        source::subset(&self.value, r)
    }
}
