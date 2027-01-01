use super::*;
use std::cell::Cell;
use violet_core::DocumentVersion;
use violet_markdown::{ParseRequest, TextSnapshot};

fn compare_source(text: &str) {
    let mut t = Rope::from_str(text);
    let mid = t.len_chars() / 2;
    t.insert(mid, "中");
    t.remove(mid..mid + 1);
    let mut string = events(text);
    let mut stack = vec![];
    for e in rope_events(&t, &|| false) {
        let (ev, r) = &e;
        assert!(text.get(r.clone()).is_some(), "{r:?}");
        match ev {
            Event::Start(tag) => stack.push((tag.end(), r.clone())),
            Event::End(tag) => assert_eq!(stack.pop(), Some((*tag, r.clone()))),
            _ => (),
        }
        assert_eq!(Some(e), string.next());
    }
    assert!(stack.is_empty() && string.next().is_none())
}

#[test]
fn rope_and_string_match_across_utf8_boundaries() {
    let body = "**好？**接着写 *é* `a` $x$ ^^ \r\n> - ![图](a)\r\n\r\n[[卷#节|阅读]] &copy;  [甲][乙]\r\n\r\n[乙]: 页.md\n";
    for n in (0..1024).step_by(7) {
        compare_source(&format!("{}{}{}", "x".repeat(n), body, body.repeat(9)));
    }
}

#[test]
fn independently_balanced_scopes_and_terminal_ranges() {
    for input in [
        "> - item\n> # heading\n",
        "[^a]: * a\n    * b\n    - c\n\nx [^a]\n",
        "* foo\n  * bar\n\n  next\n",
        "a\n---\n\n2. [x] 任务\n",
        "  # abc \t\n",
        "a\\\n| x | y |\n| --- | --- |\n| a\\|b | ```x``` |\n",
        "[a\nb]: target \"title\"\n\n[a b]\n",
        "![[] ]()]]\n",
        "[[`|`*g*]]\n",
        "~~~\r*js\r\n  body\r\n~~~",
        "~~~\n末行",
        "a~!~. a~~!~~.\n",
        " * > nested\n    > `code`\n",
        "<aside>\n# example\n</aside>\n\n<!-- x -->\n",
    ] {
        compare_source(input)
    }
    let list = events("> - a\n> > b\n")
        .find(|e| matches!(e.0, Event::Start(Tag::List(None))))
        .unwrap();
    assert_eq!(list.1, 2..6);
    let sample = "[^a]: * a\n    - b\n";
    let list = events(sample)
        .find(|e| matches!(e.0, Event::Start(Tag::List(None))))
        .unwrap();
    assert_eq!(list.1, 6..sample.rfind('-').unwrap());
}

#[test]
fn delimiter_consumption_respects_braces_code_and_aliases() {
    let text = "**a *b* `*`** [^x] [[note|*page*]] $\\text{内 $x$}$\n\n[^x]: done\n";
    let mut tokens = events(text);
    assert!(tokens.any(|(e, _)| matches!(e,Event::Code(t) if t=="*")));
    assert!(tokens.any(|(e, _)| matches!(e,Event::FootnoteReference(t) if t=="x")));
    assert!(
        tokens.any(|(e, _)| matches!(e,Event::Start(Tag::Link{dest_url,..}) if dest_url=="note"))
    );
    assert!(tokens.any(|(e, _)| matches!(e,Event::InlineMath(t) if t=="\\text{内 $x$}")));
    for (s, count) in [
        (String::from("$}{$"), 0),
        (format!("$x$ {} $}}{{$", "{".repeat(25)), 2),
        (["$", &"{}".repeat(255), "{$"].concat(), 1),
    ] {
        assert_eq!(
            events(&s)
                .filter(|e| matches!(e.0, Event::InlineMath(_)))
                .count(),
            count
        )
    }
}

#[test]
fn deep_containers_cannot_overflow_the_stack() {
    compare_source(&format!("{} **末端**\n", "> ".repeat(1024)));
    compare_source(&format!("{}x{}\n", "[".repeat(1024), "]".repeat(1024)));
}

#[test]
fn stop_before_first_event_and_at_consumer_boundary() {
    let snap = TextSnapshot {
        version: DocumentVersion {
            generation: 1,
            revision: 2,
        },
        text: Rope::from_str(&"无换行".repeat(32768)),
    };
    let hits = Cell::new(0);
    let request = ParseRequest {
        snapshot: &snap,
        changed: 0..0,
        visible: 0..5,
        ticket: 1,
        cancel: &|| {
            hits.set(hits.get() + 1);
            hits.get() >= 4
        },
        scratch_limit: 16 << 20,
        derived_limit: 32 << 20,
    };
    let mut count = 0;
    let mut consumer = |_: Event<'_>, _: Range<usize>| {
        count += 1;
        false
    };
    assert!(!scan(&request, &mut consumer));
    assert_eq!(count, 0);
    let mut count = 0;
    let mut consumer = |_: Event<'_>, _: Range<usize>| {
        count += 1;
        false
    };
    let live = ParseRequest {
        cancel: &|| false,
        ..request
    };
    assert!(!scan(&live, &mut consumer));
    assert_eq!(count, 1)
}

