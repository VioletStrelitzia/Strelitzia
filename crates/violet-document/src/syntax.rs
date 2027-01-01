use super::{Document, Ink, Pending, Span};
pub(super) mod fences;
mod typing;
use std::{
    ops::ControlFlow,
    sync::{Arc, LazyLock},
};
use tree_sitter::{
    InputEdit, Language, Node, ParseOptions, Parser, Point, Query, QueryCursor, QueryCursorOptions,
    StreamingIterator, Tree,
};
use violet_core::{Rope, RopeSlice};
struct Grammar {
    language: Language,
    query: Query,
    inks: Vec<Option<Ink>>,
}
fn capture_ink(name: &str) -> Option<Ink> {
    Some(match name.split('.').next()? {
        "keyword" | "operator" | "attribute" => Ink::Keyword,
        "string" | "character" => Ink::Literal,
        "number" | "constant" | "boolean" => Ink::Number,
        "function" | "constructor" => Ink::Function,
        "type" | "module" => Ink::Type,
        "comment" => Ink::Comment,
        "property" => Ink::Link,
        _ => return None,
    })
}
pub fn supported(lang: &str) -> bool {
    matches!(
        lang,
        "py" | "python"
            | "c"
            | "h"
            | "cpp"
            | "c++"
            | "cc"
            | "cxx"
            | "hpp"
            | "rs"
            | "rust"
            | "sh"
            | "bash"
            | "shell"
            | "json"
            | "yaml"
            | "yml"
            | "toml"
            | "tex"
            | "latex"
    )
}
fn grammar(ext: &str) -> Option<&'static Grammar> {
    macro_rules! lang {
        ($lib:ident,$query:ident) => {
            lang!($lib, $lib::$query)
        };
        ($lib:ident,$query:expr) => {{
            static G: LazyLock<Option<Grammar>> = LazyLock::new(|| {
                let language = $lib::LANGUAGE.into();
                let query = Query::new(&language, $query).ok()?;
                let inks = query
                    .capture_names()
                    .iter()
                    .map(|name| capture_ink(name))
                    .collect();
                Some(Grammar {
                    language,
                    query,
                    inks,
                })
            });
            G.as_ref()
        }};
    }
    match ext {
        "py" | "python" => lang!(tree_sitter_python, HIGHLIGHTS_QUERY),
        "c" | "h" => lang!(tree_sitter_c, HIGHLIGHT_QUERY),
        "cpp" | "c++" | "cc" | "cxx" | "hpp" => lang!(tree_sitter_cpp, HIGHLIGHT_QUERY),
        "rs" | "rust" => lang!(tree_sitter_rust, HIGHLIGHTS_QUERY),
        "sh" | "bash" | "shell" => lang!(tree_sitter_bash, HIGHLIGHT_QUERY),
        "json" => lang!(tree_sitter_json, HIGHLIGHTS_QUERY),
        "yaml" | "yml" => lang!(tree_sitter_yaml, HIGHLIGHTS_QUERY),
        "toml" => lang!(tree_sitter_toml_ng, HIGHLIGHTS_QUERY),
        "tex" | "latex" => lang!(
            tree_sitter_latex,
            r#"
            [(line_comment) (block_comment)] @comment
            (command_name) @function
            (_ command: _ @keyword)
            [(path) (uri)] @string
            [(inline_formula) (displayed_equation)] @number
        "#
        ),
        _ => None,
    }
}
pub(super) struct Syntax {
    source: Rope,
    pub(super) tree: Tree,
    first_error: Option<usize>,
}
fn point(text: &Rope, byte: usize) -> Point {
    let row = text.byte_to_line(byte);
    Point::new(row, byte - text.line_to_byte(row))
}
impl Syntax {
    fn edited_tree(&self, text: &Rope, pending: &Pending) -> Option<Tree> {
        let (start_byte, suffix) = pending.unchanged?;
        let old_end_byte = self.source.len_bytes().checked_sub(suffix)?;
        let new_end_byte = text.len_bytes().checked_sub(suffix)?;
        if start_byte > old_end_byte || start_byte > new_end_byte {
            return None;
        }
        let start_position = point(&self.source, start_byte);
        let new_end_position = point(text, new_end_byte);
        // Ropey recognizes extra Unicode line breaks. Tree-sitter only counts LF.
        if self.tree.root_node().end_position().row + 1 != self.source.len_lines()
            || start_position != point(text, start_byte)
            || new_end_byte - start_byte > 65536
            || new_end_position.row - start_position.row
                != text
                    .byte_slice(start_byte..new_end_byte)
                    .bytes()
                    .filter(|&b| b == b'\n')
                    .count()
        {
            return None;
        }
        let mut tree = self.tree.clone();
        tree.edit(&InputEdit {
            start_byte,
            old_end_byte,
            new_end_byte,
            start_position,
            old_end_position: point(&self.source, old_end_byte),
            new_end_position,
        });
        Some(tree)
    }
}

