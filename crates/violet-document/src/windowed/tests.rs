use super::*;

fn assert_windows(t: &Rope, index: &Atlas) {
    let native = Document::full_markdown(t, || false);
    for span in index.select(0..t.len_lines()) {
        if span.source_only {
            continue;
        }
        let start = span.lines.start;
        let d = Document::materialize(
            t,
            &[start..start + 7],
            Arc::new(index.clone()),
            Work::default(),
            &|| false,
        );
        assert!(d.window_covers(span.lines.clone()));
        for n in span.lines {
            for mode in [Mode::Live, Mode::Reading, Mode::Source] {
                assert_eq!(
                    d.line(t, n, mode, None, 0),
                    native.line(t, n, mode, None, 0),
                    "row {n}, {mode:?}"
                );
            }
        }
    }
}

#[test]
fn roots_protect_fenced_code_loose_lists_and_remote_definitions() {
    let unit = "## 观察\n\n正文 [注][id] $y$ 与 [[词|说明]]\n\n- 一\n\n- 二\n\n```md\n\n# 示例\n\n[bad]: nope\n```\n\n> **H**\n\n| a | b |\n|---|---|\n| [注][id] | 乙 |\n\n";
    let body = format!("{}[id]: note.md\n", unit.repeat(180));
    let t = Rope::from_str(&body);
    let mut seen = false;
    let index = Atlas::build(&t, 16, &|| false, |p| {
        let early = Document::materialize(&t, &[0..16], Arc::new(p.clone()), p.work, &|| false);
        assert!(!p.is_complete());
        assert!(
            early
                .line(&t, 2, Mode::Reading, None, 0)
                .text
                .contains("[id]")
        );
        seen = true;
    })
    .unwrap();
    assert!(seen && index.checkpoints() > 2 && !index.incomplete_index());
    assert_eq!(index.titles().len(), 180);
    assert_windows(&t, &index);
    for (at, add) in [
        (unit.len() * 60, "```\n"),
        (
            unit.len() * 45 + unit.find("正文").unwrap(),
            "甲\n\n# 摘要\n\n",
        ),
        (body.rfind("note.md").unwrap(), "folder/"),
    ] {
        let mut next = t.clone();
        next.insert(next.byte_to_char(at), add);
        let new = index
            .revise(&t, &next, at, body.len() - at, &|| false)
            .unwrap();
        assert!(new.work.reused > 0);
        assert_windows(&next, &new);
        let all = Atlas::build(&next, 0, &|| false, |_| {}).unwrap();
        assert_eq!(new.titles(), all.titles());
    }
}
#[test]
fn raw_fallback_does_not_fabricate_a_heading_or_link() {
    let bad = "```\n\n# hidden\n\n[damaged]: a\n".to_owned()
        + &"█".repeat(18_000)
        + "\n```\n\n# Ready\n\nnext\n";
    let t = Rope::from_str(&bad);
    let atlas = Atlas::build(&t, 4, &|| false, |_| {}).unwrap();
    assert!(atlas.select(0..3)[0].source_only);
    assert_eq!(atlas.titles()[0].1, "Ready");
    assert!(atlas.incomplete_index());
    assert_windows(&t, &atlas)
}
#[test]
fn cancelled_scan_never_replaces_a_complete_snapshot() {
    let t = Rope::from_str(&"Text\n\n".repeat(5500));
    let c = std::cell::Cell::new(0);
    let stop = || {
        c.set(c.get() + 1);
        c.get() > 6
    };
    assert!(Atlas::build(&t, 0, &stop, |_| {}).is_none());
    let index = Atlas::build(&t, 16, &|| false, |_| {}).unwrap();
    assert!(index.revise(&t, &t, 100, 0, &stop).is_none());
    assert_eq!(index.through(), t.len_lines())
}
