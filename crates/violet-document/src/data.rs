//! A template chooses a parser and a presentation. All locations refer to byte
//! offsets in the original Rope. The read view never becomes the saved file.
mod csv;
mod excerpt;
pub use excerpt::{Excerpt, matched_text};
mod highlight;
pub(crate) use highlight::JsonSource;
pub mod trajectory;
mod tree;
use super::{Document, Pending};
pub(crate) use csv::encode;
pub use csv::{Table, valid_separator};
use std::ops::Range;
pub use tree::{Entry, Kind, Tree};
use violet_core::Rope;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Delimited(u8),
    Json,
    JsonComments,
    JsonLines,
    Toml,
    Yaml,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Template {
    pub format: Format,
    pub header: bool,
    pub open_as_data: bool,
}

impl Template {
    pub fn builtin(ext: &str) -> Option<Self> {
        let format = match ext {
            "csv" => Format::Delimited(b','),
            "tsv" | "tab" => Format::Delimited(b'\t'),
            "json" | "trajectory" | "trace" => Format::Json,
            "jsonc" => Format::JsonComments,
            "jsonl" | "ndjson" => Format::JsonLines,
            "toml" => Format::Toml,
            "yaml" | "yml" => Format::Yaml,
            _ => return None,
        };
        let table = matches!(format, Format::Delimited(_));
        Some(Self {
            format,
            header: table,
            open_as_data: table,
        })
    }

    pub fn is_table(self) -> bool {
        matches!(self.format, Format::Delimited(_))
    }

    fn language(self) -> Option<&'static str> {
        Some(match self.format {
            Format::Delimited(_) => return None,
            Format::Toml => "toml",
            Format::Yaml => "yaml",
            _ => "json",
        })
    }
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
}

/// Standard spreadsheet column names for unlabelled tables.
pub fn column_label(index: usize) -> String {
    let mut n = index.saturating_add(1);
    let mut out = [0; 16];
    let mut i = out.len();
    while n > 0 {
        i -= 1;
        out[i] = b'A' + ((n - 1) % 26) as u8;
        n = (n - 1) / 26;
    }
    std::str::from_utf8(&out[i..]).unwrap().to_owned()
}
pub use violet_records::Issue;

#[derive(Debug)]
pub enum Model {
    Grid(Table),
    Outline(Tree),
    Timeline(trajectory::Timeline),
}

/// Painting can keep the previous complete frame during a background parse.
/// Edits always resolve against the current, matching revision.
pub struct Snapshot {
    pub source: Rope,
    pub model: Model,
}

pub const EDIT_VALUE_LIMIT: usize = 16 * 1024;

impl Model {
    pub fn rows(&self) -> usize {
        match self {
            Self::Grid(grid) => grid.rows(),
            Self::Outline(tree) => tree.entries.len(),
            Self::Timeline(trace) => trace.events.len(),
        }
    }

    pub fn storage_bytes(&self) -> usize {
        match self {
            Self::Grid(grid) => grid.storage_bytes(),
            Self::Outline(tree) => tree.entries.capacity() * size_of::<Entry>(),
            Self::Timeline(trace) => trace.storage_bytes(),
        }
    }

    pub fn locate(&self, byte: usize) -> Cell {
        match self {
            Self::Grid(grid) => grid.locate(byte),
            Self::Timeline(trace) => Cell {
                row: trace.locate(byte),
                col: 0,
            },
            Self::Outline(tree) => Cell {
                row: tree.locate(byte),
                col: 0,
            },
        }
    }

    pub fn range(&self, cell: Cell) -> Option<Range<usize>> {
        match self {
            Self::Grid(grid) => grid.range(cell),
            Self::Outline(tree) => Some(tree.entries.get(cell.row)?.range()),
            Self::Timeline(trace) => Some(trace.events.get(cell.row)?.range()),
        }
    }

    pub fn value(&self, text: &Rope, cell: Cell) -> Option<String> {
        if let Self::Timeline(t) = self {
            return t.events.get(cell.row)?.value(text);
        }
        let raw = text.get_byte_slice(self.range(cell)?)?.to_string();
        Some(if matches!(self, Self::Grid(_)) {
            csv::decode(&raw)
        } else {
            raw
        })
    }

