//! The only editable search targets are text locations.
use super::*;
use std::path::PathBuf;

fn collect<'a>(
    q: Query,
    roots: &[PathBuf],
    open: impl Iterator<Item = SearchFile<'a>>,
    target: SearchTarget,
) -> Result<(Report, Vec<NameHit>, Vec<SearchHit>)> {
    let mut names = Vec::new();
    let mut text = Vec::new();
    let summary = q.compile()?.search(
        &mut Workspace::default(),
        roots,
        open,
        &Cancel::default(),
        target,
        |batch| match batch {
            Batch::Contents(hits) => text.extend(hits),
            Batch::Names(hits) => names.extend(hits),
        },
    )?;
    assert_eq!(summary.names, names.len());
    assert_eq!(summary.hits, text.len());
    Ok((summary, names, text))
}
fn named(s: &str) -> Query {
    Query {
        needle: s.into(),
        ..Default::default()
    }
}
fn buffer(s: &str) -> OpenText {
    OpenText {
        text: Rope::from_str(s),
        version: Version {
            generation: 1,
            revision: 2,
        },
        hash: [0; 32],
        base_line: 0,
        dirty: true,
        writable: false,
    }
}
fn file<'a>(path: &'a Path, buffer: Option<&'a OpenText>) -> SearchFile<'a> {
    SearchFile {
        path,
        buffer,
        title: None,
    }
}

#[test]
fn empty_binary_and_large_names_survive_body_skips_and_respect_ignores() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    let sub = root.join("北岸");
    fs::create_dir(&sub)?;
    fs::write(root.join(".gitignore"), "北岸忽略.md\n")?;
    fs::write(root.join("北岸忽略.md"), "")?;
    fs::write(root.join("北岸空白.md"), "")?;
    fs::write(sub.join("位置.png"), b"\xff\0")?;
    fs::write(sub.join("北岸🦀.png"), b"\xff\0")?;
    fs::File::create(sub.join("北岸大文件.log"))?.set_len(EDIT_LIMIT + 1)?;
    let roots = [root, sub];
    let (report, names, text) = collect(
        named("北岸"),
        &roots,
        std::iter::empty(),
        SearchTarget::Both,
    )?;
    assert!(text.is_empty());
    assert_eq!(names.len(), 3);
    assert_eq!(report.skipped, 3);
    assert!(
        names
            .iter()
            .all(|m| &m.preview.text[m.preview.focus.clone()] == "北岸")
    );
    let (report, names, _) = collect(
        named("北岸"),
        &roots,
        std::iter::empty(),
        SearchTarget::Names,
    )?;
    assert_eq!(report.skipped, 0);
    assert_eq!(names.len(), 3);
    Ok(())
}

#[test]
fn names_use_the_same_pattern_and_filters_but_never_generate_changes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = crate::canonicalize(temp.path())?;
    let target = root.join("cat2-cat2.md");
    fs::write(&target, "CAT2 cat2")?;
    fs::write(root.join("skip.cat2.md"), "")?;
    fs::write(root.join("cat2.txt"), "")?;
    fs::write(root.join("mycat2.rs"), "")?;
    fs::write(root.join("Cat3.md"), "")?;
    let q = Query {
        replacement: None,
        exact_case: true,
        ..query()
    };
    let (report, names, hits) = collect(
        q,
        std::slice::from_ref(&root),
        std::iter::empty(),
        SearchTarget::Both,
    )?;
    assert_eq!((report.names, report.hits), (1, 1));
    assert_eq!(names[0].path, target);
    assert_eq!(hits[0].location.range, 5..9);
    let (report, _, hits) = collect(
        query(),
        std::slice::from_ref(&root),
        std::iter::empty(),
        SearchTarget::Both,
    )?;
    assert_eq!((report.names, report.hits), (0, 2));
    assert!(
        hits.iter()
            .all(|h| h.checked && h.location.source.path == target)
    );
    assert_eq!(fs::read_to_string(target)?, "CAT2 cat2");
    Ok(())
}

#[test]
fn open_tabs_include_visible_titles_images_and_unsaved_text() -> Result<()> {
    let edited = buffer("正文有🦀，也有🦀");
    let tabs = [
        file(Path::new("目录/🦀.csv"), Some(&edited)),
        file(Path::new("🦀.png"), None),
        SearchFile {
            path: Path::new("internal"),
            title: Some("未命名🦀"),
            buffer: None,
        },
    ];
    let q = Query {
        only_open: true,
        ..named("🦀")
    };
    let (_, names, hits) = collect(q.clone(), &[], tabs.into_iter(), SearchTarget::Both)?;
    assert_eq!(names.len(), 3);
    assert_eq!(names[2].preview.text, "未命名🦀");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].location.source.version, Some(edited.version));
    let (_, names, hits) = collect(
        q,
        &[],
        std::iter::once(file(Path::new("🦀.csv"), Some(&edited))),
        SearchTarget::Contents,
    )?;
    assert!(names.is_empty());
    assert_eq!(hits.len(), 2);
    Ok(())
}

#[test]
fn a_full_text_budget_does_not_hide_later_filenames() -> Result<()> {
    let text = buffer(&"key ".repeat(LIMIT + 1));
    let tabs = [
        file(Path::new("first.md"), Some(&text)),
        file(Path::new("key.md"), None),
    ];
    let (summary, names, hits) = collect(
        Query {
            only_open: true,
            ..named("key")
        },
        &[],
        tabs.into_iter(),
        SearchTarget::Both,
    )?;
    assert!(summary.limited && !summary.names_limited);
    assert_eq!(hits.len(), LIMIT);
    assert_eq!(names.len(), 1);
    Ok(())
}

#[test]
fn cancelling_after_the_first_filename_prevents_a_body_batch() -> Result<()> {
    let stop = Cancel::default();
    let text = buffer("data");
    let mut batches = 0;
    let report = Query {
        only_open: true,
        ..named("data")
    }
    .compile()?
    .search(
        &mut Workspace::default(),
        &[],
        std::iter::once(file(Path::new("data.csv"), Some(&text))),
        &stop,
        SearchTarget::Both,
        |batch| {
            assert!(matches!(batch, Batch::Names(_)));
            batches += 1;
            stop.stop()
        },
    )?;
    assert_eq!(batches, 1);
    assert_eq!(report.hits, 0);
    Ok(())
}
