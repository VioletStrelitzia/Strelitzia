//! One action per process. Peak RSS includes Rope construction and the checks.
use std::{hint::black_box, time::Instant};
use violet_core::{Change, Rope};
use violet_document::{
    Document, Mode, Pending,
    data::{Cell, Model, Template},
};

fn main() {
    let task = std::env::args().nth(1).unwrap();
    let csv = task.starts_with("csv");
    let mut text = if csv {
        Rope::from_str(&"杭州,\"西湖,北岸\",123,true,青色,4.25\r\n".repeat(200_000))
    } else {
        let row = r#"{"city":"杭州","active":true,"length":123.45,"note":"西湖,北岸"}"#;
        Rope::from_str(&format!("[\n{}\n]", vec![row; 20_000].join(",\n")))
    };
    let template = Template::builtin(if csv { "csv" } else { "json" }).unwrap();
    let mut pending = Pending::default();
    let prior = task.ends_with("-edit").then(|| {
        let prior = Document::for_template(template, &text, None, true, || false);
        let cell = Cell {
            row: 100_000,
            col: 1,
        };
        let range = prior.snapshot().unwrap().model.range(cell).unwrap();
        let replacement = "\"a,b\"\"c\"";
        let lines = text.len_lines();
        let start = text.byte_to_char(range.start);
        text.remove(start..text.byte_to_char(range.end));
        text.insert(start, replacement);
        pending.record(
            &text,
            lines,
            &[Change {
                range,
                inserted: replacement.len(),
            }],
        );
        prior
    });
    let start = Instant::now();
    let doc = match task.as_str() {
        "syntax" => Document::code("json", &text, None, || false),
        "csv-full-edit" | "csv-local-edit" => {
            let prev = if task == "csv-local-edit" {
                Some((prior.as_ref().unwrap(), &pending))
            } else {
                None
            };
            Document::for_template(template, &text, prev, true, || false)
        }
        "source" | "tree" | "csv" => {
            Document::for_template(template, &text, None, task != "source", || false)
        }
        _ => panic!("Expected syntax, source, tree or csv"),
    };
    let us = start.elapsed().as_micros();
    let mut items = 0;
    let mut index_bytes = 0;
    if csv || task == "tree" {
        let view = &doc.snapshot().unwrap().model;
        items = view.rows();
        index_bytes = view.storage_bytes();
        if let Model::Grid(table) = view {
            assert_eq!((table.rows(), table.columns()), (200_000, 6));
            let cell = Cell {
                row: 199_999,
                col: 1,
            };
            assert_eq!(view.value(&text, cell).as_deref(), Some("西湖,北岸"));
            assert_eq!(view.locate(view.range(cell).unwrap().start), cell);
            if prior.is_some() {
                assert_eq!(
                    view.field(
                        &text,
                        Cell {
                            row: 100_000,
                            col: 1
                        }
                    )
                    .as_deref(),
                    Some("a,b\"c")
                );
                assert_eq!(
                    view.range(Cell {
                        row: 199_999,
                        col: 5
                    })
                    .unwrap()
                    .end,
                    text.len_bytes() - 2
                );
            }
        } else {
            assert_eq!(items, 100_001);
            assert_eq!(
                view.field(
                    &text,
                    Cell {
                        row: 100_000,
                        col: 0
                    }
                )
                .as_deref(),
                Some("\"西湖,北岸\"")
            );
        }
    }
    if !csv {
        for line in [1, 10_000, 20_000] {
            let p = doc.line(&text, line, Mode::Source, None, 0);
            assert!(p.text.contains("杭州"));
            assert!(
                p.parts
                    .iter()
                    .any(|part| part.ink == violet_document::Ink::Number)
            );
        }
    }
    println!("{} {us} {items} {index_bytes}", text.len_bytes());
    black_box(&doc);
}
