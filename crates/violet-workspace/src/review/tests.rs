use super::*;
mod filenames;
use crate::{EDIT_LIMIT, load, save};
use std::collections::HashMap;
use violet_core::{Buffer, Selection};

fn run(q: Query, dir: &Path, open: &[(PathBuf, OpenText)]) -> Result<(Report, Vec<SearchHit>)> {
    let mut hits = vec![];
    let report = q.compile()?.run(
        &mut Workspace::default(),
        &[dir.into()],
        open,
        &Cancel::default(),
        |s| hits.extend(s),
    )?;
    Ok((report, hits))
}
fn query() -> Query {
    Query {
        needle: "(cat)([0-9])".into(),
        replacement: Some("兔🐇 $2".into()),
        regex: true,
        word: true,
        include: "*.md,*.rs".into(),
        exclude: "skip.*".into(),
        ..Default::default()
    }
}

#[test]
fn every_occurrence_has_a_unicode_location_and_a_reversible_buffer_edit() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = crate::canonicalize(d.path())?;
    let p = root.join("中文.md");
    let raw = "\u{feff}头🦀 cat1 CAT2 cat42\r\ncat3\r\n";
    fs::write(&p, raw)?;
    fs::write(root.join("skip.rs"), raw)?;
    fs::write(root.join("other.txt"), raw)?;
    let (report, mut hits) = run(query(), &root, &[])?;
    assert_eq!(report.hits, 3);
    assert_eq!(
        hits.iter()
            .map(|h| (h.location.line, h.location.column))
            .collect::<Vec<_>>(),
        [(1, 4), (1, 9), (2, 1)]
    );
    assert_eq!(&hits[1].preview.text[hits[1].preview.focus.clone()], "CAT2");
    let next = hits[1].changed.as_ref().unwrap();
    assert_eq!(&next.text[next.focus.clone()], "兔🐇 2");
    hits[1].checked = false;
    let result = ChangeSet::selected(&hits)?.stage(HashMap::new(), &root, &Cancel::default())?;
    assert_eq!(result.len(), 1);
    let mut stage = result.into_iter().next().unwrap();
    let before = stage.loaded.take().unwrap();
    let mut b = Buffer::new(before.rope);
    let mut sel = vec![Selection::at(0)];
    assert!(b.accepts(&stage.edit));
    b.commit(&mut sel, stage.edit).unwrap();
    assert_eq!(b.text().to_string(), "头🦀 兔🐇 1 CAT2 cat42\r\n兔🐇 3\r\n");
    assert_eq!(fs::read(&p)?, raw.as_bytes());
    let hash = save(&p, b.text(), before.bom, Some(before.hash))?;
    b.history(&mut sel, false);
    save(&p, b.text(), before.bom, Some(hash))?;
    assert_eq!(fs::read(&p)?, raw.as_bytes());
    Ok(())
}

#[test]
fn overlay_and_atomic_preflight_reject_stale_draft_disk_and_revision() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    let a = root.join("a.md");
    let b = root.join("b.md");
    fs::write(&a, "untouched")?;
    fs::write(&b, "cat8")?;
    let mut buf = Buffer::new(load(&a, 0)?.rope);
    let mut sel = vec![Selection::at(0)];
    buf.replace(&mut sel, "cat5 ");
    let doc = OpenText {
        text: buf.text().clone(),
        version: Version {
            generation: 2,
            revision: 1,
        },
        hash: crate::fingerprint(&a)?,
        base_line: 0,
        dirty: true,
        writable: true,
    };
    let open = [(a.clone(), doc)];
    let (_, hits) = run(query(), &root, &open)?;
    assert_eq!(hits.len(), 2);
    let stage = || {
        ChangeSet::selected(&hits)?.stage(
            open.clone().into_iter().collect(),
            &root,
            &Cancel::default(),
        )
    };
    let current = stage()?;
    assert_eq!(current.len(), 2);
    buf.replace(&mut sel, "!");
    assert!(!buf.accepts(&current[0].edit));
    crate::journal(&root, &b, Some((buf.text(), crate::fingerprint(&b)?)))?;
    assert!(stage().is_err());
    crate::journal(&root, &b, None)?;
    fs::write(&b, "dog8")?;
    assert!(stage().is_err());
    assert_eq!(fs::read_to_string(a)?, "untouched");
    assert_eq!(fs::read_to_string(b)?, "dog8");
    Ok(())
}

