//! Generated in the same process as the Rope. No temporary 100 MiB file or
//! contiguous parser input. Times begin *after* the text buffer is ready.
use super::*;
use serde_json::json;
use violet_core::{Buffer, RopeBuilder, Selection};
use violet_markdown::{LARGE_THRESHOLD, SCRATCH_BUDGET, WINDOW_BUDGET};

const PREFIX: &str = "参阅 [远处定义][late]。\n\n";
const END: &str = "\n\n[late]: @books/observation.pdf#page=7\n\n# 末页\n\n末行 **确认**\n";
const GRID: &str = "| 测量 | 记录 |\n|---|---|\n| 七 | [例](note.md) |\n\n";
const FENCE: &str = "```text\n\n**原样**\n# 围栏内部\n```\n\n";

fn generated(size: usize) -> (Rope, usize, String) {
    let unit = format!("{MIX}{GRID}{FENCE}{}", PROSE.repeat(68));
    let n = (size - PREFIX.len() - END.len()) / unit.len();
    let mut builder = RopeBuilder::new();
    builder.append(PREFIX);
    for _ in 0..n {
        builder.append(&unit)
    }
    let tail = size - n * unit.len() - PREFIX.len() - END.len();
    builder.append(&"\n".repeat(tail.min(2)));
    if tail > 2 {
        builder.append(&"v".repeat(tail - 3));
        builder.append("\n")
    }
    builder.append(END);
    let t = builder.finish();
    assert_eq!(t.len_bytes(), size);
    (t, n, unit)
}
fn one(size: usize, measure_heap: bool) {
    let (t, n, unit) = generated(size);
    let large = size > LARGE_THRESHOLD;
    let expected = Rope::from_str(&unit);
    let control = Document::markdown(&expected, || false);
    let mut preview = None;
    let start = Instant::now();
    let first = Document::progressive(
        &t,
        0..38,
        || false,
        |_, doc| {
            if preview.is_none() {
                preview = Some(start.elapsed().as_micros());
                assert!(doc.line(&t, 2, Mode::Reading, None, 0).row.heading > 0);
                if large {
                    assert!(
                        doc.line(&t, 0, Mode::Reading, None, 0)
                            .text
                            .contains("[late]")
                    )
                }
            }
        },
    );
    let finish = start.elapsed().as_micros();
    assert_eq!(first.window_stats().is_some(), large);
    assert!(
        first
            .line(&t, 0, Mode::Reading, None, 0)
            .row
            .marks
            .iter()
            .any(|m| m.link.as_deref() == Some("@books/observation.pdf#page=7"))
    );
    let visits = [0, n / 2, n - 1];
    let mut jump = Vec::new();
    let mut probes = 0;
    let mut retained = first.reclaimable(size);
    for at in visits {
        let pos = PREFIX.len() + unit.len() * at;
        let row = t.byte_to_line(pos);
        let target = row..row + 42;
        let view;
        let sample = if large {
            let before = Instant::now();
            view = first.markdown_windows(
                &t,
                &Pending::default(),
                &[target.clone(), 0..16],
                &|| false,
                |_| unreachable!(),
            );
            jump.push(before.elapsed().as_micros());
            let w = view.window_stats().unwrap();
            assert_eq!(w.scanned_bytes, 0);
            assert!(view.window_covers(target.clone()) && view.window_covers(0..10));
            retained = retained.max(view.reclaimable(size));
            &view
        } else {
            &first
        };
        for r in 0..42 {
            for mode in [Mode::Source, Mode::Live, Mode::Reading] {
                let local = expected.line_to_byte(r);
                let mut a = control.line(&expected, r, mode, Some(local), 0);
                let b = sample.line(&t, row + r, mode, Some(pos + local), 0);
                a.relocate(a.start + pos);
                if let Some(table) = a.row.table.as_mut() {
                    let v = std::sync::Arc::make_mut(table);
                    v.lines = row + v.lines.start..row + v.lines.end
                }
                assert_eq!(a, b, "unit {at}, line {r}, {mode:?}");
                probes += 1;
            }
        }
    }
    let mut b = Buffer::new(t.clone());
    let at = PREFIX.len() + unit.find("这是").unwrap() + 3;
    let mut selection = vec![Selection {
        anchor: at,
        head: at + 3,
    }];
    let mut p = Pending::default();
    let change = b.replace(&mut selection, "新");
    p.record(b.text(), t.len_lines(), &change);
    let before = Instant::now();
    let current = first.update_markdown(b.text(), &p, || false);
    let edit_us = before.elapsed().as_micros();
    let line = t.byte_to_line(at);
    assert!(
        current
            .document
            .line(b.text(), line, Mode::Reading, None, 0)
            .text
            .contains("这新研")
    );
    assert!(current.delta.stats.parsed_bytes < 65536);
    if large {
        assert_eq!(current.document.window_stats().unwrap().scanned_bytes, 0)
    }
    let undo = b.history(&mut selection, false);
    assert!(!undo.is_empty() && !b.dirty() && b.text() == &t);
    assert_eq!(b.text().len_bytes(), size);
    let mut transition = None;
    if (LARGE_THRESHOLD - 1..=LARGE_THRESHOLD).contains(&size) {
        selection = vec![Selection::at(at)];
        let delta = b.replace(&mut selection, "新");
        let mut edit = Pending::default();
        edit.record(b.text(), t.len_lines(), &delta);
        let start = Instant::now();
        let expanded = first.update_markdown(b.text(), &edit, || false).document;
        let grow = start.elapsed().as_micros();
        assert!(expanded.window_stats().is_some() && b.can_undo());
        let undo = b.history(&mut selection, false);
        let mut back = Pending::default();
        back.record(b.text(), t.len_lines(), &undo);
        let start = Instant::now();
        let recovered = expanded.update_markdown(b.text(), &back, || false).document;
        let shrink = start.elapsed().as_micros();
        assert!(recovered.window_stats().is_none() && b.can_redo() && !b.dirty() && b.text() == &t);
        assert_eq!(
            recovered.line(&t, line, Mode::Reading, None, 0),
            first.line(&t, line, Mode::Reading, None, 0)
        );
        transition = Some(json!({"grow_us":grow,"shrink_us":shrink,"restored":true}));
    }
    let mut newline_us = None;
    let mut rechecked = None;
    if large {
        let middle = t.line_to_byte(t.byte_to_line(PREFIX.len() + n / 2 * unit.len()) + 2) + 3;
        let mut next = t.clone();
        next.insert(next.byte_to_char(middle), "\n");
        let mut changes = Pending::default();
        changes.record(
            &next,
            t.len_lines(),
            &[Change {
                range: middle..middle,
                inserted: 1,
            }],
        );
        let here = t.byte_to_line(middle);
        let start = Instant::now();
        let moved = first.markdown_windows(&next, &changes, &[here..here + 24], &|| false, |_| {});
        newline_us = Some(start.elapsed().as_micros());
        let stats = moved.window_stats().unwrap();
        rechecked = Some(stats.scanned_bytes);
        assert!(
            stats.scanned_bytes < 65536 && stats.reused > 0 && stats.indexed == next.len_lines()
        );
        assert_eq!(moved.line(&next, here, Mode::Reading, None, 0).text, "这");
        let end = next.len_lines();
        let last = moved.markdown_windows(
            &next,
            &Pending::default(),
            &[end - 7..end],
            &|| false,
            |_| {},
        );
        assert_eq!(
            last.line(&next, end - 2, Mode::Reading, None, 0).text,
            "末行 确认"
        );
        assert!(retained <= WINDOW_BUDGET)
    }
    let mut peak = None;
    let mut held = None;
    if measure_heap {
        let (high, keep) = heap::sample(|| Document::markdown(&t, || false));
        peak = Some(high);
        held = Some(keep);
        if large {
            assert!(high <= SCRATCH_BUDGET && keep <= WINDOW_BUDGET)
        }
    }
    let stats = first.window_stats();
    println!(
        "{}",
        json!({"bytes":size,"windowed":large,"first_us":preview,"complete_us":finish,
        "checkpoints":stats.as_ref().map(|s|s.checkpoints),"verified_views":probes,
        "scan_bytes":stats.as_ref().map(|s|s.scanned_bytes),"reference_pass_bytes":stats.as_ref().map(|s|s.reference_bytes),
        "truncated":stats.as_ref().map(|s|s.truncated),"retained_estimate":retained,"peak_bytes":peak,
        "held_bytes":held,"jump_us":jump,"edit_us":edit_us,"edit_parsed":current.delta.stats.parsed_bytes,
        "transition":transition,"newline_us":newline_us,"rechecked_bytes":rechecked,"undo":true})
    );
}
pub(super) fn large() {
    let size = std::env::args()
        .nth(2)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(100 << 20);
    assert!((1 << 20..=100 << 20).contains(&size));
    one(size, std::env::args().any(|v| v == "--heap"))
}
