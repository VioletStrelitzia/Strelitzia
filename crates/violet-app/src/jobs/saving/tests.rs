use super::*;

// Intercept the actual writer queue so no timing assumptions or filesystem
// access are needed for these state transitions.
fn fixture() -> (Jobs, Receiver<Write>, FileDoc) {
    let (jobs, _) = Jobs::new();
    let (tx, rx) = bounded(1);
    assert!(jobs.writer.set(tx).is_ok());
    let doc = FileDoc::new(
        ws::Loaded {
            path: "example.txt".into(),
            rope: Rope::from_str("试"),
            hash: [1; 32],
            readonly: false,
            paged: false,
            offset: 0,
            len: 6,
            bom: true,
        },
        7,
        &Config::default(),
    );
    (jobs, rx, doc)
}

fn append(d: &mut FileDoc, suffix: &str) {
    let mut sel = vec![Selection::at(d.buffer.text().len_bytes())];
    d.buffer.replace(&mut sel, suffix);
}

fn submit(jobs: &Jobs, d: &mut FileDoc) -> bool {
    let path = Path::new("example.txt");
    Snapshot::capture(&d.buffer).submit(jobs, d, path, path, Some(d.hash))
}

#[test]
fn newest_explicit_save_excludes_later_edits() {
    let (jobs, rx, mut d) = fixture();
    append(&mut d, "a");
    assert!(submit(&jobs, &mut d));
    let Write::Save { rope, serial, .. } = rx.try_recv().unwrap() else {
        panic!()
    };
    assert_eq!(rope, "试a");
    assert_eq!(serial, 1);
    for s in ["b", "c"] {
        append(&mut d, s);
        d.save.as_mut().unwrap().request(&d.buffer);
    }
    append(&mut d, "d");
    let next = d.save.take().unwrap().committed(&mut d, [2; 32]).unwrap();
    assert_eq!(d.len, 7);
    assert!(d.unsaved());
    let path = Path::new("example.txt");
    let expected = Some(d.hash);
    assert!(next.submit(&jobs, &mut d, path, path, expected));
    let Write::Save {
        rope,
        bom,
        serial,
        expected,
        ..
    } = rx.try_recv().unwrap()
    else {
        panic!()
    };
    assert_eq!(rope, "试abc");
    assert!(bom);
    assert_eq!(serial, 3);
    assert_eq!(expected, Some([2; 32]));
    assert!(d.save.take().unwrap().committed(&mut d, [3; 32]).is_none());
    assert_eq!(d.len, 9);
    assert!(d.unsaved());
    assert_eq!(d.buffer.text(), "试abcd");
    d.buffer.history(&mut vec![], false);
    assert!(!d.unsaved());
}

#[test]
fn saving_again_after_undo_cancels_intermediate_request() {
    let (jobs, rx, mut d) = fixture();
    append(&mut d, "a");
    assert!(submit(&jobs, &mut d));
    append(&mut d, "b");
    d.save.as_mut().unwrap().request(&d.buffer);
    assert!(d.save.as_ref().unwrap().next.is_some());
    d.buffer.history(&mut vec![], false);
    d.save.as_mut().unwrap().request(&d.buffer);
    assert!(d.save.take().unwrap().committed(&mut d, [2; 32]).is_none());
    assert!(!d.unsaved());
    assert_eq!(rx.len(), 1);
}

#[test]
fn save_as_does_not_replay_an_in_place_save() {
    let (jobs, _rx, mut d) = fixture();
    assert!(Snapshot::capture(&d.buffer).submit(
        &jobs,
        &mut d,
        Path::new("example.txt"),
        Path::new("copy.txt"),
        None
    ));
    append(&mut d, "a");
    d.save.as_mut().unwrap().request(&d.buffer);
    assert!(d.save.take().unwrap().committed(&mut d, [2; 32]).is_none());
    assert!(d.unsaved());
}

#[test]
fn finish_waits_for_earlier_snapshots_and_only_clears_the_selected_draft() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let (jobs, events) = Jobs::new();
    let dir = temp.path();
    let writer = jobs.writer_in(dir.into());
    let a = dir.join("临时运行.py");
    let b = dir.join("keep.rs");
    let snapshot = Rope::from_str("print('临时内容')");
    for path in [&a, &b] {
        writer
            .try_send(Write::Journal(
                path.clone(),
                Some((snapshot.clone(), [5; 32])),
            ))
            .unwrap();
    }
    writer
        .try_send(Write::FinishDrafts(vec![a.clone()]))
        .unwrap();
    assert!(matches!(
        events.recv_blocking(),
        Ok(Event::DraftsFinished(Ok(())))
    ));
    assert!(ws::restore(dir, &a)?.is_none());
    assert_eq!(ws::restore(dir, &b)?.unwrap().0, snapshot);
    Ok(())
}

#[test]
fn writer_backpressure_keeps_document_dirty_and_retryable() {
    let (jobs, rx, mut d) = fixture();
    assert!(jobs.write(Write::Journal("other.txt".into(), None)));
    append(&mut d, "a");
    assert!(!submit(&jobs, &mut d));
    assert!(d.save.is_none());
    assert!(d.unsaved());
    rx.try_recv().unwrap();
    assert!(submit(&jobs, &mut d));
    assert!(d.save.is_some());
}