#[test]
fn bounded_batches_skips_and_invalid_patterns() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    fs::write(root.join("big.md"), "cat7 ".repeat(LIMIT + 1))?;
    let (report, hits) = run(query(), &root, &[])?;
    assert_eq!(hits.len(), LIMIT);
    assert!(report.limited);
    assert!(
        run(
            Query {
                needle: "(".into(),
                ..query()
            },
            &root,
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            Query {
                include: "[".into(),
                ..query()
            },
            &root,
            &[]
        )
        .is_err()
    );
    assert!(ChangeSet::selected(&[]).is_err());
    fs::write(root.join("big.md"), "cat9\0")?;
    assert_eq!(run(query(), &root, &[])?.1.len(), 0);
    assert!(expand("$1$1", &Regex::new("(abc)")?.captures("abc").unwrap(), 5).is_err());
    Ok(())
}

#[test]
fn one_hundred_files_stage_only_if_every_identity_still_matches() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = crate::canonicalize(dir.path())?;
    for i in 0..100 {
        fs::write(root.join(format!("sample{i}.md")), "cat1 🖋 cat2\n")?;
    }
    let (_, hits) = run(query(), &root, &[])?;
    let stage = |cancel: &Cancel| ChangeSet::selected(&hits)?.stage(HashMap::new(), &root, cancel);
    let stop = Cancel::default();
    assert_eq!(stage(&stop)?.len(), 100);
    let f = root.join("sample0.md");
    let old = root.join("before");
    fs::rename(&f, &old)?;
    fs::copy(&old, &f)?;
    assert!(
        stage(&stop).is_err(),
        "new file has identical contents but a different ID"
    );
    fs::remove_file(&f)?;
    fs::rename(&old, &f)?;
    fs::hard_link(&f, &old)?;
    assert!(stage(&stop).is_err(), "link count increased");
    fs::remove_file(&old)?;
    stop.stop();
    assert!(stage(&stop).is_err());
    assert_eq!(fs::read_to_string(&f)?, "cat1 🖋 cat2\n");
    Ok(())
}

#[test]
fn streamed_files_match_buffers_through_scalar_and_line_boundaries() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    let path = root.join("灯塔.md");
    // Put every kind of break and the 4-byte scalar on both sides of a block edge.
    for edge in 0..5 {
        let mut body = "a".repeat((64 << 10) - 4 - edge);
        for separator in [
            "\r\n", "\r", "\n", "\x0b", "\x0c", "\u{85}", "\u{2028}", "\u{2029}",
        ] {
            body.push_str(separator);
            body.push_str("灯塔🌊 Foo1 foo2 ");
            body.push_str(&"b".repeat((64 << 10) - "灯塔🌊 Foo1 foo2 ".len() - separator.len()));
        }
        body.push_str("🌊Foo3\r\n尾\r\n");
        let raw = format!("\u{feff}{body}");
        fs::write(&path, raw.as_bytes())?;
        let hash = *blake3::hash(raw.as_bytes()).as_bytes();
        let open = [(
            path.clone(),
            OpenText {
                text: Rope::from_str(&body),
                version: Version {
                    generation: 1,
                    revision: 1,
                },
                hash,
                base_line: 0,
                dirty: false,
                writable: true,
            },
        )];
        for q in [
            Query {
                needle: "(foo)([0-9])".into(),
                word: false,
                ..query()
            },
            Query {
                needle: "灯塔🌊".into(),
                ..Default::default()
            },
            Query {
                needle: "^$".into(),
                regex: true,
                ..Default::default()
            },
        ] {
            let (_, disk) = run(q.clone(), &root, &[])?;
            let (_, memory) = run(q, &root, &open)?;
            assert!(!disk.is_empty());
            assert_eq!(disk.len(), memory.len());
            for (a, b) in disk.iter().zip(memory.iter()) {
                let x = &a.location;
                let y = &b.location;
                assert_eq!(x.source.hash, hash);
                assert_eq!((&x.range, x.line, x.column), (&y.range, y.line, y.column));
                assert_eq!(a.preview.text, b.preview.text);
                assert_eq!(a.preview.focus, b.preview.focus);
                assert_eq!(a.replacement, b.replacement);
            }
        }
    }
    Ok(())
}

