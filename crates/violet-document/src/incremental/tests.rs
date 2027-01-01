use super::*;

#[test]
fn link_destinations_survive_page_edits_and_overflow() {
    let mut rows = Rows::default();
    let large = "a".repeat(u16::MAX as usize - "目标".len());
    let targets = [large.as_str(), "", "目标", "overflow"];
    for (n, target) in targets.iter().enumerate() {
        let mut m = mark(0..5, 1..2, Ink::Link);
        m.link = Some(Arc::from(*target));
        rows.row_mut(n).marks.push(m);
        rows.finish_paragraph(n, 0);
    }
    let old = rows.clone();
    rows.replace(0, None, 2);
    for (n, target) in targets.iter().enumerate() {
        let source = if n == 0 { &old } else { &rows };
        let row = source.projected(n, 0, 0).unwrap();
        assert_eq!(row.marks[0].link.as_deref(), Some(*target));
    }
}

#[test]
fn packed_paragraphs_preserve_ranges_and_fallbacks() {
    let mut rows = Rows::default();
    let mut link = mark(32..49, 33..39, Ink::Link);
    link.link = Some("目标.md".into());
    let mut image = mark(80..96, 80..80, Ink::Link);
    image.media = Some(Media::Image("图.png".into()));
    let long = mark(100..65636, 102..65634, Ink::Strong);
    for (line, marks) in [
        (PAGE - 1, vec![mark(11..19, 13..17, Ink::Strong)]),
        (PAGE, vec![link, mark(52..58, 53..57, Ink::Code)]),
        (PAGE + 2, vec![image]),
        (PAGE + 4, vec![long]),
    ] {
        rows.row_mut(line).marks = marks;
        let mut original = rows.block(&line).unwrap().clone();
        rows.finish_paragraph(line, 10);
        assert_eq!(rows.block(&line).is_some(), line > PAGE);
        original.shift(3);
        assert_eq!(rows.projected(line, 13, 3), Some(original));
    }
    let snapshot = rows.clone();
    rows.replace(PAGE - 1, None, 3);
    rows.replace(PAGE + 2, None, -16);
    assert_eq!(rows.projected(PAGE, 13, 0), snapshot.projected(PAGE, 13, 3));
    assert_eq!(
        rows.projected(PAGE + 4, 0, 0),
        snapshot.projected(PAGE + 4, 0, -13)
    );
}

#[test]
fn link_edits_and_relocated_rows_match_full_parse() {
    let initial = "[链接](a) 段落\n\n**中文** [next](b) $x$\n\n| A | B |\n|---|---|\n| [C](c) | D |\n\n[ref]: destination\n";
    let text = Rope::from_str(initial);
    let doc = Document::markdown(&text, || false);
    for (first, unchanged) in [
        ("[链接](a) 段落新", true),
        ("[链接](b) **段落**", false),
        ("[链接][ref]", false),
        ("[ref]: changed", false),
    ] {
        let next = Rope::from_str(&format!(
            "{first}{}",
            &initial[initial.find('\n').unwrap()..]
        ));
        let start = if unchanged {
            line_range(&text, 0).end
        } else {
            0
        };
        let mut pending = Pending::default();
        pending.record(
            &next,
            text.len_lines(),
            &[Change {
                range: start..line_range(&text, 0).end,
                inserted: first.len() - start,
            }],
        );
        let update = doc.update_markdown(&next, &pending, || false);
        assert_eq!(update.projection_unchanged, unchanged, "{first}");
        let full = Document::markdown(&next, || false);
        assert_eq!(
            update.document.rows.projected(0, 0, 0),
            full.rows.projected(0, 0, 0)
        );
        for n in [2, 4, 6] {
            let mut row = doc.line(&text, n, Mode::Live, None, 0);
            row.relocate(next.line_to_byte(n));
            assert_eq!(row, full.line(&next, n, Mode::Live, None, 0));
        }
    }
}