#[cfg(test)]
pub(super) fn highlight(
    lang: &str,
    text: RopeSlice<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Option<(Tree, Vec<Span>)> {
    let grammar = grammar(lang)?;
    let tree = parse(grammar, text, None, cancelled)?;
    let colors = query(grammar, text, tree.root_node(), cancelled)?;
    Some((tree, colors))
}

fn parse(
    g: &Grammar,
    text: RopeSlice<'_>,
    prior: Option<&Tree>,
    cancelled: &dyn Fn() -> bool,
) -> Option<Tree> {
    if cancelled() {
        return None;
    }
    let mut parser = Parser::new();
    parser.set_language(&g.language).ok()?;
    let check = || {
        if cancelled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    parser.parse_with_options(
        &mut |byte, _| {
            if byte >= text.len_bytes() {
                return &[][..];
            }
            let (chunk, base, ..) = text.chunk_at_byte(byte);
            &chunk.as_bytes()[byte - base..]
        },
        prior,
        Some(ParseOptions::new().progress_callback(&mut |_| check())),
    )
}

fn query(
    g: &Grammar,
    text: RopeSlice<'_>,
    root: Node<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<Span>> {
    let mut colors = vec![];
    let mut cursor = QueryCursor::new();
    let mut progress = |_: &tree_sitter::QueryCursorState| {
        if cancelled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    // Predicates generally sample several adjacent identifiers in one chunk.
    let mut chunk = &[][..];
    let mut base = 0;
    let mut caps = cursor.captures_with_options(
        &g.query,
        root,
        |node: Node<'_>| {
            let range = node.byte_range();
            if range.start < base || range.start >= base + chunk.len() {
                let (source, offset, ..) = text.chunk_at_byte(range.start);
                (chunk, base) = (source.as_bytes(), offset);
            }
            let end = range.end.min(base + chunk.len());
            let first = &chunk[range.start - base..end - base];
            let rest = (end < range.end).then(|| text.byte_slice(end..range.end).chunks());
            std::iter::once(first).chain(rest.into_iter().flatten().map(str::as_bytes))
        },
        QueryCursorOptions::new().progress_callback(&mut progress),
    );
    while let Some((m, i)) = caps.next() {
        let cap = m.captures()[*i];
        let Some(ink) = g.inks[cap.index as usize] else {
            continue;
        };
        let range = cap.node.byte_range();
        if colors
            .last()
            .is_some_and(|s: &Span| s.range.end > range.start)
        {
            continue;
        }
        colors.push(Span { range, ink });
    }
    drop(caps);
    (!cancelled()).then_some(colors)
}

// Only reuse siblings when both trees agree on the enclosing top-level
// construct and no changes escaped it. Text-only edits can have no changed_ranges.
fn local_root<'a>(
    tree: &'a Tree,
    edited: &'a Tree,
    pending: &Pending,
    lang: &str,
) -> Option<Node<'a>> {
    if !matches!(
        lang,
        "py" | "python" | "rs" | "rust" | "c" | "cpp" | "cc" | "cxx" | "hpp" | "h"
    ) || pending.edits.iter().any(|(_, n, _)| *n != 0)
        || tree.root_node().has_error()
        || edited.root_node().has_error()
    {
        return None;
    }
    let (start, suffix) = pending.unchanged?;
    let end = tree.root_node().end_byte().checked_sub(suffix)?;
    let enclosing = |tree: &'a Tree| -> Option<Node<'a>> {
        let root = tree.root_node();
        let mut node = root.descendant_for_byte_range(start.checked_sub(1)?, end + 1)?;
        while node.parent()? != root {
            node = node.parent()?;
        }
        Some(node)
    };
    let node = enclosing(tree)?;
    let old = enclosing(edited)?;
    if old.kind_id() != node.kind_id()
        || old.byte_range() != node.byte_range()
        || old.start_position() != node.start_position()
        || old.end_position() != node.end_position()
        || node
            .prev_sibling()
            .is_some_and(|n| n.end_position().row == node.start_position().row)
        || node
            .next_sibling()
            .is_some_and(|n| n.start_position().row == node.end_position().row)
        || edited
            .changed_ranges(tree)
            .any(|r| r.start_byte < node.start_byte() || r.end_byte > node.end_byte())
    {
        return None;
    }
    Some(node)
}

const MAX_SYMBOLS: usize = 4096;
/// Collect declarations while walking fold nodes. For C/C++ the identifier
/// may sit below several pointer, function and qualified declarators.
fn declaration(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "function_definition" => {
            if let Some(name) = node.child_by_field_name("name") {
                return Some(name);
            }
            let mut d = node.child_by_field_name("declarator")?;
            for _ in 0..12 {
                if matches!(
                    d.kind(),
                    "identifier" | "field_identifier" | "operator_name"
                ) {
                    return Some(d);
                }
                d = d
                    .child_by_field_name("declarator")
                    .or_else(|| d.child_by_field_name("name"))?;
            }
            None
        }
        "class_definition"
        | "function_item"
        | "struct_item"
        | "enum_item"
        | "trait_item"
        | "mod_item"
        | "type_item"
        | "const_item"
        | "static_item"
        | "class_specifier"
        | "struct_specifier"
        | "enum_specifier"
        | "namespace_definition"
        | "macro_definition" => node.child_by_field_name("name"),
        _ => None,
    }
}

