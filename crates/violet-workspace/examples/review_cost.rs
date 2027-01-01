//! Synthetic UTF-8 path ranking and open-Rope scanning. No disk walk or server.
use std::{hint::black_box, path::PathBuf, time::Instant};
use violet_core::Rope;
use violet_workspace::{
    Workspace, quick_hits,
    review::{OpenText, Query, Version},
};

fn observe(name: &str, unit: &str, bytes: usize, mut work: impl FnMut() -> [usize; 3]) {
    let check = black_box(work());
    let time: [u128; 4] = std::array::from_fn(|_| {
        let start = Instant::now();
        let got = black_box(work());
        let t = start.elapsed().as_nanos();
        assert_eq!(got, check);
        t
    });
    println!(
        "{}",
        serde_json::json!({"name":name,"unit":unit,"bytes":bytes,"check":check,"time_ns":time})
    );
}
fn main() {
    let paths: Vec<_> = (0..16384)
        .map(|i| {
            let area = if i % 499 == 0 {
                "统计学/概念"
            } else {
                "中英文排版与测试/笔记库"
            };
            PathBuf::from(format!("{area}/观测记录-{i:05}.md"))
        })
        .collect();
    let bytes = paths.iter().map(|p| p.as_os_str().len()).sum();
    for (name, q) in [
        ("sparse", "统学"),
        ("missing", "公式图例"),
        ("latin", "013md"),
    ] {
        observe(name, "paths", bytes, || {
            let hits = quick_hits(&[], paths.iter(), q);
            [
                hits.len(),
                hits.iter().map(|v| v.score as usize).sum(),
                hits.iter().map(|v| v.label.len()).sum(),
            ]
        })
    }
    let text = "每一行混排中文、English 和标点“示例”，双链、公式 $x$ 与普通文字会交替出现。\r\n"
        .repeat(160);
    let text = (text + "测量后再检查统计结果。\n").repeat(64);
    let files = [(
        PathBuf::from("demo.md"),
        OpenText {
            text: Rope::from_str(&text),
            hash: [0; 32],
            version: Version {
                generation: 1,
                revision: 2,
            },
            base_line: 3,
            dirty: true,
            writable: false,
        },
    )];
    let mut fs = Workspace::default();
    for (name, needle, regex) in [
        ("sparse", "统计", false),
        ("missing", "测量示例", false),
        ("expression", "测量.*结果", true),
    ] {
        let q = Query {
            needle: needle.into(),
            regex,
            only_open: true,
            ..Default::default()
        }
        .compile()
        .unwrap();
        observe(name, "buffer", text.len(), || {
            let mut checksum = 0;
            let report = q
                .run(&mut fs, &[], &files, &Default::default(), |hits| {
                    for h in hits {
                        checksum += h.location.line + h.location.column + h.location.range.start;
                    }
                })
                .unwrap();
            [report.hits, report.skipped, checksum]
        });
    }
}