#[test]
fn bold_initial_paragraphs_reparse_locally_until_structure_changes() {
    let prefix = "普通段落。\r\n\r\n".repeat(PAGE / 2);
    let suffix = "\r\n\r\n## 其后\r\n\r\n[链接](note.md)\r\n";
    let original = "**示例：还要确认？**这句话继续。";
    let input = Rope::from_str(&format!("{prefix}{original}{suffix}"));
    let doc = Document::markdown(&input, || false);
    for (new, eligible) in [
        ("**示例：还要重新确认？**这句话继续。", true),
        ("**示例：还要确认**？这句话继续。", true),
        ("**示例：还要确认？** 这句话继续。", true),
        ("**不完整", true),
        ("***", false),
        ("**注释**\n下一行", false),
        ("**说明** [id][ref]", false),
        ("# 标题", false),
    ] {
        let text = Rope::from_str(&format!("{prefix}{new}{suffix}"));
        let mut p = Pending::default();
        p.record(
            &text,
            input.len_lines(),
            &[Change {
                range: prefix.len()..prefix.len() + original.len(),
                inserted: new.len(),
            }],
        );
        let local = doc.reparse_line(&text, &p, &|| false);
        assert_eq!(local.is_some(), eligible, "{new}");
        let update = local
            .unwrap_or_else(|| doc.update_markdown(&text, &p, || false))
            .document;
        let full = Document::markdown(&text, || false);
        for line in PAGE - 1..text.len_lines() {
            for mode in [Mode::Source, Mode::Reading, Mode::Live] {
                assert_eq!(
                    update.line(&text, line, mode, None, 0),
                    full.line(&text, line, mode, None, 0),
                    "{new}"
                );
            }
        }
        assert_eq!(update.outline, full.outline);
    }
}

#[test]
fn table_rows_share_geometry_without_losing_source_ranges() {
    let row = "| 中文 | **value** | `code` |\r\n";
    let header = "| 城市 | B | C |\r\n| --- | --- | --- |\r\n";
    let mut text = Rope::from_str(&format!(
        "{header}{}\r\n{header}{}\r\n末段 [link](file.md)\r\n",
        row.repeat(PAGE + 8),
        row.repeat(16)
    ));
    let mut doc = Document::markdown(&text, || false);
    assert!(doc.rows.block(&0).unwrap().header);
    assert!(doc.rows.block(&1).unwrap().separator);
    assert!(doc.rows.block(&20).is_none());
    let original = doc.line(&text, 20, Mode::Reading, None, 0);
    assert_eq!(original.cells.len(), 3);
    let shared = original.row.table.unwrap();
    for line in [20, PAGE - 1, PAGE, PAGE + 5] {
        let old_lines = text.len_lines();
        let at = text.line_to_byte(line) + 2;
        text.insert(text.byte_to_char(at), "新");
        let mut pending = Pending::default();
        pending.record(
            &text,
            old_lines,
            &[Change {
                range: at..at,
                inserted: 3,
            }],
        );
        let edited = doc.reparse_line(&text, &pending, &|| false).unwrap();
        doc = edited.document;
        let visible = doc.line(&text, line, Mode::Reading, None, 0);
        assert!(Arc::ptr_eq(visible.row.table.as_ref().unwrap(), &shared));
        let full = Document::markdown(&text, || false);
        for n in 0..text.len_lines() {
            for mode in [Mode::Source, Mode::Reading, Mode::Live] {
                assert_eq!(
                    doc.line(&text, n, mode, Some(at), 0),
                    full.line(&text, n, mode, Some(at), 0),
                    "{n}"
                );
            }
        }
    }
}