    // Restrict the single-line editor to bounded, unambiguous values.
    // Block strings, aliases and containers are still editable in source.
    pub fn field(&self, text: &Rope, cell: Cell) -> Option<String> {
        if let Self::Timeline(t) = self {
            return t.events.get(cell.row)?.editable(text);
        }
        if self.range(cell)?.len() > EDIT_VALUE_LIMIT {
            return None;
        }
        if let Self::Outline(tree) = self
            && !tree.entries.get(cell.row)?.kind.editable()
        {
            return None;
        }
        let value = self.value(text, cell)?;
        (!value.contains(['\r', '\n'])).then_some(value)
    }

    pub fn replacement(&self, text: &Rope, cell: Cell, value: &str) -> Option<String> {
        if let Self::Timeline(t) = self {
            return t.events.get(cell.row)?.replacement(text, value);
        }
        if value.len() > EDIT_VALUE_LIMIT || value.contains(['\n', '\r', '\0']) {
            return None;
        }
        let original = self.field(text, cell)?;
        if original == value {
            return Some(text.byte_slice(self.range(cell)?).to_string());
        }
        let result = match self {
            Self::Grid(t) => {
                let raw = text.get_byte_slice(t.range(cell)?)?;
                let quoted =
                    raw.get_byte(0) == Some(b'"') || (value.is_empty() && t.width(cell.row) == 1);
                csv::encode(value, t.separator, quoted)
            }
            Self::Outline(tree) => {
                if !tree::valid_scalar(tree.format, value) {
                    return None;
                }
                value.to_owned()
            }
            Self::Timeline(_) => unreachable!(),
        };
        (result.len() <= EDIT_VALUE_LIMIT).then_some(result)
    }
}

impl Document {
    fn set_data(&mut self, text: &Rope, parsed: Result<Model, Issue>) {
        self.data = Some(Box::new(parsed.map(|model| Snapshot {
            source: text.clone(),
            model,
        })));
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.data.as_deref()?.as_ref().ok()
    }

