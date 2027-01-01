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

// Only anonymous aggregate counters cross stdout. The Rope and UTF-8 input
// are ready before starting either clock. Warm and drop one document at a
// time, so even the largest batch need not reside in the parser at once.
pub(super) fn batch() -> std::io::Result<()> {
    use std::io::{self, ErrorKind, Read};
    let mut input = io::stdin().lock();
    let mut size = [0u8; 4];
    let mut count = 0usize;
    let mut total = 0usize;
    let mut max_temporary = 0usize;
    let mut retained = 0usize;
    let mut parse = [0u128; 3];
    let mut document = [0u128; 3];
    loop {
        input.read_exact(&mut size)?;
        let n = u32::from_le_bytes(size) as usize;
        if n == 0 {
            break;
        }
        if n > 20 << 20 || total + n > 32 << 20 || count == 64 {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut buf = vec![0; n];
        input.read_exact(&mut buf)?;
        let text = std::str::from_utf8(&buf).map_err(|_| ErrorKind::InvalidData)?;
        let rope = Rope::from_str(text);
        let scan = || consume(events(black_box(text)));
        let build = || Document::markdown(black_box(&rope), || black_box(false));
        black_box(scan());
        retained += black_box(build()).reclaimable(n);
        for (p, d) in parse.iter_mut().zip(&mut document) {
            let t = Instant::now();
            black_box(scan());
            *p += t.elapsed().as_nanos();
            let t = Instant::now();
            drop(black_box(build()));
            *d += t.elapsed().as_nanos();
        }
        // Syntax highlighters have their own long-lived caches. Only charge
        // temporary parser allocations in the synchronous heap meter.
        max_temporary = max_temporary.max(heap::sample(scan).0);
        count += 1;
        total += n;
    }
    if count == 0 || input.read(&mut size)? != 0 {
        return Err(ErrorKind::InvalidData.into());
    }
    println!(
        "{}",
        serde_json::json!({"documents":count,"bytes":total,"parser_ns":parse,
        "document_ns":document,"max_parser_bytes":max_temporary,"estimated_bytes":retained})
    );
    Ok(())
}
