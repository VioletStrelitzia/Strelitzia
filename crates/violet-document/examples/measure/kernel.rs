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

/// An unmatched opener, late closure and nested pairs exercise distinct
/// proof obligations. Keep this extra run outside the routine kernel screen.
// Three disjoint intervals. Iterator construction includes the block
// prepass, first delivery may require lookahead, and the rest includes
// both further tokenization and deferred event delivery.
fn delivery(name: &str, text: &str) {
    let rope = Rope::from_str(text);
    let once = || {
        let start = Instant::now();
        let mut iter = violet_markdown_native::rope_events(black_box(&rope), &|| black_box(false));
        let built = start.elapsed().as_nanos();
        let mut count = 0;
        for (e, span) in &mut iter {
            count += 1;
            let ready = matches!(
                e,
                Event::Start(Tag::Link { .. } | Tag::Image { .. } | Tag::Strong)
                    | Event::InlineMath(_)
                    | Event::SoftBreak
            );
            black_box((e, span));
            if ready {
                break;
            }
        }
        let first = start.elapsed().as_nanos();
        for next in iter {
            count += 1;
            black_box(next);
        }
        let end = start.elapsed().as_nanos();
        (count, [built, first - built, end - first])
    };
    let count = once().0;
    let samples: [[u128; 3]; 4] = std::array::from_fn(|_| {
        let (n, t) = once();
        assert_eq!(n, count);
        t
    });
    println!(
        "{}",
        serde_json::json!({"name":name,"bytes":text.len(),"events":count,"samples_ns":samples})
    );
}
pub(super) fn scopes() {
    let inspect = std::env::args().nth(2).as_deref() == Some("--delivery");
    let body = "文字 | 内联 $x$，第二行有 `code`。 \n".repeat(4096);
    for (name, start, end) in [
        ("open-image", "前言 ![说明 ", "未完"),
        ("open-strong", "前言 **说明 ", "未完"),
        ("late-link", "前言 [说明 ", "收尾](guide.md)"),
        ("late-strong", "前言 **说明 ", "收尾**"),
    ] {
        let text = format!("{start}{body}{end}");
        if inspect {
            delivery(name, &text);
        } else {
            markdown(name, &text);
        }
    }
    if inspect {
        delivery("ambiguous", &format!("正文 **开头 {body} `x**` 结束**"));
        return;
    }
    markdown(
        "nested",
        &"标题 **甲 *乙* 丙**  [书目](ref.md) \n".repeat(4096),
    );
    markdown("literal", &"公式 [ 未关闭 (参数 * _ 结束 \n".repeat(4096));
}