#[test]
fn stream_discards_invalid_tail_before_publication_and_replacement() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    let path = root.join("stream.md");
    for bad in [&b"\0"[..], b"\xe2\x82", b"\xff"] {
        let mut raw = b"cat4 cat2\n".repeat(11_000);
        raw.extend_from_slice(bad);
        fs::write(&path, raw)?;
        let (report, hits) = run(query(), &root, &[])?;
        assert_eq!((report.skipped, report.hits, report.limited), (1, 0, false));
        assert!(hits.is_empty());
    }
    let raw = format!("\u{feff}cat1\r\n{}\r\ncat2\n", "长".repeat(80_000));
    fs::write(&path, &raw)?;
    let (_, hits) = run(query(), &root, &[])?;
    assert_eq!(hits.len(), 2);
    let staged = ChangeSet::selected(&hits)?.stage(HashMap::new(), &root, &Cancel::default())?;
    assert_eq!(staged[0].hash, *blake3::hash(raw.as_bytes()).as_bytes());
    assert_eq!(fs::read(&path)?, raw.as_bytes());
    fs::write(&path, raw.replace("cat1", "cat3"))?;
    assert!(
        ChangeSet::selected(&hits)?
            .stage(HashMap::new(), &root, &Cancel::default())
            .is_err()
    );
    Ok(())
}

#[test]
fn overlong_line_is_skipped_once_without_losing_the_next_hit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = crate::canonicalize(dir.path())?;
    let mut text = "x".repeat(LINE_LIMIT - 4);
    text.push_str("cat1\r\n");
    let second = text.len();
    text.push_str(&"y".repeat(LINE_LIMIT + 1));
    text.push_str("cat2\u{2028}");
    let last = text.len();
    text.push_str("cat3");
    fs::write(root.join("lines.md"), &text)?;
    let (report, hits) = run(
        Query {
            word: false,
            ..query()
        },
        &root,
        &[],
    )?;
    assert_eq!(report.skipped, 1);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].location.range.end, second - 2);
    assert_eq!(hits[1].location.range.start, last);
    assert_eq!(hits[1].location.line, 3);
    Ok(())
}

#[test]
fn provisional_cap_and_replacement_error_are_not_published_for_binary_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = crate::canonicalize(dir.path())?;
    let mut raw = b"cat4\n".repeat(16_000);
    raw.push(0xff);
    fs::write(root.join("binary.md"), raw)?;
    let (report, hits) = run(
        Query {
            replacement: Some("${bad".to_string()),
            ..query()
        },
        &root,
        &[],
    )?;
    assert!(hits.is_empty());
    assert_eq!(report.skipped, 1);
    Ok(())
}

#[test]
fn paused_root_is_pruned_before_descent_even_with_an_active_parent() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = crate::canonicalize(d.path())?;
    let inside = root.join("books");
    fs::create_dir_all(inside.join("notes"))?;
    let kept = root.join("target.md");
    let hidden = inside.join("notes/target.md");
    fs::write(&kept, "target")?;
    fs::write(&hidden, "target")?;
    let roots = vec![root.clone(), inside.clone()];
    let cache = PathCache::default();
    let stop = Cancel::default();
    let mut all = Workspace::default();
    let paused = crate::PausedFolders::new(vec![inside.clone()]);
    let mut filtered = all.excluding(paused.clone());
    assert!(paused.intersects(&root));
    assert!(!paused.blocks(&kept));
    assert!(paused.blocks(&hidden));
    assert!(!paused.blocks(&root.join("bookshelf")));
    // Warm and reuse the same path cache before, during, and after pause.
    for (view, count) in [(&mut all, 2), (&mut filtered, 1)] {
        assert_eq!(cache.best(view, &roots, "target", &stop, 16)?.len(), count);
        let mut paths = vec![];
        let mut matches = vec![];
        let stats = Query {
            needle: "target".into(),
            ..Default::default()
        }
        .compile()?
        .search(
            view,
            &roots,
            std::iter::empty(),
            &stop,
            SearchTarget::Both,
            |b| match b {
                Batch::Names(names) => paths.extend(names.into_iter().map(|h| h.path)),
                Batch::Contents(rows) => {
                    matches.extend(rows.into_iter().map(|h| h.location.source.path.clone()))
                }
            },
        )?;
        assert_eq!((stats.names, stats.hits), (count, count));
        assert_eq!(paths, matches);
        if count == 1 {
            assert_eq!(paths, [kept.clone()]);
        }
    }
    assert_eq!(cache.best(&mut all, &roots, "target", &stop, 16)?.len(), 2);
    let (notes, limited) = local_paths(&roots, &paused, &stop, |_| true)?;
    assert_eq!(notes, [kept]);
    assert!(!limited);
    Ok(())
}