#[test]
fn explicit_limits_and_continuation_protect_the_source_snapshot() {
    let t = Rope::from_str(&"# A\n\n普通段落 [label][id]\n\n".repeat(1100));
    let mut prefix = None;
    let index = atlas::Atlas::build(&t, 2, &|| false, |p| prefix = Some(p.clone())).unwrap();
    let prefix = prefix.unwrap();
    assert!(prefix.through() > 2 && !prefix.is_complete());
    let resumed = prefix.continued(&t, 2400, &|| false, |_| {}).unwrap();
    assert!(resumed.work.reused > 0 && resumed.work.scanned_bytes < t.len_bytes());
    assert_eq!(
        resumed.select(0..t.len_lines()),
        index.select(0..t.len_lines())
    );
    assert_eq!(resumed.titles(), index.titles());
    let snap = TextSnapshot {
        version: DocumentVersion {
            generation: 4,
            revision: 7,
        },
        text: t,
    };
    let req = ParseRequest {
        snapshot: &snap,
        changed: 0..0,
        visible: 0..5,
        ticket: 1,
        cancel: &|| false,
        scratch_limit: 10,
        derived_limit: 32 << 20,
    };
    let mut consume = |_: Event<'_>, _: Range<usize>| true;
    assert_eq!(
        scan_checked(&req, &mut consume)
            .unwrap_err()
            .fallback_reason,
        violet_markdown::Fallback::Budget
    );
    let small = ParseRequest {
        scratch_limit: 16 << 20,
        derived_limit: 0,
        ..req
    };
    assert_eq!(
        scan_checked(&small, &mut consume)
            .unwrap_err()
            .fallback_reason,
        violet_markdown::Fallback::Budget
    );
}

#[test]
fn partial_edits_never_emit_unbalanced_or_out_of_bounds_tokens() {
    let candidates = [
        "# ",
        "\r",
        "\n",
        "中",
        "a",
        "🐦",
        "*",
        "**",
        "`",
        "$",
        "$$",
        "_",
        "> ",
        "- ",
        "~",
        " [x] ",
        "\\",
        "![",
        "(",
        "]",
        "[",
        "]]",
        "[[",
        "](x)",
        "]:",
        "|",
        "<i>",
        "&amp;",
        "◌",
        "👩🏽‍🔬",
        "::",
        "\t",
        "。",
    ];
    let mut seed = 713391u64;
    for _ in 0..4096 {
        let mut s = String::new();
        for _ in 0..48 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s.push_str(candidates[(seed >> 32) as usize % candidates.len()]);
        }
        let mut stack = Vec::new();
        for (e, r) in events(&s) {
            assert!(s.get(r.clone()).is_some(), "{s:?} {e:?} {r:?}");
            match e {
                Event::Start(tag) => stack.push((tag.end(), r)),
                Event::End(tag) => assert_eq!(stack.pop(), Some((tag, r)), "{s:?}"),
                _ => (),
            }
        }
        assert!(stack.is_empty(), "{s:?}");
    }
}

#[test]
fn physical_lines_match_random_access_and_refuse_unicode_only_breaks() {
    for end in ["", "\n", "\r", "\r\n"] {
        let s = format!("{}终{end}", "\n> 甲\r\n- [ ] 边界\r👩🏽‍🔬\r\n".repeat(87));
        let t = Rope::from_str(&s);
        let (stream, _, positions) = document_events(&t, &|| false, None);
        let positions = positions.unwrap();
        assert!(stream.eq(events(&s)));
        let mut hint = usize::MAX;
        for byte in (0..s.len())
            .step_by(23)
            .chain((0..s.len()).rev().step_by(17))
        {
            let n = t.byte_to_line(byte);
            let expected = (n, t.line_to_byte(n), t.line_to_byte(n + 1));
            assert_eq!(positions.at(byte, hint), Some(expected));
            hint = n;
        }
        assert_eq!(positions.at(s.len(), hint), None);
    }
    for sep in ["\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}"] {
        let t = Rope::from_str(&format!("甲{sep}乙\n丙"));
        assert!(document_events(&t, &|| false, None).2.is_none());
    }
}

