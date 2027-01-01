//! Synthetic fixtures, or an explicit, anonymous, length-prefixed stdin batch.
//! The sheet test owns one temporary XLSX file. No external document paths, fonts or GPU.
use std::{hint::black_box, time::Instant};
use violet_core::{Change, Rope};
use violet_document::{Document, Mode, Pending, events};
use violet_markdown::Event;

#[path = "measure/kernel.rs"]
mod kernel;
mod measure;
#[path = "measure/stages.rs"]
mod stages;
mod heap {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    };

    struct Meter;
    static ENABLED: AtomicBool = AtomicBool::new(false);
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);

    #[global_allocator]
    static ALLOC: Meter = Meter;

    fn record(n: usize) {
        CALLS.fetch_add(1, Relaxed);
        let total = LIVE.fetch_add(n, Relaxed) + n;
        PEAK.fetch_max(total, Relaxed);
    }

    // SAFETY: forward the original pointer, alignment and size unchanged. Only
    // nonallocating counters run inside the allocator. Count a resize once.
    unsafe impl GlobalAlloc for Meter {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            if !ptr.is_null() && ENABLED.load(Relaxed) {
                record(layout.size());
            }
            ptr
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc_zeroed(layout) };
            if !ptr.is_null() && ENABLED.load(Relaxed) {
                record(layout.size());
            }
            ptr
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            if ENABLED.load(Relaxed) {
                LIVE.fetch_sub(layout.size(), Relaxed);
            }
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, n: usize) -> *mut u8 {
            let result = unsafe { System.realloc(ptr, layout, n) };
            if !result.is_null() && ENABLED.load(Relaxed) {
                LIVE.fetch_sub(layout.size(), Relaxed);
                record(n);
            }
            result
        }
    }

    // The one thread measures a single synchronous operation after warmup.
    // None of the closures can consume objects allocated outside this scope.
    pub fn calls() -> usize {
        CALLS.load(Relaxed)
    }

    pub fn sample<T>(f: impl Fn() -> T) -> (usize, usize) {
        CALLS.store(0, Relaxed);
        LIVE.store(0, Relaxed);
        PEAK.store(0, Relaxed);
        ENABLED.store(true, Relaxed);
        let result = std::hint::black_box(f());
        let retained = LIVE.load(Relaxed);
        drop(result);
        ENABLED.store(false, Relaxed);
        assert_eq!(LIVE.load(Relaxed), 0, "Unexpected allocation lifetime");
        (PEAK.load(Relaxed), retained)
    }
}

const MIX: &str = "## 角度与生长 · Notes 2027\n\n这是研究笔记的一部分。可以对照 **测量数据**，也可以查看 [定义](notes.md) 和 `sample(i)` 的输出。使用 $f(x)=x^2+1$ 计算变化。\n\n**示例：如何读图？**这行保留中文标点紧邻汉字的真实写法。\n\n- [x] 核对样本与测量条件\n- [ ] 打开 [[观测#方法|说明]] 和 *附录*。\n\n> 更新时请保存原始数据，检查离群点。\n\n";
const PROSE: &str = "这是研究笔记的一部分。秋季观测开始后，我们分别记录每一组的初始角度，并从三次复查中选择误差最小的一次。结果没有显著变化，下一步需要对照原始记录。\n\n";
const CELL: &str = "| 叶片 7 | **有效** | 0.524 | [详情](book.md) |\n";

fn measure<T>(name: &str, memory: bool, f: impl Fn() -> T) {
    drop(black_box(f()));
    if memory {
        let (peak, keep) = heap::sample(f);
        println!("{name} peak_bytes={peak} result_bytes={keep}");
    } else {
        let samples: [u128; 6] = std::array::from_fn(|_| {
            let start = Instant::now();
            drop(black_box(f()));
            start.elapsed().as_nanos()
        });
        println!("{name} ns={samples:?}");
    }
}

