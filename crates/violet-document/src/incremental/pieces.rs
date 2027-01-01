//! A newline can move every following logical line. Retain the immutable rows
//! in their original coordinates and splice small views over them.
use super::*;

const MAX_PIECES: usize = 128;
#[derive(Clone)]
pub(super) struct Piece {
    pub start: usize,
    pub origin: usize,
    pub delta: isize,
    pub rows: Arc<Rows>,
}
impl Piece {
    pub fn local(&self, n: usize) -> usize {
        self.origin + (n - self.start)
    }
}

impl Rows {
    pub(super) fn piece(&self, n: usize) -> Option<&Piece> {
        let pieces = self.1.as_deref()?;
        pieces.get(pieces.partition_point(|p| p.start <= n).checked_sub(1)?)
    }
    pub(super) fn slice_count(&self) -> usize {
        self.1.as_deref().map_or(0, |v| v.len())
    }
    pub(crate) fn splice(
        &self,
        old: Range<usize>,
        orig_len: usize,
        new_len: usize,
        fragment: Rows,
        base: usize,
        delta: isize,
    ) -> Option<Rows> {
        if self.slice_count() >= MAX_PIECES || old.end > orig_len {
            return None;
        }
        let view;
        let current = if let Some(p) = &self.1 {
            &p[..]
        } else {
            view = [Piece {
                start: 0,
                origin: 0,
                delta: 0,
                rows: Arc::new(self.clone()),
            }];
            &view[..]
        };
        let lines = new_len as isize - old.len() as isize;
        let mut out = Vec::with_capacity(current.len() + 2);
        out.extend(current.iter().take_while(|p| p.start < old.start).cloned());
        if new_len != 0 {
            out.push(Piece {
                start: old.start,
                origin: 0,
                delta: base as isize,
                rows: Arc::new(fragment),
            });
        }
        if old.end < orig_len {
            let k = current.partition_point(|p| p.start <= old.end) - 1;
            let piece = &current[k];
            out.push(Piece {
                start: old.start + new_len,
                origin: piece.local(old.end),
                delta: piece.delta + delta,
                rows: piece.rows.clone(),
            });
            for p in &current[k + 1..] {
                out.push(Piece {
                    start: p.start.saturating_add_signed(lines),
                    delta: p.delta + delta,
                    ..p.clone()
                });
            }
        }
        Some(Self(
            Default::default(),
            Some(Arc::new(out)),
            Default::default(),
        ))
    }
    pub(super) fn replace_piece(&mut self, line: usize, row: Option<Row>, delta: isize) {
        let Some(pieces) = &mut self.1 else {
            self.replace(line, row, delta);
            return;
        };
        let pieces = Arc::make_mut(pieces);
        let k = pieces.partition_point(|p| p.start <= line) - 1;
        let piece = &mut pieces[k];
        let n = piece.local(line);
        let local = row.map(|mut row| {
            row.shift(-piece.delta);
            if let Some(t) = &mut row.table {
                let shift = piece.origin as isize - piece.start as isize;
                if shift != 0 {
                    Arc::make_mut(t).lines = shifted(&t.lines, shift);
                }
            }
            row
        });
        Arc::make_mut(&mut piece.rows).replace(n, local, delta);
        for suffix in &mut pieces[k + 1..] {
            suffix.delta += delta;
        }
    }
    pub(super) fn summed(&self, f: fn(&Rows) -> usize) -> usize {
        let Some(pieces) = &self.1 else { return 0 };
        let mut ids = std::collections::HashSet::with_capacity(pieces.len());
        pieces
            .iter()
            .filter(|p| ids.insert(Arc::as_ptr(&p.rows)))
            .map(|p| f(&p.rows))
            .sum()
    }
}
