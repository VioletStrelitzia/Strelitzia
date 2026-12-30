//! Run one workload per process to keep peak RSS attributable to that workload.
use std::{fs::File, hint::black_box, io::Write, time::Instant};
use violet_core::{Buffer, Edit, Rope, Selection, Transaction, find};
use violet_document::{Document, Mode, Pending};
use violet_workspace::{load, save};

// hygiene: allow-long(reason="The benchmark runs each fixture against the same timing and allocation setup.")
fn main() -> anyhow::Result<()> {
    let task = std::env::args().nth(1).unwrap_or_default();
    let elapsed = match task.as_str() {
        "md-parse" | "md-wide" | "md-table" => {
            let sample = match task.as_str() {
                "md-wide" => format!("{} **bold** [link](abc.md)\n\n", "正文".repeat(64)),
                "md-table" => "| **name** | 中文 | `cell` |\n".into(),
                _ => "正文 **粗体** 和 [链接](example.md) 与 `code`。\n\n".into(),
            };
            let header = if task == "md-table" {
                "| A | B | C |\n| --- | --- | --- |\n"
            } else {
                ""
            };
            let count = if task == "md-wide" { 4000 } else { 20_000 };
            let text = Rope::from_str(&format!("{header}{}", sample.repeat(count)));
            let start = Instant::now();
            let doc = Document::markdown(&text, || false);
            let elapsed = start.elapsed();
            assert!(doc.rows.len() >= count);
            let at = if task == "md-table" {
                count + 1
            } else {
                count * 2 - 2
            };
            let visible = doc.line(&text, at, Mode::Reading, None, 0);
            if task == "md-table" {
                assert_eq!(visible.cells.len(), 3);
            } else {
                assert!(!visible.text.is_empty());
            }
            if std::env::var_os("VIOLET_TRACE").is_some() {
                eprintln!("estimated bytes {}", doc.cache_weight(text.len_bytes()));
            }
            black_box(doc);
            elapsed
        }
        "open-search" => {
            let docs = (0..64)
                .map(|i| {
                    Rope::from_str(&format!(
                        "File {i}\n{}Needle\n",
                        "中文 log entry\n".repeat(256)
                    ))
                })
                .collect::<Vec<_>>();
            let options = find::Options {
                ignore_case: true,
                whole_word: false,
            };
            let start = Instant::now();
            for _ in 0..10 {
                let mut query = find::Query::new(black_box("needle"), options).unwrap();
                for text in &docs {
                    let hits = query.matches(text, || false);
                    assert_eq!(hits.len(), 1);
                    black_box(find::preview(text, &hits[0]));
                }
            }
            start.elapsed()
        }
        "next-near" | "next-far" => {
            let mut text = Rope::from_str(&"0123456789abcde\n".repeat(65_536));
            let at = if task == "next-near" {
                64
            } else {
                text.len_bytes()
            };
            text.insert(at, "needle");
            text.insert(0, "needle");
            let start = Instant::now();
            for _ in 0..100 {
                let hit =
                    find::next_literal(&text, 0..6, 6, text.len_bytes(), || false).map(|r| r.start);
                assert_eq!(black_box(hit), Some(at + 6));
            }
            start.elapsed()
        }
        "tail-idle" => {
            let dir = tempfile::tempdir_in("target")?;
            let path = dir.path().join("test.log");
            std::fs::write(&path, "log entry\n".repeat(10000))?;
            let mut files = violet_workspace::Workspace::default();
            let token = violet_workspace::Cancel::default();
            let first = files.poll_tail(&path, None, &token)?.unwrap();
            let start = Instant::now();
            for _ in 0..100 {
                assert!(files.poll_tail(&path, Some(&first), &token)?.is_none());
            }
            start.elapsed()
        }
        "inline" => {
            let text = Rope::from_str(&"**字** `x` ".repeat(1000));
            let doc = Document::markdown(&text, || false);
            let start = Instant::now();
            for _ in 0..20 {
                let row = doc.line(&text, 0, Mode::Reading, None, 0);
                assert_eq!(row.text.len(), 6000);
                black_box(row);
            }
            start.elapsed()
        }
        "md-edit" | "link-edit" | "mixed-edit" | "code-edit" => {
            let md = task != "code-edit";
            let unit = match task.as_str() {
                "mixed-edit" => "# Heading\n\nA **small** paragraph.\n\n~~~json\n[1,2,3]\n~~~\n\n",
                "link-edit" => "A [link](https://example.org/path) small paragraph.\n\n",
                "md-edit" => "A **small** paragraph.\n\n",
                _ => "def test(x):\n    return x + 42\n\n",
            };
            let count = if task == "mixed-edit" { 2_000 } else { 20_000 };
            let mut text = Rope::from_str(&unit.repeat(count));
            let parse = |text: &Rope, prior: Option<(&Document, &Pending)>| {
                if md {
                    prior.map_or_else(
                        || Document::markdown(text, || false),
                        |(doc, p)| doc.update_markdown(text, p, || false).document,
                    )
                } else {
                    Document::code("py", text, prior, || false)
                }
            };
            let prior = parse(&text, None);
            let at = unit.len() * (count / 2) + unit.find(if md { "small" } else { "42" }).unwrap();
            text.insert(at, "1");
            let mut pending = Pending::default();
            pending.record(
                &text,
                text.len_lines(),
                &[violet_core::Change {
                    range: at..at,
                    inserted: 1,
                }],
            );
            let start = Instant::now();
            let updated = parse(&text, Some((&prior, &pending)));
            let elapsed = start.elapsed();
            let full = parse(&text, None);
            assert_eq!(updated.outline, full.outline);
            assert_eq!(updated.folds, full.folds);
            assert_eq!(updated.colors, full.colors);
            assert_eq!(updated.rows.len(), full.rows.len());
            let n = text.byte_to_line(at);
            for i in [
                0,
                n,
                n + 2,
                n + 3,
                text.len_lines() - 4,
                text.len_lines() - 2,
            ] {
                assert_eq!(
                    format!("{:?}", updated.line(&text, i, Mode::Reading, None, 0)),
                    format!("{:?}", full.line(&text, i, Mode::Reading, None, 0))
                );
            }
            elapsed
        }
        "load" | "save" => {
            let dir = tempfile::tempdir_in("target")?;
            let path = dir.path().join("input.txt");
            let mut input = File::create(&path)?;
            let block = "0123456789abcde\n".repeat(4096);
            for _ in 0..1024 {
                input.write_all(block.as_bytes())?;
            }
            drop(input);
            let start = Instant::now();
            let file = load(&path, 0)?;
            let loaded = start.elapsed();
            assert_eq!(file.rope.len_bytes(), 64 << 20);
            if task == "load" {
                loaded
            } else {
                let start = Instant::now();
                let hash = save(&dir.path().join("output.txt"), &file.rope, false, None)?;
                let elapsed = start.elapsed();
                assert_eq!(hash, file.hash);
                elapsed
            }
        }
        "code" => {
            let text = Rope::from_str(&"def test(x):\n    return x + 42\n\n".repeat(20_000));
            let start = Instant::now();
            let doc = Document::code("py", &text, None, || false);
            let elapsed = start.elapsed();
            assert_eq!(doc.colors.len(), 100_000);
            elapsed
        }
        "project" | "dense" => {
            let (text, doc, iterations) = if task == "dense" {
                let text = Rope::from_str(&"[1,2,3,4,5,6,7,8,9,0]".repeat(280));
                let doc = Document::code("json", &text, None, || false);
                assert!(!doc.colors.is_empty());
                (text, doc, 20)
            } else {
                (
                    Rope::from_str(&"0123456789abcde\n".repeat(20_000)),
                    Document::default(),
                    400_000,
                )
            };
            let start = Instant::now();
            for index in 0..iterations {
                black_box(doc.line(&text, index % text.len_lines(), Mode::Source, None, 0));
            }
            start.elapsed()
        }
        "find" | "find-long" | "find-dense" => {
            let (input, query, count) = match task.as_str() {
                "find" => ("0123456789abcde\n".repeat(655_360), "needle", 1),
                "find-long" => ("0123456789abcdef".repeat(655_360), "needle", 1),
                _ => ("a 文 ".repeat(10_001), "文", find::LIMIT + 1),
            };
            let mut text = Rope::from_str(&input);
            drop(input);
            text.insert(text.len_chars(), "needle");
            let start = Instant::now();
            let matches = find::search(&text, query, Default::default(), || false)
                .map_err(anyhow::Error::msg)?;
            for hit in matches.iter().take(12) {
                black_box(find::preview(&text, hit));
            }
            let elapsed = start.elapsed();
            assert_eq!(matches.len(), count);
            if count == 1 {
                assert_eq!(matches[0].start, 10 << 20);
            }
            elapsed
        }
        "replace" | "replace-long" => {
            let mut buffer = Buffer::new(Rope::from_str(&"rate\n".repeat(find::LIMIT)));
            let mut selection = vec![Selection::at(0)];
            let value = if task == "replace" {
                "speed".to_owned()
            } else {
                "x".repeat(1024)
            };
            let hits = find::search(buffer.text(), "rate", Default::default(), || false)
                .map_err(anyhow::Error::msg)?;
            let start = Instant::now();
            let edits = hits
                .into_iter()
                .map(|range| Edit {
                    range,
                    replacement: &value,
                })
                .collect();
            let tx = Transaction {
                base_revision: buffer.revision(),
                edits,
            };
            let changes = buffer
                .apply(&mut selection, tx)
                .map_err(anyhow::Error::msg)?;
            let elapsed = start.elapsed();
            assert_eq!(changes.len(), find::LIMIT);
            assert_eq!(buffer.text().len_bytes(), (value.len() + 1) * find::LIMIT);
            assert_eq!(buffer.text().line(find::LIMIT - 1), format!("{value}\n"));
            elapsed
        }
        _ => anyhow::bail!(
            "Expected load, save, code, project, dense, inline, md-edit, code-edit, find[-long|-dense] or replace[-long]"
        ),
    };
    println!("{task} {elapsed:?}");
    Ok(())
}
