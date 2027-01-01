//! Immutable code results are relative to the fence body. A worker retains
//! at most one editable syntax tree, and a bounded set of finalized spans.
use super::*;
use std::{cell::RefCell, collections::VecDeque};
const CACHE: usize = 1 << 20;
struct Entry {
    grammar: &'static Grammar,
    fingerprint: blake3::Hash,
    text: Box<str>,
    styles: Arc<[Span]>,
}
impl Entry {
    fn size(&self) -> usize {
        size_of::<Self>() + self.text.len() + size_of_val(&*self.styles)
    }
}
struct Recent {
    language: &'static Grammar,
    text: Box<str>,
    tree: Tree,
}
#[derive(Default)]
struct State {
    entries: VecDeque<Entry>,
    bytes: usize,
    prior: Option<Recent>,
}
thread_local! {static CACHE_STATE:RefCell<State>=RefCell::default();}
fn point_at(s: &str, pos: usize) -> Point {
    let a = &s.as_bytes()[..pos];
    Point::new(
        a.iter().filter(|b| **b == 10).count(),
        a.iter()
            .rposition(|b| *b == 10)
            .map_or(pos, |i| pos - i - 1),
    )
}
fn advance(old: &Recent, new: &str) -> Option<Tree> {
    let prev = old.text.as_ref();
    let left = prev
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let left = new.floor_char_boundary(left);
    let mut right = prev.as_bytes()[left..]
        .iter()
        .rev()
        .zip(new.as_bytes()[left..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while !prev.is_char_boundary(prev.len() - right) || !new.is_char_boundary(new.len() - right) {
        right -= 1
    }
    if left + right < new.len().max(prev.len()) / 2 {
        return None;
    }
    let mut tree = old.tree.clone();
    tree.edit(&InputEdit {
        start_byte: left,
        old_end_byte: prev.len() - right,
        new_end_byte: new.len() - right,
        start_position: point_at(new, left),
        old_end_position: point_at(prev, prev.len() - right),
        new_end_position: point_at(new, new.len() - right),
    });
    Some(tree)
}
pub(crate) fn paint(
    language: &str,
    text: &str,
    stop: &impl Fn() -> bool,
    work: &mut usize,
) -> Option<Arc<[Span]>> {
    let g = grammar(language)?;
    let fingerprint = blake3::hash(text.as_bytes());
    CACHE_STATE.with(|slot| {
        let mut cache = slot.borrow_mut();
        if let Some(i) = cache.entries.iter().position(|e| {
            std::ptr::eq(g, e.grammar) && e.fingerprint == fingerprint && *e.text == *text
        }) {
            let entry = cache.entries.remove(i)?;
            let result = entry.styles.clone();
            cache.entries.push_front(entry);
            return Some(result);
        }
        *work += text.len();
        let edited = cache
            .prior
            .as_ref()
            .filter(|r| std::ptr::eq(r.language, g))
            .and_then(|r| advance(r, text));
        let input: RopeSlice<'_> = text.into();
        let tree = parse(g, input, edited.as_ref(), stop)?;
        let styles: Arc<[Span]> = query(g, input, tree.root_node(), stop)?.into();
        if !stop() && text.len() <= 32768 && tree.root_node().descendant_count() <= 4096 {
            cache.prior = Some(Recent {
                language: g,
                text: text.into(),
                tree,
            });
        }
        let entry = Entry {
            grammar: g,
            fingerprint,
            text: text.into(),
            styles: styles.clone(),
        };
        let cost = entry.size();
        if cost <= CACHE {
            while cache.bytes + cost > CACHE || cache.entries.len() >= 128 {
                let old = cache.entries.pop_back()?;
                cache.bytes -= old.size();
            }
            cache.bytes += cost;
            cache.entries.push_front(entry);
        }
        Some(styles)
    })
}
#[test]
fn relative_highlights_are_shared_but_recomputed_for_changed_content() {
    let mut work = 0;
    let old = "fn alpha(){ let x = 1; }\n";
    let text = "fn alpha(){ let x = 12; }\n";
    let a = paint("rust", old, &|| false, &mut work).unwrap();
    let b = paint("rust", old, &|| false, &mut work).unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(work, old.len());
    let c = paint("rust", text, &|| false, &mut work).unwrap();
    let (_, expected) = super::highlight("rust", text.into(), &|| false).unwrap();
    assert_eq!(&*c, &expected);
    assert_eq!(work, old.len() + text.len());
}
