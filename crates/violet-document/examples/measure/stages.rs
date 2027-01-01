//! Compare the same sink on a flat slice and the editor's real input path.
//! The document also includes projection data, indexes and drop. Independent
//! wall times overlap with these phases; they are not additive CPU counters.
use super::*;
use violet_markdown::Spanned;

fn consume<'a>(stream: impl Iterator<Item = Spanned<'a>>) -> usize {
    let mut acc = 0usize;
    for (ev, range) in stream {
        acc = acc
            .wrapping_add(range.start ^ range.end)
            .wrapping_add(usize::from(matches!(ev, Event::Start(_))));
    }
    acc
}

fn rope(text: &Rope) -> usize {
    #[cfg(feature = "md-native")]
    {
        consume(violet_markdown_native::rope_events(text, &|| {
            black_box(false)
        }))
    }
    #[cfg(feature = "md-reference")]
    {
        let flat: std::borrow::Cow<'_, str> = text.slice(..).into();
        consume(events(&flat))
    }
}

fn stage<T>(label: &str, job: impl Fn() -> T, repeat: Option<usize>) {
    if let Some(n) = repeat {
        for _ in 0..n {
            drop(black_box(job()));
        }
        return;
    }
    drop(black_box(job()));
    let mut timings = Vec::with_capacity(6);
    for _ in 0..6 {
        let now = Instant::now();
        let value = black_box(job());
        let done = Instant::now();
        drop(value);
        timings.push([(done - now).as_nanos(), done.elapsed().as_nanos()]);
    }
    let (peak, live) = heap::sample(job);
    let calls = heap::calls();
    println!(
        "{}",
        serde_json::json!({"stage":label,"build_drop_ns":timings,
        "allocations":calls, "peak_bytes":peak, "result_bytes":live})
    );
}

pub(super) fn run() {
    let mut args = std::env::args().skip(2);
    let scene = args.next().unwrap_or_else(|| "mixed".into());
    let only = args.next();
    let repeat = args
        .next()
        .map(|v| v.parse::<usize>().unwrap().clamp(1, 512));
    assert!(
        only.as_deref()
            .is_none_or(|s| matches!(s, "flat" | "rope" | "document")),
        "Expected flat, rope or document"
    );
    let text = match scene.as_str() {
        "mixed" => MIX.repeat((1usize << 20).div_ceil(MIX.len())),
        "prose" => PROSE.repeat((1usize << 20).div_ceil(PROSE.len())),
        "table" => {
            String::from("| 位置 | 类型 | 数值 | 来源 |\n|---|---|---:|---|\n")
                + &CELL.repeat((256usize << 10).div_ceil(CELL.len()))
        }
        _ => panic!("Expected mixed, prose or table"),
    };
    let t = Rope::from_str(&text);
    let want = |name| only.as_deref().is_none_or(|v| v == name);
    if only.is_none() {
        let check = consume(events(&text));
        assert_eq!(check, rope(&t));
        println!(
            "{}",
            serde_json::json!({"scene": scene,"bytes":text.len(),
            "leaves": t.chunks().count(), "events":events(&text).count(), "check":check})
        );
    }
    if want("flat") {
        stage("flat", || consume(events(black_box(&text))), repeat);
    }
    if want("rope") {
        stage("rope", || rope(black_box(&t)), repeat);
    }
    if want("document") {
        stage(
            "document",
            || Document::markdown(black_box(&t), || black_box(false)),
            repeat,
        );
    }
}