impl Document {
    /// A Tree-sitter recovery point, not a compiler diagnostic.
    pub fn syntax_problem(&self) -> Option<usize> {
        self.syntax.as_ref()?.first_error
    }

    // Resolve only once in the file worker. Re-walking the root on every
    // scroll frame is costly if an incomplete expression is near EOF.
    fn first_error(mut item: Node<'_>) -> Option<usize> {
        if !item.has_error() {
            return None;
        }
        while !item.is_error() && !item.is_missing() {
            let mut c = item.walk();
            let Some(next) = item.children(&mut c).find(Node::has_error) else {
                break;
            };
            item = next;
        }
        Some(item.start_byte())
    }

    pub fn code(
        lang: &str,
        text: &Rope,
        previous: Option<(&Self, &Pending)>,
        cancelled: impl Fn() -> bool,
    ) -> Self {
        Self::build_code(lang, text, previous, &cancelled)
    }

    // The callers use several distinct closure types. Keep one parser,
    // capture iterator and incremental merge for all of them.
    fn build_code(
        lang: &str,
        text: &Rope,
        previous: Option<(&Self, &Pending)>,
        cancelled: &dyn Fn() -> bool,
    ) -> Self {
        let Some(grammar) = grammar(lang) else {
            return Self::default();
        };
        let prior = previous.and_then(|(doc, pending)| {
            let syntax = doc.syntax.as_ref()?;
            if *syntax.tree.language() != grammar.language {
                return None;
            }
            syntax.edited_tree(text, pending)
        });
        let Some(tree) = parse(grammar, text.slice(..), prior.as_ref(), cancelled) else {
            return Self::default();
        };
        let local = previous
            .zip(prior.as_ref())
            .and_then(|((doc, pending), edited)| {
                let root = local_root(&tree, edited, pending, lang)?;
                let delta =
                    text.len_bytes() as isize - doc.syntax.as_ref()?.source.len_bytes() as isize;
                Some((root, doc, delta))
            });
        let root = local.map_or(tree.root_node(), |v| v.0);
        let Some(mut colors) = query(grammar, text.slice(..), root, cancelled) else {
            return Self::default();
        };
        let mut folds = std::collections::BTreeMap::new();
        if let Some((_, doc, delta)) = local {
            let end = root.end_byte().saturating_add_signed(-delta);
            let left = doc
                .colors
                .partition_point(|s| s.range.end <= root.start_byte());
            let right = doc.colors.partition_point(|s| s.range.start < end);
            let mut merged = Vec::with_capacity(left + colors.len() + doc.colors.len() - right);
            merged.extend_from_slice(&doc.colors[..left]);
            merged.append(&mut colors);
            merged.extend(doc.colors[right..].iter().map(|s| Span {
                ink: s.ink,
                range: super::shifted(&s.range, delta),
            }));
            colors = merged;
            folds = (*doc.folds).clone();
            folds.retain(|&line, _| {
                line < root.start_position().row || line > root.end_position().row
            });
        }
        let mut doc = Self::default();
        let tex = matches!(lang, "tex" | "latex");
        let symbols = !tex && !matches!(lang, "toml" | "json" | "yaml" | "yml");
        let mut walker = root.walk();
        'visit: loop {
            if cancelled() {
                return Self::default();
            }
            let n = walker.node();
            let a = n.start_position().row;
            let b = n.end_position().row;
            if symbols
                && n.is_named()
                && doc.outline.len() < MAX_SYMBOLS
                && let Some(name) = declaration(n)
                && !name.is_missing()
                && name.end_byte() > name.start_byte()
            {
                let title = text
                    .byte_slice(name.byte_range())
                    .chars()
                    .take(128)
                    .collect();
                Arc::make_mut(&mut doc.outline).push((name.start_position().row, title));
            }
            if tex
                && let Some(level) = ["part", "chapter", "section", "subsection", "subsubsection"]
                    .iter()
                    .position(|&kind| kind == n.kind())
                && let Some(title) = n.child_by_field_name("text")
            {
                let label: String = text
                    .byte_slice(title.byte_range())
                    .chars()
                    .take(256)
                    .collect();
                Arc::make_mut(&mut doc.outline)
                    .push((a, label.trim_matches(['{', '}']).to_owned()));
                doc.rows.row_mut(a).heading = level as u8 + 1;
            }
            if b > a + 1 && (walker.depth() > 0 || local.is_some()) {
                folds.entry(a).or_insert(b);
            }
            if (b > a
                || (symbols
                    && matches!(
                        n.kind(),
                        "module"
                            | "program"
                            | "source_file"
                            | "translation_unit"
                            | "decorated_definition"
                            | "namespace_definition"
                            | "impl_item"
                            | "class_specifier"
                            | "declaration_list"
                            | "field_declaration_list"
                    )))
                && walker.goto_first_child()
            {
                continue;
            }
            while !walker.goto_next_sibling() {
                if !walker.goto_parent() {
                    break 'visit;
                }
            }
        }
        drop(walker);
        if let Some((_, before, _)) = local {
            let start = before
                .outline
                .partition_point(|(row, _)| *row < root.start_position().row);
            let end = before
                .outline
                .partition_point(|(row, _)| *row <= root.end_position().row);
            if before.outline[start..end] == doc.outline[..] || start == MAX_SYMBOLS {
                doc.outline = before.outline.clone();
            } else if before.outline.len() == MAX_SYMBOLS && end - start > doc.outline.len() {
                // A removed symbol can expose a formerly truncated declaration.
                return Self::build_code(lang, text, None, cancelled);
            } else {
                doc.outline = Arc::new(
                    before.outline[..start]
                        .iter()
                        .chain(doc.outline.iter())
                        .chain(&before.outline[end..])
                        .take(MAX_SYMBOLS)
                        .cloned()
                        .collect(),
                );
            }
        }
        Self {
            syntax: Some(Syntax {
                source: text.clone(),
                first_error: Self::first_error(tree.root_node()),
                tree,
            }),
            colors,
            folds: Arc::new(folds),
            ..doc
        }
    }
}
/// A navigation request needs declaration positions, not highlighting, folds,
/// or a retained tree. This uses the same declaration rules as the outline.
pub fn declarations(
    lang: &str,
    text: &Rope,
    stop: impl Fn() -> bool,
) -> Vec<std::ops::Range<usize>> {
    let Some(tree) = grammar(lang).and_then(|g| parse(g, text.slice(..), None, &stop)) else {
        return vec![];
    };
    let mut ranges = vec![];
    let mut cursor = tree.walk();
    loop {
        if stop() || ranges.len() >= MAX_SYMBOLS {
            break;
        }
        let node = cursor.node();
        if let Some(name) = declaration(node)
            && !name.is_missing()
            && name.end_byte() > name.start_byte()
        {
            ranges.push(name.byte_range());
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return ranges;
            }
        }
    }
    ranges
}