#[test]
fn inline_seams_and_flat_containers_keep_spans() {
    let content = "## 章节 **问？**随后\r\n\r\n> 笔记 [[章#节|📖]] $P(x,y)$\r\n\r\n- [x] **好**\r\n- [ ] [[答|*甲*]]\r\n\r\n|列|值|\r\n|---|---|\r\n| a\\|b | [页](book.md) |\r\n|||\r\n";
    for n in (800..1040).step_by(3) {
        compare_source(&format!("{}\r\n\r\n{content}", " ".repeat(n)));
    }
    // Small lists run as a bounded batch. Larger ones use item continuations.
    // Their event ranges must remain identical for every shared prefix item.
    let item = "- [ ] [[笔记#节|标题]] 与 *注*\n";
    let short = item.repeat(3);
    let long = item.repeat(65);
    let mut a = events(&short);
    let mut b = events(&long);
    for stream in [&mut a, &mut b] {
        assert!(matches!(
            stream.next(),
            Some((Event::Start(Tag::List(_)), _))
        ));
    }
    for event in a.take_while(|(e, _)| !matches!(e, Event::End(TagEnd::List(_)))) {
        assert_eq!(Some(event), b.next());
    }
}

#[test]
fn nested_tables_stop_at_the_first_missing_container_prefix() {
    for (open, next) in [
        ("> ", "> "),
        ("> > ", "> > "),
        ("- ", "  "),
        ("1. ", "   "),
        ("> - ", ">   "),
        ("- > ", "  > "),
    ] {
        for last in ["", "一", "| 甲 | 乙 |", "一\n{next}二"] {
            let mut text = format!("{open}列|值\n{next}-|-\n");
            if !last.is_empty() {
                text += next;
                text += &last.replace("{next}", next);
                text.push('\n');
            }
            let boundary = text.len();
            text += "正文 [[资料|链接]]\n";
            let mut table = false;
            let mut outside = false;
            for (ev, span) in events(&text) {
                match ev {
                    Event::Start(Tag::Table(_)) => {
                        assert_eq!(span.end, boundary);
                        table = true;
                    }
                    Event::Start(Tag::List(_) | Tag::BlockQuote | Tag::Item) => {
                        assert!(span.end <= boundary)
                    }
                    Event::Start(Tag::Paragraph) if span.start == boundary => outside = true,
                    _ => {}
                }
            }
            assert!(table && outside);
            compare_source(&text);
        }
    }
    for s in [
        "> 前文\n普通续行\n",
        "> 甲|乙\n> -|-\n> 1|2\n> \n> 文字\n继续\n",
    ] {
        let opening = events(s).next().unwrap();
        assert_eq!(opening.1.end, s.len());
    }
}

#[test]
fn labels_preserve_display_and_first_definition_without_lowercasing_the_source() {
    let raw = "[点击][MASSE] [ί][FFI] [页][a\t b] [中文][] [^Straße]\n\n[Maße]: first \"本行\"\n[masse]: later\n[ﬃ]: ligature\n[a b]: next\n  \"下一行\"\n[中文]: <书.md>\n\n[^STRASSE]: 脚注\n";
    let mut seen = Vec::new();
    let mut display = None;
    for (e, range) in events(raw) {
        match e {
            Event::Start(Tag::Link {
                dest_url, title, ..
            }) => seen.push((dest_url.into_owned(), title.into_owned())),
            Event::FootnoteReference(name) => {
                assert_eq!(&raw[range], "[^Straße]");
                display = Some(name)
            }
            _ => (),
        }
    }
    assert_eq!(
        seen,
        [
            ("first", "本行"),
            ("ligature", ""),
            ("next", "下一行"),
            ("书.md", "")
        ]
        .map(|(s, t)| (s.to_owned(), t.to_owned()))
    );
    assert_eq!(display.as_deref(), Some("Straße"));
    compare_source(raw)
}

#[test]
fn label_length_limit_is_counted_before_case_expansion() {
    for n in [998, 999, 1000] {
        let label = "ß".repeat(n);
        let input = format!("[x][{label}]\n\n[{label}]: first\n");
        assert_eq!(
            events(&input).any(|(e, _)| matches!(e, Event::Start(Tag::Link { .. }))),
            n <= 999
        );
    }
}

#[test]
fn projection_preserves_structural_events_and_single_stars() {
    let unit = "段 **示例？**后来 \\* *[链接](a)* [[图|**标记**]] `*` $x$。  \r\n";
    let s = format!(
        "## 标题\n\n{}\n|a|b|\n|---|---|\n|***甲***|\\|乙|\n\n> **问。**答\n\n{}",
        unit.repeat(64),
        "普通文本\n".repeat(56)
    );
    let t = Rope::from_str(&s);
    let relevant = |(e, r): &Spanned<'_>| !matches!(e, Event::Text(_)) || &s[r.clone()] == "*";
    let all = rope_events(&t, &|| false).collect::<Vec<_>>();
    let projected = projection_events(&t, &|| false, None).0.collect::<Vec<_>>();
    assert!(projected.len() < all.len());
    assert!(
        all.into_iter()
            .filter(relevant)
            .eq(projected.into_iter().filter(relevant))
    );
}