#[test]
fn edits_match_full_parse_across_pages() {
    let sample = "# 示例\n\nHello **中文** [链接](目标.md)\n\n| A | B |\n|---|---|\n| *abc* | 2 |\n\n```rust\nfn main() {}\n```\n\n";
    let mut text = Rope::from_str(&sample.repeat(25));
    text.append(Rope::from_str(
        &"\n".repeat(PAGE * GROUP_PAGES + 1 - text.len_lines()),
    ));
    text.append(Rope::from_str(&sample.repeat(14)));
    let mut doc = Document::markdown(&text, || false);
    for (line, column, input, fast) in [
        (2, 9, "文", true),
        (PAGE * GROUP_PAGES + 2, 3, "字", true),
        (134, 3, "Z", true),
        (6, 4, "字", true),
        (2, 2, "[", false),
        (8, 0, "`", false),
        (14, 2, "\n", false),
    ] {
        let at = text.line_to_byte(line) + column;
        let lines = text.len_lines();
        text.insert(text.byte_to_char(at), input);
        let mut p = Pending::default();
        p.record(
            &text,
            lines,
            &[Change {
                range: at..at,
                inserted: input.len(),
            }],
        );
        let local = doc.reparse_line(&text, &p, &|| false);
        assert_eq!(local.is_some(), fast, "{line}");
        let update = local.unwrap_or_else(|| doc.update_markdown(&text, &p, || false));
        assert_eq!(update.projection_unchanged, fast && line != 6);
        if line == 6 {
            assert_ne!(
                doc.table_sample_version(),
                update.document.table_sample_version()
            );
        }
        if fast {
            assert!(Arc::ptr_eq(&doc.fences, &update.document.fences));
        }
        doc = update.document;
        let full = Document::markdown(&text, || false);
        assert_eq!(doc.folds, full.folds);
        assert_eq!(doc.outline, full.outline);
        assert_eq!(doc.fences, full.fences);
        for n in 0..text.len_lines() {
            if doc.rows.block(&n).is_some_and(|r| r.code) {
                for mode in [Mode::Source, Mode::Reading] {
                    assert_eq!(
                        doc.line(&text, n, mode, None, 0),
                        full.line(&text, n, mode, None, 0)
                    );
                }
            }
            assert_eq!(
                doc.rows.projected(n, text.line_to_byte(n), 0),
                full.rows.projected(n, text.line_to_byte(n), 0),
                "row {n}"
            );
        }
    }
    let mut text = Rope::from_str(&format!(
        "| a | b |\n|---|---|\n{}",
        "| 中 | **b** |\n".repeat(200)
    ));
    let doc = Document::markdown(&text, || false);
    let at = text.line_to_byte(125) + 2;
    text.insert(text.byte_to_char(at), "字");
    let mut pending = Pending::default();
    pending.record(
        &text,
        text.len_lines(),
        &[Change {
            range: at..at,
            inserted: 3,
        }],
    );
    let next = doc
        .reparse_line(&text, &pending, &|| false)
        .unwrap()
        .document;
    let full = Document::markdown(&text, || false);
    for n in 0..text.len_lines() {
        let base = text.line_to_byte(n);
        assert_eq!(
            next.rows.projected(n, base, 0),
            full.rows.projected(n, base, 0)
        );
    }
}

fn changed(t: &Rope, doc: &Document, byte: usize, s: &str) -> (Rope, MarkdownUpdate) {
    let mut new = t.clone();
    new.insert(t.byte_to_char(byte), s);
    let mut p = Pending::default();
    p.record(
        &new,
        t.len_lines(),
        &[Change {
            range: byte..byte,
            inserted: s.len(),
        }],
    );
    let update = doc.update_markdown(&new, &p, || false);
    let full = Document::markdown(&new, || false);
    assert_eq!(update.document.outline, full.outline);
    assert_eq!(update.document.folds, full.folds);
    for n in 0..new.len_lines() {
        for mode in [Mode::Reading, Mode::Live, Mode::Source] {
            assert_eq!(
                update.document.line(&new, n, mode, Some(byte), 0),
                full.line(&new, n, mode, Some(byte), 0),
                "line {n} {mode:?}"
            );
        }
    }
    (new, update)
}

#[test]
fn table_dependency_regression() {
    let cells = [
        "[链接](a.md)",
        "[详情][book]",
        "[book]",
        "[book][]",
        "普通",
        "[内联](file.md#head)",
        "`[x](b)`",
        "[[笔记|别名]]",
        "[[笔记]]",
        r"\[转义\]",
        "[缺漏",
        "[^a]",
        "[甲](a) [乙](b)",
        "[甲](a) [详情][book]",
        "![图片](img.png)",
        "**[链接](a.md)**",
    ];
    for cell in cells {
        for nl in ["\n", "\r\n"] {
            let src = (String::from("| 位置 | 路径 |\n|---|---|\n")
                + &"| 甲 | 无 |\n".repeat(128)
                + "| 测试 | "
                + cell
                + " |\n\n[book]: chapter.md\n\n[^a]: 备注\n")
                .replace('\n', nl);
            let t = Rope::from_str(&src);
            let doc = Document::markdown(&t, || false);
            for at in [src.find("测试").unwrap(), src.rfind(cell).unwrap()] {
                let (_, delta) = changed(&t, &doc, at, "新");
                if cell == "[链接](a.md)" {
                    assert!(delta.delta.stats.parsed_bytes < 200);
                }
                if cell == "[详情][book]" {
                    assert_eq!(delta.delta.stats.parsed_bytes, t.len_bytes() + 3);
                }
            }
        }
    }
}