#[test]
fn directory_snapshot_never_reuses_contents_or_paused_entries() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    let roots = std::slice::from_ref(&root);
    let book = root.join("folder");
    std::fs::create_dir(&book)?;
    let path = book.join("sample.md");
    std::fs::write(&path, "sample")?;
    let cache = PathCache::default();
    let stop = Cancel::default();
    let mut store = Workspace::default().with_paths(Some(cache.clone()));
    let pattern = Query {
        needle: "sample".into(),
        ..Default::default()
    }
    .compile()?;
    let scan = |workspace: &mut Workspace, target: SearchTarget| {
        pattern.search(workspace, roots, std::iter::empty(), &stop, target, |_| {})
    };
    let names = scan(&mut store, SearchTarget::Names)?;
    assert_eq!(
        (names.names, names.local_opens, names.payload_bytes),
        (1, 0, 0)
    );
    assert!(cache.allocated() > 0);
    let both = scan(&mut store, SearchTarget::Both)?;
    assert_eq!((both.names, both.hits, both.payload_bytes), (1, 1, 6));
    std::fs::write(&path, "different")?;
    let changed = scan(&mut store, SearchTarget::Both)?;
    assert_eq!(
        (changed.names, changed.hits, changed.payload_bytes),
        (1, 0, 9)
    );
    let paused = crate::PausedFolders::new(vec![book]);
    let report = scan(&mut store.excluding(paused.clone()), SearchTarget::Both)?;
    assert_eq!((report.local_opens, report.names), (0, 0));
    assert!(
        local_paths_with(Some(cache.clone()), roots, &paused, &stop, |_| true)?
            .0
            .is_empty()
    );
    cache.invalidate();
    assert_eq!(
        local_paths_with(Some(cache), roots, &Default::default(), &stop, |_| true)?.0,
        [path]
    );
    Ok(())
}

#[test]
fn open_rope_and_literal_paths_match_line_reference_across_utf8_seams() -> Result<()> {
    let mut body = String::from("\r\n");
    for i in 0..512 {
        let br = [
            "\n", "\r\n", "\u{85}", "\x0b", "\x0c", "\u{2029}", "\u{2028}", "\r",
        ][i % 8];
        body.push_str(&format!(
            "📷 {}“甲”统计统计 ABC Kß测量？{i}{br}",
            "甲乙丙".repeat(i % 27)
        ));
    }
    let text = Rope::from_str(&body);
    let open = [(
        PathBuf::from("sample.md"),
        OpenText {
            text: text.clone(),
            version: Version {
                generation: 1,
                revision: 2,
            },
            hash: [0; 32],
            base_line: 73,
            dirty: true,
            writable: false,
        },
    )];
    for (needle, exact_case, word, regex) in [
        ("统计", false, false, false),
        ("测量？", true, false, false),
        ("A", true, false, false),
        ("k", false, false, false),
        ("ABC", false, true, false),
        ("^|统计|$", false, false, true),
        ("(?P<word>甲乙)丙$", false, false, true),
    ] {
        let query = Query {
            needle: needle.into(),
            exact_case,
            word,
            regex,
            only_open: true,
            ..Default::default()
        };
        let mut expression = if regex {
            needle.to_string()
        } else {
            regex::escape(needle)
        };
        if word {
            expression = format!(r"\b{{start-half}}(?:{expression})\b{{end-half}}");
        }
        let re = RegexBuilder::new(&expression)
            .case_insensitive(!exact_case)
            .build()?;
        let mut expected = vec![];
        let mut offset = 0;
        for (i, piece) in text.lines().enumerate() {
            let row = piece.to_string();
            let literal = row
                .trim_end_matches(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}', '\x0b', '\x0c']);
            for m in re.find_iter(literal) {
                expected.push((
                    offset + m.start()..offset + m.end(),
                    i + 74,
                    literal[..m.start()].chars().count() + 1,
                ));
            }
            offset += row.len();
        }
        let (_, hits) = run(query, Path::new("."), &open)?;
        let actual = hits
            .into_iter()
            .map(|hit| (hit.location.range, hit.location.line, hit.location.column))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{needle}");
    }
    Ok(())
}
