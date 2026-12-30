//! Read JSONL copies and check the projection without printing their contents.
//! All edits stay in memory. No GUI, state directory, network or write access.
use std::{collections::BTreeMap, path::Path, time::Instant};
use violet_core::{Buffer, Selection};
use violet_document::{
    Document, Pending,
    data::{
        Format, Kind, Model,
        trajectory::{Role, Schema, Timeline},
    },
};

fn main() {
    let schemas: BTreeMap<String, Schema> =
        toml::from_str(include_str!("../../../assets/trajectories.toml")).unwrap();
    for name in std::env::args_os().skip(1) {
        check(Path::new(&name), &schemas);
    }
}

fn check(path: &Path, schemas: &BTreeMap<String, Schema>) {
    let start = Instant::now();
    let Ok(file) = violet_workspace::load_document(path, &|_, prefix| {
        Schema::detect(&Schema::probe(prefix), schemas.iter()).is_some()
    }) else {
        println!("load_error=1");
        return;
    };
    let load = start.elapsed().as_micros();
    let text = file.rope;
    print!("bytes={} load_us={load} ", file.len);
    if file.len != (text.len_bytes() + usize::from(file.bom) * 3) as u64 {
        println!("paged=1");
        return;
    }
    let probe = Schema::probe(&text);
    let Some(id) = Schema::detect(&probe, schemas.iter()) else {
        println!("unknown=1");
        return;
    };
    let schema = &schemas[id];
    print!("schema={id} ");
    let start = Instant::now();
    let doc = Document::for_trajectory(Format::JsonLines, &text, schema, None, false, || false);
    let elapsed = start.elapsed().as_micros();
    let Some(snapshot) = doc.snapshot() else {
        println!("parse_error=1");
        return;
    };
    let Model::Timeline(t) = &snapshot.model else {
        println!("parse_error=1");
        return;
    };
    print!(
        "records={} events={} turns={} pairs={} calls={} index_us={elapsed} index_bytes={} ",
        t.records,
        t.events.len(),
        t.turns,
        t.pairs,
        t.calls,
        t.storage_bytes()
    );
    let mut previous = 0;
    let mut editable = 0;
    let mut selected = None;
    let mut longest = None;
    let mut pair = None;
    let mut turn = 0;
    let mut first_turn = None;
    let mut last_turn = 0;
    let mut oversized = 0;
    let mut score = usize::MAX;
    let mut role = [0; 8];
    for (i, e) in t.events.iter().enumerate() {
        let range = e.range();
        oversized += usize::from(range.len() > violet_document::data::trajectory::EDIT_LIMIT);
        assert!(range.start >= previous && range.end <= text.len_bytes());
        previous = range.end;
        assert_eq!(t.locate(range.start), i);
        role[e.role as usize] += 1;
        if e.role == Role::User && e.turn != turn {
            turn = e.turn;
            first_turn.get_or_insert(i + 1);
            last_turn = i + 1;
        }
        if let Some(p) = e.pair {
            let other = &t.events[p as usize];
            assert_eq!(other.pair, Some(i as u32));
            assert!(e.id(&text).is_some() && e.id(&text) == other.id(&text));
            if e.role == Role::Call && pair.is_none() {
                pair = Some((i + 1, p + 1));
            }
        }
        if e.kind != Kind::String || e.editable(&text).is_none() {
            continue;
        }
        editable += 1;
        if longest.is_none_or(|(_, max)| range.len() > max) {
            longest = Some((i + 1, range.len()));
        }
        let rank = match e.role {
            Role::Assistant | Role::User => 0,
            Role::Result | Role::Reasoning => 1,
            _ => 2,
        };
        let weight = i.abs_diff(t.events.len() / 2)
            + t.events.len() * (rank + 3 * usize::from(!(4..=4096).contains(&range.len())));
        if weight < score {
            score = weight;
            selected = Some(i);
        }
    }
    for r in [
        Role::User,
        Role::Assistant,
        Role::Reasoning,
        Role::Result,
        Role::Event,
        Role::System,
        Role::Error,
    ] {
        print!("{r:?}={} ", role[r as usize]);
    }
    print!("strings={editable} oversize={oversized} ");
    assert_eq!(turn, t.turns);
    if let Some(first) = first_turn {
        print!("first_turn={first} last_turn={last_turn} ");
    }
    if let Some((a, b)) = pair {
        print!("call={a} result={b} ");
    }
    if let Some((i, n)) = longest {
        let span = t.events[i - 1].range();
        print!(
            "longest={i} longest_bytes={n} long_begin={} long_end={} ",
            span.start, span.end
        );
    }
    let Some(i) = selected else {
        println!("no_edit=1");
        return;
    };
    let e = &t.events[i];
    let r = e.range();
    print!("target={} begin={} end={} ", i + 1, r.start, r.end);
    let next = "Violet probe\n换行 \" \\ 🪶";
    let replacement = e.replacement(&text, next).unwrap();
    let mut buffer = Buffer::new(text.clone());
    let mut sel = vec![Selection {
        anchor: r.start,
        head: r.end,
    }];
    let changes = buffer.replace(&mut sel, &replacement);
    let mut pending = Pending::default();
    pending.record(buffer.text(), text.len_lines(), &changes);
    let start = Instant::now();
    let patched = Document::for_trajectory(
        Format::JsonLines,
        buffer.text(),
        schema,
        Some((&doc, &pending)),
        false,
        || false,
    );
    let edit = start.elapsed().as_micros();
    let Model::Timeline(updated) = &patched.snapshot().unwrap().model else {
        panic!("lost index")
    };
    let full = Timeline::parse(buffer.text(), Format::JsonLines, schema, &|| false).unwrap();
    assert!(&full == updated);
    assert!(updated.events[i].value(buffer.text()).as_deref() == Some(next));
    assert!(buffer.text().byte_slice(..r.start) == text.byte_slice(..r.start));
    assert!(buffer.text().byte_slice(r.start + replacement.len()..) == text.byte_slice(r.end..));
    println!("edit_us={edit} verified=1");
}