#[test]
fn block_shifts_and_cold_pages_match_rebuilding() {
    let unit = "## 标题\n\n这是 **重点** [例](a.md)\n\n- [ ] 任务\n- 第二行\n\n> 摘录\n\n```rust\nfn item() {}\n```\n\n| A | B |\n|-|-|\n| 字 | [例](a) |\n\n";
    let mut t = Rope::from_str(&unit.repeat(50));
    let mut d = Document::markdown(&t, || false);
    for (label, value) in [
        ("任务", "注"),
        ("标题", "更新"),
        ("摘录", "读"),
        ("item", "s"),
        ("这是", "\n"),
        ("这是", "中文"),
    ] {
        let pos = t.to_string().find(label).unwrap() + label.len();
        let (next, out) = changed(&t, &d, pos, value);
        assert!(
            out.delta.stats.parsed_bytes < 400,
            "{label} {:?}",
            out.delta.stats
        );
        d = out.document;
        t = next;
    }

    let mut s = Rope::from_str(&"文字 **重点** [链接](book.md)\n\n".repeat(700));
    let mut d = Document::markdown(&s, || false);
    let before = d.share_markdown();
    for i in 0..512 {
        let at = s.line_to_byte(i * 2);
        s.insert(s.byte_to_char(at), "新");
        let mut p = Pending::default();
        p.record(
            &s,
            s.len_lines(),
            &[Change {
                range: at..at,
                inserted: 3,
            }],
        );
        d = d.reparse_line(&s, &p, &|| false).unwrap().document;
    }
    let full = Document::markdown(&s, || false);
    assert!(d.cold_slice(0..0, || true).is_none());
    let mut last = d.hot_pages();
    while let Some(repacked) = d.cold_slice(0..0, || false) {
        assert!((1..=4).contains(&(last - repacked.hot_pages())));
        last = repacked.hot_pages();
        d = repacked;
    }
    assert_eq!(last, 0);
    assert_eq!(before.hot_pages(), 0);
    assert!(d.rows.storage_bytes() * 4 <= full.rows.storage_bytes() * 5);
    for n in 0..s.len_lines() {
        assert_eq!(
            d.line(&s, n, Mode::Reading, None, 0),
            full.line(&s, n, Mode::Reading, None, 0)
        );
    }
}

#[test]
fn unstyled_last_line_and_batch_may_have_no_page() {
    let input = Rope::from_str("±one\n");
    let d = Document::markdown(&input, || false);
    let _ = changed(&input, &d, "±".len(), "new");
    let t = Rope::from_str("±one\n\n±two");
    let doc = Document::markdown(&t, || false);
    let mut next = t.clone();
    let i = t.line_to_byte(2) + 2;
    next.insert(t.byte_to_char(i), "乙");
    next.insert(1, "甲");
    let mut pending = Pending::default();
    pending.record(
        &next,
        t.len_lines(),
        &[
            Change {
                range: 2..2,
                inserted: 3,
            },
            Change {
                range: i..i,
                inserted: 3,
            },
        ],
    );
    let out = doc.update_markdown(&next, &pending, || false);
    let full = Document::markdown(&next, || false);
    for n in 0..next.len_lines() {
        assert_eq!(
            out.document.line(&next, n, Mode::Reading, None, 0),
            full.line(&next, n, Mode::Reading, None, 0)
        );
    }
}