impl Document {
    pub fn matching_brackets(&self, t: &Rope, at: usize) -> Option<[usize; 2]> {
        if let Some(syntax) = &self.syntax
            && t.is_instance(&syntax.source)
        {
            for pos in [at, at.saturating_sub(1)] {
                let Some(c) = t.get_byte(pos) else { continue };
                if !b"(){}[]".contains(&c) {
                    continue;
                }
                let node = syntax
                    .tree
                    .root_node()
                    .descendant_for_byte_range(pos, pos + 1)?;
                if node.byte_range() != (pos..pos + 1) || node.is_named() {
                    continue;
                }
                let Some(parent) = node.parent() else {
                    continue;
                };
                let mut walk = parent.walk();
                let mut stack = Vec::new();
                for child in parent.children(&mut walk) {
                    if child.is_named() || child.is_missing() || child.byte_range().len() != 1 {
                        continue;
                    }
                    let byte = t.byte(child.start_byte());
                    if let Some(k) = b"()[]{}".iter().position(|b| *b == byte) {
                        if k % 2 == 0 {
                            stack.push((k, child.start_byte()));
                        } else if let Some((j, start)) = stack.pop()
                            && k == j + 1
                        {
                            let end = child.start_byte();
                            if pos == start {
                                return Some([start, end]);
                            }
                            if pos == end {
                                return Some([end, start]);
                            }
                        }
                    }
                }
            }
            return None;
        }
        violet_core::bracket_pair(t, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grammars() {
        for lang in ["py", "rs", "c", "cpp", "sh", "json", "toml", "yaml", "tex"] {
            assert!(grammar(lang).is_some(), "{lang}");
        }
        let tex = Document::code(
            "tex",
            &Rope::from_str(include_str!("../../../docs/tex/paper.tex")),
            None,
            || false,
        );
        assert_eq!(tex.outline.last(), Some(&(7, "Convergence".into())));
        assert!(!tex.colors.is_empty());
    }
    #[test]
    fn local_highlights_and_folds_match_full_query() {
        for (lang, unit) in [
            ("py", "def run(x):\n    if x:\n        return x + 42\n\n"),
            ("rs", "fn run() {\n    let x = 42;\n}\n"),
            ("cpp", "int run() {\n    return 42;\n}\n"),
        ] {
            for value in ["123", "foo + ", "\"中文\" + ", "\n"] {
                let mut text = Rope::from_str(&unit.repeat(5));
                let before = Document::code(lang, &text, None, || false);
                let at = unit.len() * 2 + unit.find("42").unwrap();
                let lines = text.len_lines();
                text.insert(at, value);
                let mut pending = Pending::default();
                pending.record(
                    &text,
                    lines,
                    &[violet_core::Change {
                        range: at..at,
                        inserted: value.len(),
                    }],
                );
                let edited = before
                    .syntax
                    .as_ref()
                    .unwrap()
                    .edited_tree(&text, &pending)
                    .unwrap();
                let changed = Document::code(lang, &text, Some((&before, &pending)), || false);
                let full = Document::code(lang, &text, None, || false);
                if value == "123" {
                    assert!(
                        local_root(
                            &changed.syntax.as_ref().unwrap().tree,
                            &edited,
                            &pending,
                            lang
                        )
                        .is_some(),
                        "{lang}"
                    );
                }
                assert_eq!(changed.colors, full.colors, "{lang} {value}");
                assert_eq!(changed.folds, full.folds, "{lang} {value}");
            }
        }
    }
    #[test]
    fn incremental_matches_full_parse() {
        let mut text = Rope::from_str(&format!(
            "{}fn main() {{\r\n    let x = 1;\r\n}}\r\n",
            "// 中\n".repeat(300)
        ));
        let previous = Document::code("rs", &text, None, || false);
        let mut pending = Pending::default();
        for (line, value) in [(301, "\tlet word = \"中文\";\n"), (1, "// 😀\n")] {
            let lines = text.len_lines();
            let at = text.line_to_byte(line);
            text.insert(text.byte_to_char(at), value);
            pending.record(
                &text,
                lines,
                &[violet_core::Change {
                    range: at..at,
                    inserted: value.len(),
                }],
            );
        }
        assert!(
            previous
                .syntax
                .as_ref()
                .unwrap()
                .edited_tree(&text, &pending)
                .is_some()
        );
        let updated = Document::code("rs", &text, Some((&previous, &pending)), || false);
        let full = Document::code("rs", &text, None, || false);
        assert_eq!(updated.colors, full.colors);
        assert_eq!(updated.folds, full.folds);
        assert!(!updated.folds.is_empty());
    }
}
