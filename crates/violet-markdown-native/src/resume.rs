//! Restart an edit that cannot use the independent-line / same-container
//! shortcuts. Rejoin only at a certified old block start in an identical
//! suffix. There is no byte-count based cut through an open container.
use super::*;
use violet_markdown::{Block, BlockIndex, BlockKind, Fallback, LOCAL_BLOCKS, LOCAL_BYTES};
pub struct Resume {
    pub first: Block,
    pub last: Block,
    pub current: Range<usize>,
    pub new_lines: Range<usize>,
}

fn has_definition(s: &Rope, bytes: Range<usize>) -> bool {
    let mut bracket = false;
    for part in s.byte_slice(bytes).chunks() {
        if bracket && part.starts_with(':') || part.contains("]:") {
            return true;
        }
        bracket = part.ends_with(']');
    }
    false
}

fn left_open(text: &Rope, row: usize) -> bool {
    if row == 0 {
        return true;
    }
    if !violet_core::line_range(text, row - 1).is_empty() {
        return false;
    }
    let head = text.line(row);
    if head.len_bytes() > 16384 {
        return false;
    }
    let src: Cow<'_, str> = head.into();
    // A marker or indent could continue the previous loose container.
    !(src.starts_with([' ', '\t', '-', '*', '+', '>', '\r', '\n'])
        || containers::marker(&src).is_some())
}
fn checked(before: usize, after: usize, a: usize) -> Result<usize, Fallback> {
    a.checked_add_signed(after as isize - before as isize)
        .ok_or(Fallback::Boundary)
}
pub fn restart(
    old: &Rope,
    text: &Rope,
    blocks: &BlockIndex,
    prefix: usize,
    suffix: usize,
    stop: &dyn Fn() -> bool,
) -> Result<Resume, Fallback> {
    let common = prefix.checked_add(suffix).ok_or(Fallback::Boundary)?;
    if common > old.len_bytes().min(text.len_bytes()) || stop() {
        return Err(Fallback::Boundary);
    }
    let mut first = blocks
        .line(old.byte_to_line(prefix))
        .ok_or(Fallback::Boundary)?;
    let mut last = blocks
        .line(old.byte_to_line(old.len_bytes() - suffix))
        .ok_or(Fallback::Boundary)?;
    while first.lines.start > 0
        && (!left_open(old, first.lines.start) || !left_open(text, first.lines.start))
    {
        if last.ordinal - first.ordinal >= LOCAL_BLOCKS
            || last.source.end - first.source.start > LOCAL_BYTES
        {
            return Err(Fallback::Budget);
        }
        first = blocks
            .get(first.ordinal.checked_sub(1).ok_or(Fallback::Boundary)?)
            .ok_or(Fallback::Boundary)?;
    }
    let base = first.source.start;
    if first.kind == BlockKind::Blank
        || base > prefix
        || text.line_to_byte(first.lines.start) != base
    {
        return Err(Fallback::Boundary);
    }
    loop {
        if stop() {
            return Err(Fallback::Cancelled);
        }
        let end = checked(old.len_bytes(), text.len_bytes(), last.source.end)?;
        let through = checked(old.len_lines(), text.len_lines(), last.lines.end)?;
        if last.ordinal - first.ordinal >= LOCAL_BLOCKS
            || last.source.end - base > LOCAL_BYTES
            || end.saturating_sub(base) > LOCAL_BYTES
        {
            return Err(Fallback::Budget);
        }
        if end <= base || through <= first.lines.start || through > text.len_lines() {
            return Err(Fallback::Boundary);
        }
        if base == 0 && last.source.end == old.len_bytes() {
            return Err(Fallback::Structure);
        }
        let current = base..end;
        let new_lines = first.lines.start..through;
        if end == text.line_to_byte(through) && end >= text.len_bytes() - suffix {
            if has_definition(old, base..last.source.end) || has_definition(text, current.clone()) {
                return Err(Fallback::Dependencies);
            }
            if atlas::check_exit(text, new_lines.clone(), stop)
                && atlas::check_exit(old, first.lines.start..last.lines.end, stop)
            {
                return Ok(Resume {
                    first,
                    last,
                    current,
                    new_lines,
                });
            }
        }
        last = blocks.get(last.ordinal + 1).ok_or(Fallback::Boundary)?
    }
}