#[test]
fn detached_page_compaction_tracks_offsets_after_newlines() {
    let raw = "正文 [链接](note.md) 和 $x^2$，**结束**\n\n".repeat(138);
    let original = Rope::from_str(&raw);
    let stored = Document::markdown(&original, || false);
    let (mut t, u) = changed(&original, &stored, original.line_to_byte(62) + 3, "\n");
    let mut doc = u.document;
    assert!(doc.rows.1.is_some());
    for n in [8, 61 + 4, 145, 207] {
        let at = t.line_to_byte(n) + 3;
        let (more, u) = changed(&t, &doc, at, "甲");
        assert_eq!(u.delta.stats.fallback_reason, Fallback::None);
        t = more;
        doc = u.document;
    }
    assert!(doc.hot_pages() >= 2);
    assert!(doc.cold_slice(0..t.len_lines(), || false).is_none());
    let before = doc.share_markdown();
    while let Some(next) = doc.cold_slice(0..0, || false) {
        assert!(next.hot_pages() < doc.hot_pages());
        doc = next
    }
    assert_eq!(doc.hot_pages(), 0);
    assert!(before.hot_pages() > 0);
    let full = Document::markdown(&t, || false);
    for i in 0..t.len_lines() {
        for mode in [Mode::Live, Mode::Reading, Mode::Source] {
            assert_eq!(
                doc.line(&t, i, mode, None, 0),
                full.line(&t, i, mode, None, 0)
            );
            assert_eq!(
                doc.line(&t, i, mode, None, 0),
                before.line(&t, i, mode, None, 0)
            );
        }
    }
    assert_eq!(
        stored.line(&original, 62, Mode::Reading, None, 0).text,
        format!("正文 链接 和 {OBJECT_ANCHOR}，结束")
    );
}

#[test]
fn deleting_last_inline_dependency_refreshes_the_index() {
    for raw in [
        "xx [a](link)\n\nnext",
        "|a|b|\n|-|-|\n|x|[a](link)|\n\nnext",
        "|a|b|\n|-|-|\n|x|[a](link)|\n|[b](two)|x|\n",
    ] {
        let mut t = Rope::from_str(raw);
        let at = raw.find("[a]").unwrap();
        let d = Document::markdown(&t, || false);
        let prev = t.len_lines();
        t.remove(at..at + 9);
        t.insert(at, "中");
        let mut p = Pending::default();
        p.record(
            &t,
            prev,
            &[Change {
                range: at..at + 9,
                inserted: 3,
            }],
        );
        let delta = d.update_markdown(&t, &p, || false);
        let full = Document::markdown(&t, || false);
        let a = delta.document.blocks().unwrap().get(0).unwrap();
        let b = full.blocks().unwrap().get(0).unwrap();
        assert_eq!(
            (a.dependencies, a.inline_links),
            (b.dependencies, b.inline_links)
        );
        assert_eq!(
            d.blocks().unwrap().get(0).unwrap().inline_links,
            a.inline_links + 1
        );
    }
}

#[test]
fn checkpoint_restart_and_dependency_lookup_reuse_suffix() {
    let src = format!(
        "before\n\n正文 [关联][target]\n\n## Heading\n\n{}[target]: destination\n",
        "后续 **文**\n\n".repeat(120)
    );
    let old = Rope::from_str(&src);
    let doc = Document::markdown(&old, || false);
    let saved = doc.blocks().unwrap().line(10).unwrap();
    for (pos, insert) in [
        (src.find("关联").unwrap(), "新"),
        (src.find("正文").unwrap(), "## "),
        (src.find("正文").unwrap(), "```text\n\n```\n\n"),
    ] {
        let (_, update) = changed(&old, &doc, pos, insert);
        let edited = &update.document;
        assert_eq!(update.delta.stats.fallback_reason, Fallback::None);
        assert!(update.delta.stats.parsed_bytes < 200);
        let lines = insert.matches('\n').count();
        assert_eq!(
            edited.blocks().unwrap().line(10 + lines).unwrap().id,
            saved.id
        );
        assert!(
            edited
                .line(
                    edited.md.as_ref().map(|s| &s.text).unwrap(),
                    2 + lines,
                    Mode::Reading,
                    None,
                    0
                )
                .row
                .marks
                .iter()
                .any(|m| m.link.as_deref() == Some("destination"))
        );
    }
}

