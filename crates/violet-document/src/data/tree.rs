//! A flat, pre-order directory over syntax nodes. Skip a collapsed subtree with
//! one jump. Labels and values stay in the source buffer, including duplicates.
mod json;
use super::{Format, Issue};
use crate::Document;
use std::ops::Range;
use tree_sitter::Node;
use violet_core::Rope;

const MAX_NODES: usize = 131_072;
const MAX_DEPTH: u8 = 64;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Map,
    List,
    String,
    Number,
    Boolean,
    Null,
    Date,
    Source,
}
impl Kind {
    pub fn group(self) -> bool {
        matches!(self, Self::List | Self::Map)
    }
    pub fn editable(self) -> bool {
        !self.group() && self != Self::Source
    }
}

#[derive(Debug)]
pub struct Entry {
    // When there is no key, key_start is NONE and key_end carries the ordinal.
    key_start: u32,
    key_end: u32,
    start: u32,
    end: u32,
    parent: u32,
    pub next: u32,
    pub children: u32,
    pub depth: u8,
    pub kind: Kind,
}
impl Entry {
    pub fn key(&self) -> Option<Range<usize>> {
        (self.key_start != NONE).then_some(self.key_start as usize..self.key_end as usize)
    }
    pub fn ordinal(&self) -> u32 {
        self.key_end
    }
    pub fn range(&self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
    pub fn parent(&self) -> Option<usize> {
        (self.parent != NONE).then_some(self.parent as usize)
    }
    fn first_byte(&self) -> usize {
        self.key_start.min(self.start) as usize
    }
}

#[derive(Debug)]
pub struct Tree {
    pub(super) format: Format,
    pub entries: Vec<Entry>,
}

fn children(n: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = n.walk();
    let mut first = true;
    std::iter::from_fn(move || {
        loop {
            if first {
                first = false;
                if !cursor.goto_first_child() {
                    return None;
                }
            } else if !cursor.goto_next_sibling() {
                return None;
            }
            let child = cursor.node();
            if child.is_named() && !child.is_extra() && child.kind() != "comment" {
                return Some(child);
            }
        }
    })
}

// YAML syntax has transparent wrappers. Descend only through this closed set.
// Anchors and tags remain untouched when the underlying scalar is changed.
fn unwrap(mut node: Node<'_>) -> Node<'_> {
    while matches!(
        node.kind(),
        "block_node" | "flow_node" | "plain_scalar" | "block_sequence_item" | "document"
    ) {
        let Some(value) = children(node).find(|n| {
            !matches!(
                n.kind(),
                "anchor" | "tag" | "yaml_directive" | "tag_directive" | "reserved_directive"
            )
        }) else {
            break;
        };
        node = value;
    }
    node
}

fn kind(node: Node<'_>) -> Kind {
    match node.kind() {
        "object"
        | "inline_table"
        | "table"
        | "table_array_element"
        | "block_mapping"
        | "flow_mapping" => Kind::Map,
        "array" | "block_sequence" | "flow_sequence" => Kind::List,
        "string" | "string_scalar" | "single_quote_scalar" | "double_quote_scalar" => Kind::String,
        "number" | "integer" | "float" | "integer_scalar" | "float_scalar" => Kind::Number,
        "true" | "false" | "boolean" | "boolean_scalar" => Kind::Boolean,
        "null" | "null_scalar" => Kind::Null,
        "timestamp_scalar" | "local_date" | "local_time" | "local_date_time"
        | "offset_date_time" => Kind::Date,
        _ => Kind::Source,
    }
}

impl Tree {
    pub(super) fn locate(&self, pos: usize) -> usize {
        // A YAML mapping and its first key can start at the same byte. A
        // selection at the group's own value must still address the parent.
        let exact = self.entries.partition_point(|n| (n.start as usize) < pos);
        if self
            .entries
            .get(exact)
            .is_some_and(|n| n.start as usize == pos)
        {
            return exact;
        }
        self.entries
            .partition_point(|n| n.first_byte() <= pos)
            .saturating_sub(1)
    }

    pub(super) fn parse(
        format: Format,
        root: Node<'_>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, Issue> {
        if root.has_error() {
            let mut node = root;
            while let Some(bad) = children(node).find(|n| n.has_error()) {
                node = bad;
            }
            return Err(Issue::Invalid(node.start_byte()));
        }
        let mut tree = Self {
            format,
            entries: Vec::new(),
        };
        for (ix, n) in children(root).enumerate() {
            tree.visit(n, 0, NONE, ix as u32, cancelled)?;
        }
        if tree.entries.is_empty() {
            return Err(Issue::Empty);
        }
        tree.entries.shrink_to_fit();
        Ok(tree)
    }

    fn visit(
        &mut self,
        node: Node<'_>,
        depth: u8,
        parent: u32,
        ordinal: u32,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(), Issue> {
        if depth > MAX_DEPTH || self.entries.len() >= MAX_NODES {
            return Err(Issue::Limit);
        }
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        let (key, value) = match node.kind() {
            "pair" if self.format == Format::Toml => {
                let mut parts = children(node);
                (parts.next(), parts.next())
            }
            "pair" | "block_mapping_pair" | "flow_pair" => (
                node.child_by_field_name("key"),
                node.child_by_field_name("value"),
            ),
            "table" | "table_array_element" => (children(node).next(), Some(node)),
            _ => (None, Some(node)),
        };
        let value = value.map(unwrap);
        let form = value.map_or(Kind::Source, kind);
        let range = value.map_or(node.end_byte()..node.end_byte(), |v| v.byte_range());
        let index = self.entries.len();
        self.entries.push(Entry {
            key_start: key.map_or(NONE, |n| n.start_byte() as u32),
            key_end: key.map_or(ordinal, |n| n.end_byte() as u32),
            start: range.start as u32,
            end: range.end as u32,
            depth,
            kind: form,
            parent,
            children: 0,
            next: 0,
        });
        if let Some(group) = value.filter(|_| form.group()) {
            let section = matches!(group.kind(), "table" | "table_array_element");
            for child in children(group).filter(|n| !section || n.kind() == "pair") {
                let seq = self.entries[index].children;
                self.visit(child, depth + 1, index as u32, seq, cancelled)?;
                self.entries[index].children += 1;
            }
        }
        self.entries[index].next = self.entries.len() as u32;
        Ok(())
    }
}

/// Bound the transient syntax tree as well as the final projection. Dense
/// collections of tiny tokens cost much more than their source file.
pub(super) fn within_budget(text: &Rope, cancelled: &impl Fn() -> bool) -> bool {
    if text.len_bytes() > 2 << 20 || text.len_lines() > MAX_NODES {
        return false;
    }
    if text.len_bytes() <= MAX_NODES {
        return true;
    }
    let mut separators = 0;
    for chunk in text.chunks() {
        if cancelled() {
            return false;
        }
        separators += chunk
            .as_bytes()
            .iter()
            .filter(|&&b| matches!(b, b',' | b':' | b'=' | b'[' | b'{' | b'\n'))
            .count();
        if separators > MAX_NODES {
            return false;
        }
    }
    true
}

pub(super) fn valid_scalar(format: Format, value: &str) -> bool {
    if value.trim() != value || value.is_empty() {
        return false;
    }
    let (lang, prefix) = match format {
        Format::Toml => ("toml", "k = "),
        Format::Yaml => ("yaml", "k: "),
        _ => {
            return !value.starts_with(['{', '['])
                && serde_json::from_str::<serde::de::IgnoredAny>(value).is_ok();
        }
    };
    let input = Rope::from_str(&format!("{prefix}{value}"));
    let probe = Document::code(lang, &input, None, || false);
    let Some(syntax) = probe.syntax.as_ref() else {
        return false;
    };
    let Ok(tree) = Tree::parse(format, syntax.tree.root_node(), &|| false) else {
        return false;
    };
    let Some(last) = tree.entries.last() else {
        return false;
    };
    if !last.kind.editable() || last.range() != (prefix.len()..input.len_bytes()) {
        return false;
    }
    // A plain YAML scalar in a block context may be a sequence of items inside
    // flow brackets. Accept only forms safe in both contexts.
    if format == Format::Yaml
        && !value.starts_with(['"', '\''])
        && value.contains([',', '[', ']', '{', '}'])
    {
        return false;
    }
    true
}
