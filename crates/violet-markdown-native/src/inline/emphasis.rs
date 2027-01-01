//! Resolve runs in one inline scope. Event slots already have their source
//! coordinates. Enclosing emphasis is filled from the inside out.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Run {
    mark: u8,
    open: bool,
    close: bool,
    // Longer runs are unconditionally literal (see run below).
    original: u16,
    left: u16,
    pub(super) slot: usize,
}
impl Run {
    fn accepts(self, v: Self) -> bool {
        if self.mark != v.mark {
            return false;
        }
        if self.mark == b'~' {
            return self.original == v.original;
        }
        !((self.close || v.open)
            && (v.original + self.original).is_multiple_of(3)
            && !self.original.is_multiple_of(3))
    }
}
fn style(mark: u8, n: usize) -> Tag<'static> {
    if mark == b'~' {
        Tag::Strikethrough
    } else if n == 2 {
        Tag::Strong
    } else {
        Tag::Emphasis
    }
}
fn flanking(left: Option<char>, right: Option<char>) -> bool {
    right.is_some_and(|r| {
        !r.is_whitespace()
            && (!unicode::punctuation(r)
                || left.is_none_or(|l| l.is_whitespace() || unicode::punctuation(l)))
    })
}
impl<'a> Inline<'a, '_> {
    pub(super) fn run(&mut self, a: usize) -> usize {
        let t = self.text.value.as_ref();
        let mark = t.as_bytes()[a];
        let n = t.as_bytes()[a..].iter().take_while(|&&v| v == mark).count();
        let z = a + n;
        let before = t[..a].chars().next_back();
        let after = t[z..].chars().next();
        let (l, r) = (flanking(before, after), flanking(after, before));
        let (open, close) = match mark {
            b'_' => (
                l && (!r || before.is_some_and(unicode::punctuation)),
                r && (!l || after.is_some_and(unicode::punctuation)),
            ),
            b'~' if n == 1 => (
                l && (!r || before.is_some_and(unicode::punctuation)),
                (r && (!l || after.is_some_and(unicode::punctuation))) || before == Some('~'),
            ),
            b'~' if n == 2 => (
                after.is_some_and(|c| !c.is_whitespace()),
                r || before == Some('~'),
            ),
            b'~' if n > 2 => (false, false),
            _ => (l, r),
        };
        if n > 2048 || (!open && !close && mark != b'*') {
            self.plain(a, z);
            return z;
        }
        if open || close {
            self.runs.push(Run {
                mark,
                open,
                close,
                original: n as u16,
                left: n as u16,
                slot: self.out.len(),
            })
        }
        let literal = match mark {
            b'*' => "*",
            b'~' => "~",
            _ => "_",
        };
        let pos = self.text.locate(a);
        for i in 0..n {
            self.out.push(
                (Event::Text(Cow::Borrowed(literal)), pos + i..pos + i + 1),
                true,
            )
        }
        z
    }
    // Sufficient, deliberately conservative proof of an empty delimiter
    // stack. Each isolated pair consumes both runs in full, so the next
    // pair starts with an empty stack and zero search floors.
    pub(super) fn sealed(&self) -> bool {
        let (pairs, tail) = self.runs.as_chunks::<2>();
        tail.is_empty()
            && pairs.iter().all(|&[left, right]| {
                left.open
                    && right.close
                    && left.left <= 2
                    && left.left == right.left
                    && left.accepts(right)
            })
    }

    pub(super) fn no_partner(&mut self, at: usize) -> bool {
        let mut depth = 0;
        let mut marks = [0usize; 16];
        for (idx, item) in self.runs.iter().enumerate() {
            if item.close && depth > 0 {
                let left = self.runs[marks[depth - 1]];
                if left.left != item.left || !left.accepts(*item) {
                    return self.runs.iter().filter(|r| r.open).all(|r| {
                        !self
                            .future
                            .remains(self.text.value.as_bytes(), at, r.mark, self.stop)
                    });
                }
                depth -= 1;
            } else if item.open {
                if depth == marks.len() {
                    return false;
                }
                marks[depth] = idx;
                depth += 1;
            }
        }
        marks[..depth].iter().all(|&j| {
            !self
                .future
                .remains(self.text.value.as_bytes(), at, self.runs[j].mark, self.stop)
        })
    }

    pub(super) fn pair(&mut self, from: usize) {
        // A lone opener has no possible partner. An isolated matching
        // pair does not need the search floors used by the nested case.
        if self.runs.len() <= from + 1 {
            self.runs.truncate(from);
            return;
        }
        if let [left, right] = self.runs[from..]
            && left.open
            && right.close
            && left.accepts(right)
            && left.left == right.left
            && left.left <= 2
        {
            let n = left.left;
            self.bind(left.slot, right.slot, usize::from(n), right.mark);
            self.runs.truncate(from);
            return;
        }
        let mut top = from;
        // If no match exists for a given flank and run length modulo 3,
        // later closers need not search the same stack prefix again.
        let mut floor = [from; 18];
        let mut strikes = from;
        for i in from..self.runs.len() {
            let mut cur = self.runs[i];
            if cur.close {
                let base = match cur.mark {
                    b'*' => 0,
                    b'_' => 6,
                    _ => 12,
                };
                let key = base + 3 * usize::from(cur.open) + usize::from(cur.original % 3);
                while cur.left > 0 && top > from {
                    let mut low = floor[key].min(top);
                    if cur.mark == b'~' {
                        low = low.max(strikes)
                    }
                    let Some(pos) = (low..top).rev().find(|&k| self.runs[k].accepts(cur)) else {
                        if cur.mark == b'~' {
                            strikes = top;
                        }
                        floor[key] = top;
                        break;
                    };
                    let left = self.runs[pos];
                    let n = 2.min(left.left).min(cur.left);
                    let a = left.slot + usize::from(left.left - n);
                    let b = cur.slot + usize::from(cur.original - cur.left);
                    self.bind(a, b, usize::from(n), cur.mark);
                    self.runs[pos].left -= n;
                    cur.left -= n;
                    top = pos + usize::from(left.left > n);
                    strikes = strikes.min(top);
                    for f in &mut floor {
                        *f = (*f).min(top)
                    }
                }
            }
            if cur.open && cur.left > 0 {
                cur.slot += usize::from(cur.original - cur.left);
                self.runs[top] = cur;
                top += 1;
            }
        }
        self.runs.truncate(from)
    }
    // Only the sole outstanding simple opener can own a unique EOF closer.
    // Length one and two matching pairs always pass the rule of three.
    pub(super) fn single_opener(&self) -> Option<(usize, u8, usize, Tag<'static>)> {
        let [run] = self.runs.as_slice() else {
            return None;
        };
        let n = usize::from(run.original);
        (run.open && n <= 2).then(|| (run.slot, run.mark, n, style(run.mark, n)))
    }
    fn bind(&mut self, a: usize, b: usize, n: usize, mark: u8) {
        let span = self.out.range(a).start..self.out.range(b + n - 1).end;
        let tag = style(mark, n);
        self.out.set(b, (Event::End(tag.end()), span.clone()));
        self.out.set(a, (Event::Start(tag), span));
        if n == 2 {
            self.out.set(a + 1, empty());
            self.out.set(b + 1, empty())
        }
    }
}