fn compare(name: &str, memory: bool, input: &str) {
    let rope = Rope::from_str(input);
    println!("{name} bytes={}", input.len());
    measure("parser", memory, || {
        let mut acc = 0usize;
        for (ev, range) in events(black_box(input)) {
            acc = acc
                .wrapping_add(range.start ^ range.end)
                .wrapping_add(usize::from(matches!(ev, Event::Start(_))));
        }
        acc
    });
    measure("document", memory, || {
        Document::markdown(black_box(&rope), || black_box(false))
    });
}

fn insert(memory: bool, original: &str) {
    let text = Rope::from_str(original);
    let at = original.len() / MIX.len() / 2 * MIX.len() + MIX.find("示例").unwrap() + "示例".len();
    let mut next = text.clone();
    next.insert(text.byte_to_char(at), "新");
    let mut pending = Pending::default();
    pending.record(
        &next,
        text.len_lines(),
        &[Change {
            range: at..at,
            inserted: "新".len(),
        }],
    );
    let doc = Document::markdown(&text, || false);
    let update = || doc.update_markdown(black_box(&next), black_box(&pending), || black_box(false));
    measure("edit", memory, update);
    let incremental = update().document;
    let full = Document::markdown(&next, || false);
    for n in 0..next.len_lines() {
        assert_eq!(
            incremental.line(&next, n, Mode::Reading, None, 0),
            full.line(&next, n, Mode::Reading, None, 0)
        );
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--formula") {
        return kernel::formula();
    }
    #[cfg(feature = "trajectory")]
    if std::env::args().nth(1).as_deref() == Some("--records") {
        return kernel::records();
    }
    if std::env::args().nth(1).as_deref() == Some("--scopes") {
        return kernel::scopes();
    }
    if std::env::args().nth(1).as_deref() == Some("--sheet") {
        return kernel::sheet();
    }
    if std::env::args().nth(1).as_deref() == Some("--kernel") {
        return kernel::run();
    }
    if std::env::args().nth(1).as_deref() == Some("--batch") {
        if stages::batch().is_err() {
            eprintln!("Invalid or incomplete Markdown batch");
            std::process::exit(2);
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--stages") {
        return stages::run();
    }
    if std::env::args().nth(1).as_deref() == Some("--cancel") {
        return cancelled();
    }
    if std::env::args().nth(1).as_deref() == Some("--large") {
        measure::large();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--replay") {
        return replay();
    }
    let memory = std::env::args().nth(1).is_some_and(|s| s == "--heap");
    let repeated = |s: &str, kib: usize| s.repeat((kib * 1024).div_ceil(s.len()));
    let sample = repeated(MIX, 1024);
    compare("prose", memory, &repeated(PROSE, 1024));
    compare("note", memory, &repeated(MIX, 100));
    compare("mixed", memory, &sample);
    insert(memory, &sample);
    let grid =
        String::from("| 位置 | 类型 | 数值 | 来源 |\n|---|---|---:|---|\n") + &repeated(CELL, 256);
    compare("table", memory, &grid);
}

fn replay() {
    for (name, marker, value) in [
        ("paragraph", "这是", "新"),
        ("strong", "示例", "新"),
        ("list", "样本", "新"),
        ("quote", "更新", "新"),
        ("heading", "角度", "新"),
        ("newline", "这是", "\n"),
        ("table", "叶片", "新"),
    ] {
        let table = name == "table";
        let unit = if table { CELL } else { MIX };
        let head = if table {
            "| 位置 | 类型 | 数值 | 来源 |\n|---|---|---:|---|\n"
        } else {
            ""
        };
        let bytes: usize = if table { 256 << 10 } else { 1 << 20 };
        let n = bytes.div_ceil(unit.len());
        let s = format!("{head}{}", unit.repeat(n));
        let mut t = Rope::from_str(&s);
        let d = Document::markdown(&t, || false);
        let at = head.len() + n / 2 * unit.len() + unit.find(marker).unwrap() + marker.len();
        let old = t.len_lines();
        t.insert(t.byte_to_char(at), value);
        let mut edits = Pending::default();
        edits.record(
            &t,
            old,
            &[Change {
                range: at..at,
                inserted: value.len(),
            }],
        );
        let run = || d.update_markdown(black_box(&t), black_box(&edits), || black_box(false));
        let (peak, kept) = heap::sample(run);
        let r = run();
        let samples: [u128; 6] = std::array::from_fn(|_| {
            let start = Instant::now();
            drop(black_box(run()));
            start.elapsed().as_nanos()
        });
        let stats = r.delta.stats;
        let full = Document::markdown(&t, || false);
        assert_eq!(r.document.outline, full.outline);
        assert_eq!(r.document.folds, full.folds);
        for n in 0..t.len_lines() {
            assert_eq!(
                r.document.line(&t, n, Mode::Reading, None, 0),
                full.line(&t, n, Mode::Reading, None, 0)
            );
        }
        println!(
            "{}",
            serde_json::json!({"case":name,"ns":samples,"peak_bytes":peak,"result_bytes":kept,
            "parsed_bytes":stats.parsed_bytes,"invalidated_blocks":stats.invalidated_blocks,"reused_pages":stats.reused_pages,
            "rebuilt_pages":stats.rebuilt_pages,"highlighted_bytes":stats.highlighted_bytes,
            "fallback":format!("{:?}",stats.fallback_reason)})
        );
    }
    let mut text = Rope::from_str(
        &"这是观测笔记，含有 **文字** 和 [说明](note.md)，普通内容。\n\n".repeat(4096),
    );
    let mut d = Document::markdown(&text, || false);
    for i in 0..2048 {
        let at = text.line_to_byte(2 * i);
        let c = text.byte_to_char(at);
        text.remove(c..c + 1);
        text.insert(c, "那");
        let mut p = Pending::default();
        p.record(
            &text,
            text.len_lines(),
            &[Change {
                range: at..at + 3,
                inserted: 3,
            }],
        );
        d = d.update_markdown(&text, &p, || false).document;
    }
    let before = d.reclaimable(text.len_bytes());
    let mut ns = Vec::new();
    while d.hot_pages() > 0 {
        let now = Instant::now();
        d = d.cold_slice(0..0, || false).unwrap();
        ns.push(now.elapsed().as_nanos());
    }
    let full = Document::markdown(&text, || false);
    for i in 0..text.len_lines() {
        assert_eq!(
            d.line(&text, i, Mode::Reading, None, 0),
            full.line(&text, i, Mode::Reading, None, 0)
        );
    }
    println!(
        "{}",
        serde_json::json!({"case":"cool","slices_ns":ns,"before_weight":before,
        "after_weight":d.reclaimable(text.len_bytes()),"rebuilt_weight":full.reclaimable(text.len_bytes())})
    );
}

// A clock rather than a helper thread sets the deadline, avoiding wake-up
// latency. A response includes the next cancellation check and cleanup.
fn cancelled() {
    use std::{cell::Cell, time::Duration};
    for count in [1usize, 10] {
        let mut builder = violet_core::RopeBuilder::new();
        for _ in 0..(count << 20).div_ceil(MIX.len()) {
            builder.append(MIX)
        }
        let t = builder.finish();
        let mut observations = vec![];
        for budget in [250u64, 1_000, 2_000] {
            let start = Instant::now();
            let limit = start + Duration::from_micros(budget);
            let polled = Cell::new(None);
            let d = Document::markdown(&t, || {
                let now = Instant::now();
                if now < limit {
                    return false;
                }
                if polled.get().is_none() {
                    polled.set(Some(now))
                }
                true
            });
            let end = Instant::now();
            if let Some(when) = polled.get() {
                assert!(d.rows.is_empty());
                observations.push(serde_json::json!({"requested_us":budget,
                    "first_poll_us":(when-limit).as_micros(),"response_us":(end-limit).as_micros()}))
            } else {
                observations.push(serde_json::json!({"requested_us":budget,"completed_us":(end-start).as_micros()}))
            }
        }
        println!(
            "{}",
            serde_json::json!({"bytes":t.len_bytes(),"samples":observations})
        )
    }
}