    /// The normal parse job owns cancellation and generation checks. A second
    /// pane can request a structured projection of the same syntax tree.
    pub fn for_template(
        template: Template,
        text: &Rope,
        previous: Option<(&Self, &Pending)>,
        structured: bool,
        cancelled: impl Fn() -> bool,
    ) -> Self {
        Self::template_view(template, text, previous, structured, &cancelled)
    }
    fn template_view(
        template: Template,
        text: &Rope,
        previous: Option<(&Self, &Pending)>,
        structured: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Self {
        let mut doc = Self::default();
        if let Format::Delimited(sep) = template.format {
            if structured {
                let result = previous
                    .and_then(|(doc, pending)| {
                        Table::update(
                            doc.snapshot()?,
                            pending,
                            text,
                            sep,
                            template.header,
                            cancelled,
                        )
                    })
                    .map_or_else(|| Table::parse(text, sep, template.header, cancelled), Ok);
                doc.set_data(text, result.map(Model::Grid));
            }
            return doc;
        }
        let lang = template.language().unwrap();
        if lang == "json" {
            let mut doc = if text.len_bytes() <= 64 << 10 && template.format == Format::Json {
                Self::code(lang, text, previous, &cancelled)
            } else {
                JsonSource::scan(text, cancelled)
            };
            if structured && !cancelled() {
                doc.set_data(
                    text,
                    Tree::json(template.format, text, cancelled).map(Model::Outline),
                );
            }
            return doc;
        }
        if !tree::within_budget(text, cancelled) {
            if structured {
                doc.data = Some(Box::new(Err(Issue::Limit)));
            }
            return doc;
        }
        doc = Self::code(lang, text, previous, &cancelled);
        if structured && !cancelled() {
            let model = doc
                .syntax
                .as_ref()
                .ok_or(Issue::Invalid(0))
                .and_then(|s| Tree::parse(template.format, s.tree.root_node(), cancelled))
                .map(Model::Outline);
            doc.set_data(text, model);
        }
        // A large syntax tree is far heavier than its highlights and directory.
        // On these files keep only the latter and reparse on the worker.
        if text.len_bytes() > 64 << 10 {
            doc.syntax = None;
        }
        doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet_core::{Buffer, Selection};

    fn view(ext: &str, text: &Rope) -> Result<Model, Issue> {
        let template = Template::builtin(ext).unwrap();
        (*Document::for_template(template, text, None, true, || false)
            .data
            .unwrap())
        .map(|s| s.model)
    }

    #[test]
    fn csv_offsets_round_trip_across_chunks_and_records() {
        let source = format!(
            "分类,说明,数字\r\n{},\"a\"\"b,\r\n你好\",0\r\n,,\n尾,",
            "甲".repeat(560)
        );
        let text = Rope::from_str(&source);
        let model = view("csv", &text).unwrap();
        let Model::Grid(g) = &model else { panic!() };
        assert_eq!((g.rows(), g.columns(), g.width(3)), (4, 3, 2));
        assert_eq!(g.width(4), 0);
        for (row, expected) in [
            vec!["分类", "说明", "数字"],
            vec![&"甲".repeat(560), "a\"b,\r\n你好", "0"],
            vec!["", "", ""],
            vec!["尾", ""],
        ]
        .into_iter()
        .enumerate()
        {
            for (col, field) in expected.into_iter().enumerate() {
                let cell = Cell { row, col };
                let range = model.range(cell).unwrap();
                assert_eq!(model.locate(range.start), cell);
                assert_eq!(model.locate(range.end), cell);
                assert_eq!(model.value(&text, cell).unwrap(), field);
            }
        }
        assert_eq!(model.range(Cell { row: 3, col: 2 }), None);
        assert_eq!(model.field(&text, Cell { row: 1, col: 1 }), None);
        for bad in ["a,\"oops", "\"a\"x,", "bad\"quote"] {
            assert!(matches!(
                view("csv", &Rope::from_str(bad)),
                Err(Issue::Invalid(_))
            ));
        }
        assert!(matches!(view("csv", &Rope::new()), Err(Issue::Empty)));
        assert!(matches!(
            view("csv", &Rope::from_str(&",".repeat(4096))),
            Err(Issue::Limit)
        ));
        let t = Rope::from_str(&",".repeat(4095));
        assert_eq!(
            view("csv", &t).unwrap().range(Cell { row: 0, col: 4095 }),
            Some(4095..4095)
        );
        assert!(matches!(
            Table::parse(&text, b',', true, &|| true),
            Err(Issue::Cancelled)
        ));
    }

    #[test]
    fn edit_changes_one_literal_and_undo_restores_exact_source() {
        for (ext, source, needle, value, replacement, bad) in [
            (
                "csv",
                "a,b\r\n1,abc\r\n",
                "abc",
                "x,\"甲\"",
                "\"x,\"\"甲\"\"\"",
                "line\nbreak",
            ),
            ("tsv", "a\tb\n1\t\"abc\"\n", "\"abc\"", "x", "\"x\"", "\0"),
            (
                "json",
                "{\"a\":[{}, {\"子\": 123}], \"b\":false}\n",
                "123",
                "true",
                "true",
                "1, 2",
            ),
            (
                "jsonc",
                "{ // keep\n\"p\": \"old\"}",
                "\"old\"",
                "\"新\"",
                "\"新\"",
                "unquoted",
            ),
            ("ndjson", "{\"x\":1}\n{\"x\":2}\n", "2", "3", "3", "[]"),
            (
                "toml",
                "[tool.violet]\n# keep\nitems = [1, { text = 'old' }]\n",
                "'old'",
                "'新'",
                "'新'",
                "2 # comment",
            ),
            (
                "yml",
                "list:\n  - name: hello # keep\n    other: true\n",
                "hello",
                "'中,文'",
                "'中,文'",
                "a: b",
            ),
            (
                "yaml",
                "---\nkey: &id 123\nagain: *id\n---\nbar: [true, false]\n",
                "123",
                "456",
                "456",
                "x, y",
            ),
        ] {
            let mut b = Buffer::new(Rope::from_str(source));
            let model = view(ext, b.text()).unwrap();
            let start = source.find(needle).unwrap();
            let cell = model.locate(start);
            let range = model.range(cell).unwrap();
            assert_eq!(range, start..start + needle.len(), "{ext} {model:?}");
            assert!(model.replacement(b.text(), cell, bad).is_none(), "{ext}");
            let next = model.replacement(b.text(), cell, value).unwrap();
            assert_eq!(next, replacement);
            let mut sel = vec![Selection {
                anchor: range.start,
                head: range.end,
            }];
            b.replace(&mut sel, &next);
            assert_eq!(
                b.text().to_string(),
                source.replacen(needle, replacement, 1)
            );
            assert!(view(ext, b.text()).is_ok());
            b.history(&mut sel, false);
            assert_eq!(b.text().to_string(), source);
            assert!(!b.dirty());
        }
    }

    #[test]
    fn structural_limits_and_non_editable_nodes() {
        for (lang, sample) in [
            ("json", "[1,"),
            ("json", "1 2"),
            ("jsonl", "[1,\n2]"),
            ("yaml", "x: ["),
            ("toml", "[x"),
        ] {
            assert!(
                matches!(view(lang, &Rope::from_str(sample)), Err(Issue::Invalid(_))),
                "{lang}"
            );
        }
        for (ext, source, value) in [
            ("yaml", "a: |\n  preserved\n  lines\n", "|"),
            ("toml", "[a]\nb = [1, 2]", "[1"),
            ("yaml", "x: &a 1\ny: *a", "*a"),
        ] {
            let text = Rope::from_str(source);
            let model = view(ext, &text).unwrap();
            assert!(
                model
                    .field(&text, model.locate(source.find(value).unwrap()))
                    .is_none()
            );
        }
        let deep = format!("{}false{}", "[".repeat(66), "]".repeat(66));
        assert!(matches!(
            view("json", &Rope::from_str(&deep)),
            Err(Issue::Limit)
        ));
        let doc = Document::for_template(
            Template::builtin("toml").unwrap(),
            &Rope::from_str("k = 1"),
            None,
            false,
            || false,
        );
        assert!(doc.data.is_none());
        assert!(!doc.colors.is_empty());
    }

    #[test]
    fn csv_checkpoints_preserve_boundaries_for_mixed_row_lengths() {
        let mut expected = Vec::new();
        let mut raw = String::new();
        for row in 0..320 {
            for col in 0..row % 9 + 1 {
                let start = raw.len();
                let field = match (row * 7 + col) % 9 {
                    0 => "a".repeat(126),
                    1 => "b".repeat(127),
                    2 => "c".repeat(128),
                    3 => "\"甲,乙\r\n\"\"quote\"\"\"".into(),
                    4 => "𠀀".repeat(512),
                    _ => String::new(),
                };
                raw.push_str(&field);
                expected.push((Cell { row, col }, start..raw.len()));
                if col < row % 9 {
                    raw.push(',');
                }
            }
            raw.push_str(["\r\n", "\n", "\r"][row % 3]);
        }
        let model = view("csv", &Rope::from_str(&raw)).unwrap();
        for (cell, range) in expected {
            assert_eq!(model.range(cell), Some(range.clone()));
            assert_eq!(model.locate(range.start), cell);
            assert_eq!(model.locate(range.end), cell);
        }
    }

    #[test]
    fn json_reader_respects_boundaries_escapes_comments_and_cancellation() {
        for fragment in [
            r#"{"x":[null,false,true,-1.2e-3]}"#,
            r#""a\u1234\"\\b""#,
            "true",
            "{\"dup\":1,\"dup\":2}",
            "nullx",
            "true false",
            r#""a\u123""#,
            r#""a\z""#,
            r#"[2,]"#,
            r#"{3:0}"#,
            "[/**/null]",
            "1.",
            "1e",
            "-.1",
            "00",
            "4e+10",
            "[1,2e-2]",
            "[+1]",
            "[1.0e-1e2]",
            "{\"a\": 1,}",
        ] {
            let valid = serde_json::from_str::<serde::de::IgnoredAny>(fragment).is_ok();
            for padding in [0, 982, 983, 984, 985, 986, 987, 2049] {
                let s = format!("{}{}", " ".repeat(padding), fragment);
                let parsed = Tree::json(Format::Json, &Rope::from_str(&s), &|| false);
                assert_eq!(parsed.is_ok(), valid, "{fragment} at {padding}");
                if let Ok(tree) = parsed {
                    for (i, e) in tree.entries.iter().enumerate() {
                        assert_eq!(tree.locate(e.range().start), i);
                        assert!(
                            serde_json::from_str::<serde::de::IgnoredAny>(&s[e.range()]).is_ok()
                        );
                    }
                }
            }
        }
        let jsonc = Rope::from_str("{ /* pre */ \"k\": [0.1, true,], // end\n}");
        assert!(view("jsonc", &jsonc).is_ok());
        assert!(matches!(
            Tree::json(Format::Json, &jsonc, &|| true),
            Err(Issue::Cancelled)
        ));
        assert!(view("yaml", &Rope::from_str("a: b")).is_ok_and(|m| m.locate(0).row == 0));
        assert!(view("jsonl", &Rope::from_str("1\r\n 2\n\n3")).is_ok());
    }

    #[test]
    fn examples_parse_and_index_limits_leave_source_available() {
        for (ext, sample, rows) in [
            (
                "csv",
                include_str!("../../../docs/data/observations.csv"),
                13,
            ),
            ("json", include_str!("../../../docs/data/stations.json"), 20),
            ("toml", include_str!("../../../docs/data/report.toml"), 19),
            ("yaml", include_str!("../../../docs/data/pipeline.yaml"), 25),
        ] {
            let text = Rope::from_str(sample);
            let model = view(ext, &text).unwrap();
            assert_eq!(model.rows(), rows);
            if let Model::Outline(tree) = &model {
                for (i, entry) in tree.entries.iter().enumerate() {
                    assert_eq!(model.locate(entry.range().start).row, i, "{ext}");
                }
            }
        }
        let mut many = Rope::from_str(&"1\n".repeat(131_072));
        assert_eq!(view("jsonl", &many).unwrap().rows(), 131_072);
        many.insert(many.len_chars(), "2");
        let doc = Document::for_template(
            Template::builtin("jsonl").unwrap(),
            &many,
            None,
            true,
            || false,
        );
        assert!(matches!(doc.data.as_deref(), Some(Err(Issue::Limit))));
        assert_eq!(
            doc.line(&many, 131_072, crate::Mode::Source, None, 0).text,
            "2"
        );

        let limit = EDIT_VALUE_LIMIT;
        let source = Rope::from_str("a,b");
        let grid = view("csv", &source).unwrap();
        assert!(
            grid.replacement(&source, Cell::default(), &"x".repeat(limit))
                .is_some()
        );
        assert!(
            grid.replacement(&source, Cell::default(), &"x".repeat(limit + 1))
                .is_none()
        );
        let row = format!("{}\n", ",".repeat(4095));
        let mut source = Rope::from_str(&row.repeat(512));
        let model = view("csv", &source).unwrap();
        let last = Cell {
            row: 511,
            col: 4095,
        };
        assert_eq!(model.locate(source.len_bytes() - 1), last);
        source.insert(source.len_chars(), "x");
        assert!(matches!(view("csv", &source), Err(Issue::Limit)));
    }

    #[test]
    fn json_colors_restart_inside_long_strings_and_comments() {
        use crate::{Ink, Mode};
        let s = format!(
            "/*{}\nsecond */\n{{\n  \"x\": \"{}\",\n  \"y\": 1.2e-9,\n  \"z\":true\n}}",
            "*a".repeat(1300),
            "中\\\"".repeat(18000)
        );
        let text = Rope::from_str(&s);
        let doc = Document::for_template(
            Template::builtin("jsonc").unwrap(),
            &text,
            None,
            true,
            || false,
        );
        assert!(doc.data.as_deref().unwrap().is_ok());
        let comment = doc.line(&text, 1, Mode::Source, None, 0);
        assert!(comment.parts.iter().all(|p| p.ink == Ink::Comment));
        for col in [10, 1024, 2048, 7001, 8193, 16385, 27307] {
            let row = doc.line(&text, 3, Mode::Source, None, col);
            assert!(!row.parts.is_empty());
            assert!(row.parts.iter().all(|p| p.ink == Ink::Literal));
        }
        assert_eq!(doc.folds.get(&2), Some(&6));
        let number = doc.line(&text, 4, Mode::Source, None, 0);
        assert!(
            number
                .parts
                .iter()
                .any(|p| p.ink == Ink::Number && text.byte_slice(p.source.clone()) == "1.2e-9")
        );
    }
}