#[test]
fn packed_styles_survive_edits_page_shifts_and_cooling() {
    let src = format!(
        "{}# 甲\n\n原文 **字**\n\n> ## 小节\n\n- [x] [[书#章|原文]]\n\n> **说明。**接下来\n\n# 乙\n",
        "\n".repeat(PAGE - 1)
    );
    let t = Rope::from_str(&src);
    let d = Document::markdown(&t, || false);
    let quote = PAGE + 3;
    let item = PAGE + 5;
    for line in [PAGE - 1, quote, item, PAGE + 7] {
        assert!(d.rows.block(&line).is_none(), "expanded {line}");
    }
    assert_eq!(d.rows.heading(PAGE - 1), 1);
    assert_eq!(d.rows.heading(quote), 2);
    let at = t.line_to_byte(quote);
    let r = d.rows.projected(quote, at, 0).unwrap();
    assert!(r.quote && r.heading == 2);
    let link = d.rows.projected(item, t.line_to_byte(item), 0).unwrap();
    assert_eq!(link.marks[0].link.as_deref(), Some("\0wiki书#章"));
    let (edited, change) = changed(&t, &d, src.find("原文").unwrap(), "新");
    let cold = change.document.cold_slice(0..0, || false).unwrap();
    assert_eq!(cold.rows.heading(quote), 2);
    assert!(
        cold.rows
            .projected(quote, edited.line_to_byte(quote), 0)
            .unwrap()
            .quote
    );
    let (shifted, moved) = changed(&edited, &cold, edited.line_to_byte(1), "\n");
    assert_eq!(moved.document.rows.heading(quote + 1), 2);
    assert!(
        moved
            .document
            .rows
            .projected(quote + 1, shifted.line_to_byte(quote + 1), 0)
            .unwrap()
            .quote
    );
    assert_eq!(d.rows.projected(quote, at, 0).unwrap(), r);
}

#[test]
fn compact_rows_keep_table_identity_and_nonlocal_references() {
    let s = "| A | B |\n|---|---|\n|[甲](a)| a\\|b |\n|||\n\n| C | D |\n|---|---|\n| [乙][ref] | ![图](p) |\n\n[ref]: second.md\n\n参见 [乙][ref]。\n";
    let t = Rope::from_str(s);
    let d = Document::markdown(&t, || false);
    for (n, start) in [(2, 0), (3, 0), (7, 5)] {
        let row = d.rows.projected(n, t.line_to_byte(n), 0).unwrap();
        assert_eq!(row.table.unwrap().lines.start, start);
    }
    let second = d.rows.projected(7, t.line_to_byte(7), 0).unwrap();
    assert!(
        second
            .marks
            .iter()
            .any(|m| m.link.as_deref() == Some("second.md"))
    );
    assert!(
        second
            .marks
            .iter()
            .any(|m| matches!(&m.media,Some(Media::Image(s)) if s=="p"))
    );
    let (edited, change) = changed(&t, &d, s.find("second.md").unwrap(), "new-");
    let doc = &change.document;
    for line in [7, 11] {
        let row = doc
            .rows
            .projected(line, edited.line_to_byte(line), 0)
            .unwrap();
        assert!(
            row.marks
                .iter()
                .any(|m| m.link.as_deref() == Some("new-second.md"))
        );
    }
}

#[test]
fn quoted_paragraph_reuses_a_large_container_only_between_proven_breaks() {
    for eol in ["\n", "\r\n"] {
        let text = format!(
            "{}> 注记 **说明。**请参考 [原文](book.md)\n> \n> 末行\n\n# 下一节\n",
            "> 前文\n> \n".repeat(141)
        )
        .replace('\n', eol);
        let initial = Rope::from_str(&text);
        let old = Document::markdown(&initial, || false);
        let mut d = old.share_markdown();
        let mut t = initial.clone();
        let mut at = text.find("说明").unwrap();
        let title = t.byte_to_line(text.find("下一节").unwrap());
        for ch in ["注", "🪶", "a", "b", "c"] {
            let (new, change) = changed(&t, &d, at, ch);
            assert_eq!(change.delta.changed.len(), 1);
            assert!(change.delta.stats.parsed_bytes < 100);
            let row = change
                .document
                .rows
                .projected(282, new.line_to_byte(282), 0)
                .unwrap();
            assert!(
                row.quote
                    && row
                        .marks
                        .iter()
                        .any(|m| m.link.as_deref() == Some("book.md"))
            );
            assert_eq!(change.document.rows.heading(title), 1);
            let block = change.document.blocks().unwrap().line(282).unwrap();
            assert_eq!(block.kind, violet_markdown::BlockKind::Quote);
            assert_eq!(block.inline_links, 1);
            (t, d) = (new, change.document);
            at += ch.len();
        }
        let cooled = d.cold_slice(0..0, || false).unwrap();
        assert_eq!(
            cooled.line(&t, 282, Mode::Reading, None, 0),
            d.line(&t, 282, Mode::Reading, None, 0)
        );
        let (_, joined) = changed(&t, &cooled, at, eol);
        assert!(joined.delta.changed.len() > 1);
        let before = old.line(&initial, 282, Mode::Reading, None, 0);
        assert!(before.row.quote && !before.text.contains('🪶'));
    }
}

