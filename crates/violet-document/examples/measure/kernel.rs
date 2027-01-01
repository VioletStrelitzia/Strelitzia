//! Short, deterministic workloads for the native scanner and cursor. Keep
//! allocation instrumentation out of every wall-time observation.
use super::*;
use std::borrow::Cow;
use violet_core::{grapheme, grapheme_starts};
use violet_markdown::Tag;

fn observe(name: &str, unit: &str, text: &str, work: impl Fn() -> [usize; 3]) {
    let expected = black_box(work());
    let samples: [u128; 4] = std::array::from_fn(|_| {
        let t = Instant::now();
        let seen = black_box(work());
        let elapsed = t.elapsed().as_nanos();
        assert_eq!(seen, expected);
        elapsed
    });
    let (peak, _) = heap::sample(work);
    let calls = heap::calls();
    println!(
        "{}",
        serde_json::json!({"name":name,"unit":unit,"bytes":text.len(),"check":expected,
           "time_ns":samples,"peak":peak,"allocations":calls})
    );
}

fn markdown(name: &str, text: &str) {
    let rope = Rope::from_str(text);
    observe(name, "events", text, || {
        let mut s = [0, 0, 0];
        for (ev, span) in
            violet_markdown_native::rope_events(black_box(&rope), &|| black_box(false))
        {
            s[0] += 1;
            s[1] += span.start ^ span.end;
            s[2] += usize::from(matches!(
                ev,
                Event::Start(Tag::Link { .. }) | Event::FootnoteReference(_)
            ));
        }
        s
    });
    if name != "escaped" {
        observe(name, "document", text, || {
            let d = Document::markdown(black_box(&rope), || black_box(false));
            black_box(&d);
            [
                d.outline.len(),
                d.folds.len(),
                d.blocks().map_or(0, |b| b.len()),
            ]
        });
    }
}

fn movement(name: &str, text: &str) {
    let t = Rope::from_str(text);
    observe(name, "motion", text, || {
        let mut at = 0;
        let mut steps = 0;
        let mut check = 0;
        for direction in [true, false] {
            let end = if direction { t.len_bytes() } else { 0 };
            while at != end {
                let next = grapheme(black_box(&t), at, direction);
                assert!(if direction { next > at } else { next < at });
                at = next;
                steps += 1;
                check += at;
            }
        }
        [steps, check, at]
    });
    observe(name, "layout_breaks", text, || {
        let mut state = [0; 3];
        for i in grapheme_starts(black_box(text)) {
            state[0] += 1;
            state[1] += i;
        }
        state
    })
}

pub(super) fn run() {
    let line = "横跨多行的 **公式** $x$ 以及 [链接](doc.md)，结尾有中英文。";
    let unit = format!("{}\n\n", [line; 8].join("\n"));
    markdown(
        "plain_lines",
        &"连续的中文段落，每行都保留原来的字符范围。\n".repeat(4096),
    );
    markdown("multiline", &unit.repeat(384));
    markdown("continuous", &format!("{line}\n").repeat(2048));
    markdown("quote", &format!("> {line}\r\n").repeat(1024));
    let declarations: String = (0..256)
        .map(|n| format!("[key{n}]: <https://example.com/{n}> \"标题 {n}\"\n"))
        .collect();
    markdown("definitions", &(declarations + "\n[key0] [key255]\n"));
    markdown(
        "references",
        &format!(
            "[站点]: <doc.md> \"Book\"\n[name]: #anchor\n[Maße]: source\n[ﬃ]: next\n\n{}",
            "看[站点]、[轻快][NAME] 与 [示例][masse] 和 [FFI]。\n\n".repeat(3072)
        ),
    );
    markdown(
        "footnotes",
        &format!(
            "{}[^来源]: 说明\n",
            "这里有脚注 [^来源]，比较 [^无效]。\n\n".repeat(2048)
        ),
    );
    markdown(
        "escaped",
        &format!("|图|文|\n|--|--|\n|{}|说明|\n", r"a\|**b**".repeat(1024)),
    );
    for (name, unit) in [
        ("ascii", "fn edit(value: u32) -> bool { value > 42 }\r\n"),
        ("cjk", "读书写字。输入与排版，中文 English 续行。\n"),
        ("cluster", "🇨🇳👩🏻‍🔬क्षि A\u{301}\r\n각 ✌️"),
    ] {
        movement(name, &unit.repeat(384));
    }
    // Check the ownership of untransformed runs independently of timings.
    let count = events(black_box(&unit))
        .filter(|(e, _)| matches!(e, Event::Text(Cow::Owned(_))))
        .count();
    println!("{}", serde_json::json!({"owned_in_multiline":count}));
}

/// The timed operation starts with an open workbook. Read a fresh page,
/// including XML, row assembly, CSV indexing and drop on every pass.
pub(super) fn sheet() {
    use rawzip::{CompressionMethod, ZipArchiveWriter};
    use std::{fmt::Write as _, io::Write as _};
    use violet_document::sheets::Workbook;
    let mut xml = String::from("<worksheet><sheetData>");
    for i in 0..2048 {
        xml.push_str("<row>");
        for j in 0..4 {
            write!(
                xml,
                r#"<c s="{}"><v>{}.5</v></c>"#,
                [1, 2, 3, 3][j],
                43000 + i * 4 + j
            )
            .unwrap();
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    let mut file = tempfile::Builder::new().suffix(".xlsx").tempfile().unwrap();
    let mut zip = ZipArchiveWriter::new(&mut file);
    for (name, body) in [
        ("xl/worksheets/dates.xml", xml.as_str()),
        (
            "xl/styles.xml",
            r#"<styleSheet><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="21"/><xf numFmtId="22"/></cellXfs></styleSheet>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="d" Type="rel/worksheet" Target="worksheets/dates.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns:r="rel"><sheets><sheet name="Dates" r:id="d"/></sheets></workbook>"#,
        ),
    ] {
        let (mut entry, conf) = zip
            .new_file(name)
            .compression_method(CompressionMethod::STORE)
            .start()
            .unwrap();
        let mut out = conf.wrap(&mut entry);
        out.write_all(body.as_bytes()).unwrap();
        let (_, d) = out.finish().unwrap();
        entry.finish(d).unwrap();
    }
    zip.finish().unwrap();
    let book = Workbook::open(file.path(), &|| false).unwrap();
    let read = || book.sheet(0, &|| false).unwrap();
    let page = read();
    assert_eq!((page.rows, page.columns, page.partial), (2048, 4, false));
    let plain = page.text.to_string();
    assert!(plain.contains(",12:00:00,"));
    println!(
        "{}",
        serde_json::json!({"sheet_blake3":blake3::hash(plain.as_bytes()).to_hex().as_str()})
    );
    observe("xlsx", "date_columns", &xml, || {
        let page = read();
        [page.rows, page.columns, page.text.len_bytes()]
    })
}
