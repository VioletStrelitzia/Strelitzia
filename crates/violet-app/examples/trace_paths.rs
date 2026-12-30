//! Measure indexing separately from sample construction and syntax colouring.
use std::{collections::BTreeMap, hint::black_box, time::Instant};
use violet_core::{Buffer, Rope, Selection};
use violet_document::data::{
    Format, Model,
    trajectory::{Role, Schema, Timeline},
};
use violet_document::{Document, Pending};

fn main() {
    let kind = std::env::args().nth(1).unwrap();
    let n: usize = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "10000".into())
        .parse()
        .unwrap();
    let catalog: BTreeMap<String, Schema> =
        toml::from_str(include_str!("../../../assets/trajectories.toml")).unwrap();
    let sample = match kind.as_str() {
        "edit" | "refresh" => "jsonl",
        other => other,
    };
    let (records,schema,format,each)=match sample {
        "jsonl"=>([
            r#"{"timestamp":"2026-12-01T09:12:06Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"测试 #IDX"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"read","call_id":"call_IDX","arguments":"{\"index\":IDX}"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"call_IDX","output":"Line 1\nLine 2"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"OK"}]}}"#,
        ].join("\n")+"\n","codex",Format::JsonLines,4),
        "json"=>(r#"{"role":"user","content":"请检查 IDX"},{"role":"assistant","content":"结果 IDX"}"#.to_string(),"messages",Format::Json,2),
        _=>panic!("Expected json or jsonl"),
    };
    let mut src = String::with_capacity(records.len() * n);
    if format == Format::Json {
        src.push_str("{\"messages\":[")
    }
    for i in 0..n {
        if format == Format::Json && i > 0 {
            src.push(',')
        }
        src.push_str(&records.replace("IDX", &i.to_string()));
    }
    if format == Format::Json {
        src.push_str("]}")
    }
    let text = Rope::from_str(&src);
    drop(src);
    if sample != kind {
        update(text, &catalog[schema], kind == "edit");
        return;
    }
    let start = Instant::now();
    let timeline = Timeline::parse(&text, format, &catalog[schema], &|| false).unwrap();
    let us = start.elapsed().as_micros();
    assert_eq!(timeline.events.len(), n * each);
    assert_eq!(timeline.turns as usize, n);
    if each == 4 {
        assert_eq!(timeline.pairs, n);
    }
    for (i, e) in timeline.events.iter().enumerate().step_by(each) {
        assert_eq!(e.role, Role::User);
        assert_eq!(timeline.locate(e.range().start), i);
    }
    let paint = Instant::now();
    for e in timeline.events.iter().cycle().take(1000) {
        black_box(e.preview(&text, 92));
    }
    println!(
        "{} {us} {} {} {}",
        text.len_bytes(),
        timeline.events.len(),
        timeline.storage_bytes(),
        paint.elapsed().as_micros()
    );
}

fn update(text: Rope, schema: &Schema, local: bool) {
    let doc = Document::for_trajectory(Format::JsonLines, &text, schema, None, false, || false);
    let Model::Timeline(t) = &doc.snapshot().unwrap().model else {
        unreachable!()
    };
    let e = &t.events[(t.events.len() / 8) * 4];
    let value = e.replacement(&text, "修订记录\n第二行").unwrap();
    let mut sel = vec![Selection {
        anchor: e.range().start,
        head: e.range().end,
    }];
    let mut b = Buffer::new(text.clone());
    let changes = b.replace(&mut sel, &value);
    let mut edit = Pending::default();
    edit.record(b.text(), text.len_lines(), &changes);
    let start = Instant::now();
    let next = Document::for_trajectory(
        Format::JsonLines,
        b.text(),
        schema,
        local.then_some((&doc, &edit)),
        false,
        || false,
    );
    let elapsed = start.elapsed().as_micros();
    let Model::Timeline(trace) = &next.snapshot().unwrap().model else {
        unreachable!()
    };
    let full = Timeline::parse(b.text(), Format::JsonLines, schema, &|| false).unwrap();
    assert_eq!(&full, trace);
    println!(
        "{} {elapsed} {} {} 0",
        b.text().len_bytes(),
        trace.events.len(),
        trace.storage_bytes()
    );
}
