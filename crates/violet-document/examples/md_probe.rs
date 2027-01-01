//! Compare flat and Rope input, incremental projections and independent recomputation.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    io::{self, BufRead},
    ops::Range,
};
use violet_core::{Change, Rope, line_range};
use violet_document::{Document, Mode, Pending, events, notes};
use violet_markdown::Event;

#[derive(Deserialize)]
struct Input {
    text: String,
    #[serde(default)]
    edits: Vec<Vec<(usize, usize, String)>>,
    #[serde(default)]
    detail: bool,
}
struct Digest {
    h: blake3::Hasher,
    lines: Option<Vec<String>>,
}
impl Digest {
    fn new(detail: bool) -> Self {
        Self {
            h: blake3::Hasher::new(),
            lines: detail.then(Vec::new),
        }
    }
    fn add(&mut self, s: &str) {
        self.h.update(&(s.len() as u64).to_le_bytes());
        self.h.update(s.as_bytes());
        if let Some(v) = &mut self.lines {
            v.push(s.into())
        }
    }
    fn result(self) -> Value {
        self.lines.map_or_else(
            || json!(self.h.finalize().to_hex().to_string()),
            |v| json!(v),
        )
    }
}
fn syntax<'a>(stream: impl Iterator<Item = violet_markdown::Spanned<'a>>, debug: bool) -> Value {
    let mut dst = Digest::new(debug);
    let mut run = String::new();
    let mut area = 0..0;
    fn flush(d: &mut Digest, r: &mut String, a: &Range<usize>) {
        if !r.is_empty() {
            d.add(&format!("{a:?} Text({r:?})"));
            r.clear()
        }
    }
    for (ev, r) in stream {
        if let Event::Text(v) = ev {
            if area.end != r.start {
                flush(&mut dst, &mut run, &area);
            }
            if run.is_empty() {
                area.start = r.start
            }
            run.push_str(&v);
            area.end = r.end;
        } else {
            flush(&mut dst, &mut run, &area);
            dst.add(&format!("{r:?} {ev:?}"))
        }
    }
    flush(&mut dst, &mut run, &area);
    dst.result()
}

fn view(d: &Document, t: &Rope, detail: bool) -> [Value; 2] {
    let mut doc = Digest::new(detail);
    let mut vis = Digest::new(detail);
    doc.add(&format!("{:?} {:?}", d.outline, d.folds));
    if let Some(blocks) = d.blocks() {
        for i in 0..blocks.len() {
            let b = blocks.get(i).unwrap();
            doc.add(&format!(
                "{:?} {:?} {:?} {:?} {:?} {:?} {}",
                b.kind, b.source, b.lines, b.incoming, b.outgoing, b.dependencies, b.inline_links
            ));
        }
    }
    let mut buf = String::new();
    for n in 0..t.len_lines() {
        let lr = line_range(t, n);
        let read = d.line(t, n, Mode::Reading, None, 0);
        buf.clear();
        write!(buf, "{n} {:?}", read.row).unwrap();
        doc.add(&buf);
        let mut stops = vec![lr.start, lr.end];
        for m in &read.row.marks {
            stops.extend([m.outer.start, m.inner.start, m.inner.end, m.outer.end]);
        }
        stops.sort_unstable();
        stops.dedup();
        // No quadratic projection on a hostile single line. Include the two edges.
        if stops.len() > 64 {
            stops.truncate(63);
            stops.push(lr.end);
        }
        for (m, a) in [
            (Mode::Reading, None),
            (Mode::Live, None),
            (Mode::Source, None),
        ]
        .into_iter()
        .chain(stops.into_iter().map(|b| (Mode::Live, Some(b))))
        {
            let p = d.line(t, n, m, a, 0);
            buf.clear();
            write!(buf, "{n} {m:?} {a:?} {p:?}").unwrap();
            for part in &p.parts {
                for b in [part.source.start, part.source.end] {
                    write!(buf, " s{b}:{}", p.visible(b)).unwrap()
                }
                for b in [part.visible.start, part.visible.end] {
                    write!(buf, " v{b}:{}", p.source(b)).unwrap()
                }
            }
            vis.add(&buf);
        }
    }
    [doc.result(), vis.result()]
}
fn run(input: Input) -> Value {
    let mut t = Rope::from_str(&input.text);
    let mut inc = Document::markdown(&t, || false);
    let mut results = vec![];
    for step in 0..=input.edits.len() {
        let mut parsed = 0;
        if step > 0 {
            let batch = &input.edits[step - 1];
            let prev = t.len_lines();
            let changes: Vec<_> = batch
                .iter()
                .map(|(a, b, s)| Change {
                    range: *a..*b,
                    inserted: s.len(),
                })
                .collect();
            for (a, b, s) in batch.iter().rev() {
                let at = t.byte_to_char(*a);
                t.remove(at..t.byte_to_char(*b));
                t.insert(at, s);
            }
            let mut p = Pending::default();
            p.record(&t, prev, &changes);
            let next = inc.update_markdown(&t, &p, || false);
            parsed = next.delta.stats.parsed_bytes;
            inc = next.document;
        }
        let s = t.to_string();
        let full = Document::markdown(&t, || false);
        let mut nav = Digest::new(input.detail);
        let index = notes::SemanticIndex::from_rope(&t, &|| false).unwrap();
        nav.add(&format!("{index:?}"));
        let f = view(&full, &t, input.detail);
        let i = view(&inc, &t, input.detail);
        let flat = syntax(events(&s), input.detail);
        let rope = syntax(
            violet_markdown_native::rope_events(&t, &|| false),
            input.detail,
        );
        results.push(json!({"syntax":flat,"rope":rope,"full":f,"incremental":i,"nav":nav.result(),"bytes":parsed}));
    }
    json!(results)
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--engine") {
        println!("native");
        return;
    }
    for row in io::stdin().lock().lines() {
        let input: Input = serde_json::from_str(&row.unwrap()).expect("invalid test case");
        println!("{}", run(input));
    }
}