#[test]
fn quoted_edits_cannot_isolate_a_table_definition_or_multiline_atom() {
    for (src, needle, insert) in [
        ("> 甲\n> 连续\n> 丙\n", "连续", "新"),
        ("> 前言\n> \n> 原文\n> \n> 后文\n", "原文", "# "),
        ("> \n> 原文\n> \n> 后文\n", "原文", "[x]: "),
        (
            "> \n> 参见 [甲][x]\n> \n> 后文\n\n[x]: x.md\n",
            "参见",
            "新",
        ),
        ("> | A | B |\n> |---|---|\n> | 乙 | 1 |\n", "乙", "新"),
        ("> 甲\n> $$\n> x+1\n> $$\n> 末\n", "x", "新"),
        ("> `a\n> 代码\n> b`\n", "代码", "x"),
    ] {
        let text = Rope::from_str(src);
        let doc = Document::markdown(&text, || false);
        let (_, change) = changed(&text, &doc, src.find(needle).unwrap(), insert);
        assert!(change.delta.changed.len() > 1, "{src:?}");
    }
}

#[test]
fn open_scopes_pack_physical_rows_without_claiming_independent_edits() {
    for newline in ["\n", "\r\n"] {
        let row = "见 $\\alpha$ 和 `计算`，访问 [一](a.md)。";
        let mut text = format!("首段 **开头{newline}");
        text.push_str(&(row.to_owned() + newline).repeat(PAGE * 2 + 4));
        text.push_str("末尾**");
        let t = Rope::from_str(&text);
        let doc = Document::markdown(&t, || false);
        for n in [1, PAGE - 1, PAGE, PAGE + 1, 2 * PAGE] {
            let (page, _) = doc.rows.page(n).unwrap();
            let bit = 1u128 << (n % PAGE);
            assert_ne!(page.rows.packed & bit, 0);
            assert_eq!(page.isolated & bit, 0);
            let marks = doc.rows.projected(n, t.line_to_byte(n), 0).unwrap().marks;
            assert_eq!(marks.len(), 3);
            assert!(
                matches!(&marks[0].media,Some(Media::Formula(value,false)) if value=="\\alpha")
            );
            assert_eq!(marks[2].link.as_deref(), Some("a.md"));
            assert_eq!(t.byte_slice(marks[1].inner.clone()), "计算");
        }
        let at = t.line_to_byte(PAGE) + "见 ".len();
        let _ = changed(&t, &doc, at, "🎋");
        let _ = changed(&t, &doc, at, "\n");
        let _ = changed(&t, &doc, 0, "# 章节\n\n");
    }
}

#[test]
fn compact_flow_preserves_multiline_groups_and_quoted_breaks() {
    let src = "文字 **未完\n跨页 $a+\nb$ 与 `x`\n[末行](a)**\n\n> 另一条\n> 继续\n";
    let rope = Rope::from_str(src);
    let doc = Document::markdown(&rope, || false);
    let continuation = doc.rows.projected(2, rope.line_to_byte(2), 0).unwrap();
    assert!(continuation.separator);
    assert_eq!(rope.byte_slice(continuation.group.unwrap()), "$a+\nb$");
    assert!(doc.line(&rope, 5, Mode::Reading, None, 0).row.quote);
    let _ = changed(&rope, &doc, src.find("未完").unwrap(), "跨");
}
