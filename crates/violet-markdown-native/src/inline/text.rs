//! Map paragraph offsets to source bytes. An end at a continuation boundary
//! belongs to the previous line, a start there belongs to the next one.
use super::*;

#[derive(Clone, Copy)]
struct Segment {
    start: usize,
    origin: usize,
}
pub(super) struct Text<'a> {
    pub value: Cow<'a, str>,
    pub cell: bool,
    origin: usize,
    map: Vec<Segment>,
}
impl<'a> Text<'a> {
    pub fn field(value: &'a str, origin: usize) -> Self {
        Self {
            value: Cow::Borrowed(value),
            origin,
            cell: true,
            map: Vec::new(),
        }
    }
    pub fn new(src: &Source<'a>, lines: &[Line], cell: bool, heading: bool) -> Self {
        let first = lines[0].content(src).0;
        let origin = first.a as usize;
        let mut map = Vec::new();
        let mut value = if lines.len() == 1 {
            let raw = first.raw(src);
            let z = if heading {
                raw.len()
            } else {
                raw.trim_end_matches(source::spaces).len()
            };
            if z == raw.len() {
                raw
            } else {
                source::subset(&raw, 0..z)
            }
        } else {
            let mut text =
                String::with_capacity((lines.last().unwrap().z as usize - origin).min(32_768));
            for (n, line) in lines.iter().enumerate() {
                let line = if n == 0 { first } else { *line };
                let s = line.raw(src);
                map.push(Segment {
                    start: text.len(),
                    origin: line.a as usize,
                });
                if n == lines.len() - 1 {
                    text.push_str(s.trim_end_matches(source::spaces))
                } else {
                    text.push_str(&s);
                    text.push_str(&src.get(line.z as usize, line.after as usize));
                }
            }
            Cow::Owned(text)
        };
        // A backslash immediately before a table pipe belongs to the grid,
        // including in code spans and link destinations.
        if cell && value.contains("\\|") {
            let mut literal = String::with_capacity(value.len());
            map.push(Segment { start: 0, origin });
            let mut a = 0;
            for (i, _) in value.match_indices("\\|") {
                literal.push_str(&value[a..i]);
                map.push(Segment {
                    start: literal.len(),
                    origin: origin + i + 1,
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
        self.map
            .iter()
            .filter_map(move |p| (p.start > a && p.start < z).then_some(p.start))
            .chain(std::iter::once(z))
    }
    pub fn locate(&self, at: usize) -> usize {
        if self.map.is_empty() {
            return self.origin + at;
        }
        let p = self.map.partition_point(|v| v.start <= at);
        let seg = self.map[p - 1];
        seg.origin + at - seg.start
    }
    pub fn range(&self, r: Range<usize>) -> Range<usize> {
        if self.map.is_empty() {
            return self.origin + r.start..self.origin + r.end;
        }
        let a = self.locate(r.start);
        let z = if r.is_empty() {
            a
        } else {
            let idx = self.map.partition_point(|v| v.start < r.end) - 1;
            let seg = self.map[idx];
            seg.origin + r.end - seg.start
        };
        a..z
    }
    pub fn part(&self, r: Range<usize>) -> Cow<'a, str> {
        source::subset(&self.value, r)
    }
}