#[cfg(feature = "trajectory")]
pub(super) fn records() {
    use violet_document::data::{
        Format, Model,
        trajectory::{Schema, Timeline},
    };
    let schema:Schema=serde_json::from_str(r#"{
        "title":"Demo", "records":["$"],"role":["role","message.role"],
        "name":["tool.name","message.name"], "link":["tool.id","message.call_id"],
        "time":["time","created"],"parts":[
            {"path":"message.content","body":["text","$"],"role":["role"],"name":["name"],"link":["id"]},
            {"path":"content","body":["$"]}
        ]
    }"#).unwrap();
    for (name,line) in [
        ("small",r#"{"role":"user","content":"中文测试"}"#.to_string()),
        ("nested",r#"{"type":"turn","index":1,"meta":{"run":0},"source":"desktop","active":true,"cache":null,"created":123,"message":{"role":"assistant","name":"demo","content":[{"text":"正文🪶"},{"text":"第二行"}]}}"#.to_string()),
        ("wide",format!(r#"{{{}"message":{{"role":"assistant","content":"正文"}}}}"#,(0..64).map(|n|format!("\"extra{n}\":{n},")).collect::<String>()))
    ]{
        let text=(line.as_str().to_owned()+"\n").repeat(4096);
        let src=Rope::from_str(&text);
        observe(name,"schema",&text,||{
            let t=Timeline::parse(&src,Format::JsonLines,&schema,&||false).unwrap();
            [t.records as usize,t.events.len(),t.events.last().unwrap().body.b as usize]
        })
    }
    let text = "{\"role\":\"user\",\"content\":\"甲\"}\n".repeat(8192);
    let source = Rope::from_str(&text);
    let initial =
        Document::for_trajectory(Format::JsonLines, &source, &schema, None, false, || false);
    let at = text.find('甲').unwrap();
    observe("typing", "same_field_32", &text, || {
        let mut input = source.clone();
        let mut latest = None;
        for _ in 0..32 {
            let mut pending = Pending::default();
            let n = input.len_lines();
            input.insert(input.byte_to_char(at), "中");
            pending.record(
                &input,
                n,
                &[Change {
                    range: at..at,
                    inserted: 3,
                }],
            );
            latest = Some(Document::for_trajectory(
                Format::JsonLines,
                &input,
                &schema,
                Some((latest.as_ref().unwrap_or(&initial), &pending)),
                false,
                || false,
            ));
        }
        let d = latest.unwrap();
        let Model::Timeline(t) = &d.snapshot().unwrap().model else {
            panic!()
        };
        [
            t.events.len(),
            t.events[0].body.b as usize,
            t.events.last().unwrap().body.b as usize,
        ]
    })
}

/// The old route is test-only. This fixture isolates raster/codec costs
/// before window-specific coverage transfer or image-atlas upload.
pub(super) fn formula() {
    use ratex_types::{color::Color, math_style::MathStyle};
    use violet_document::{FormulaLayouts, FormulaStyle};
    fn prior(expr: &str, size: f32) -> Vec<u8> {
        let nodes = ratex_parser::parse(expr).unwrap();
        let layout = ratex_layout::layout(
            &nodes,
            &ratex_layout::LayoutOptions {
                style: MathStyle::Display,
                color: Color::rgb(0.98, 0.976, 0.96),
                ..Default::default()
            },
        );
        ratex_layout::validate_layout(&layout).unwrap();
        let list = ratex_layout::to_display_list(&layout);
        let png = ratex_render::render_to_png(
            &list,
            &ratex_render::RenderOptions {
                font_size: size,
                padding: 2.,
                background_color: Color::new(0., 0., 0., 0.),
                device_pixel_ratio: 2.,
                ..Default::default()
            },
        )
        .unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut data).unwrap();
        data
    }
    let cache = FormulaLayouts::default();
    for (name, expr) in [
        ("point", r"P(x,y)"),
        ("quotient", r"\frac{x^2+y^2}{\sqrt{1+z^2}}"),
        (
            "series",
            r"\sum_{j=1}^{n}\frac{(x_j-\bar x)^2}{n-1}=\frac{1}{n-1}\sum_{j=1}^{n}x_j^2-\frac{n\bar x^2}{n-1}",
        ),
    ] {
        let style = |size| FormulaStyle {
            display: true,
            dark: true,
            font_size: size,
            inline: None,
        };
        let sizes = [16., 19., 22., 26.];
        for size in sizes {
            let a = prior(expr, size);
            let raw = style(size).rasterize(expr, 8 << 20).unwrap();
            let warm = cache.rasterize(expr, style(size), 8 << 20).unwrap();
            assert!(a == raw.rgba && a == warm.rgba);
        }
        let mut methods = ["png", "direct", "plan"];
        if std::env::args().nth(2).as_deref() == Some("--reverse") {
            methods.reverse();
        }
        for method in methods {
            observe(name, method, expr, || {
                let mut total = 0;
                let mut hash = 0;
                for size in sizes {
                    let image = match method {
                        "png" => prior(expr, size),
                        "direct" => style(size).rasterize(expr, 8 << 20).unwrap().rgba,
                        _ => cache.rasterize(expr, style(size), 8 << 20).unwrap().rgba,
                    };
                    total += image.len();
                    hash += usize::from(image[image.len() / 2 + 3]);
                    black_box(image);
                }
                [sizes.len(), total, hash]
            });
        }
    }
    println!(
        "{}",
        serde_json::json!({"layouts":cache.bytes(),"glyph_pixels":FormulaLayouts::glyph_bytes()})
    );
}
