use super::*;
mod filenames;
use crate::{load, save};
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
