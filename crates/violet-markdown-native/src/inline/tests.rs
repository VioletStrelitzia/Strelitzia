use super::*;

// Keep one full-tokenized path in tests so the batching proof is
// independent of the document consumer and the event coalescer.
fn check_paragraph(body: &str, quote: bool) {
    let run = |whole: bool| {
        let mut parser = Parser::new(Source::Str(body), &|| false);
        let mut rows = parser.source.lines(&|| false);
        if quote {
            for row in &mut rows {
                assert!(row.raw(&parser.source).starts_with("> "));
                row.advance(2);
            }
        }
        parser.tasks.clear();
        if whole {
            parser.tokens(Text::new(&parser.source, &rows, false));
        } else if parser.plain_lines(&rows) {
            parser.prose(Rows::from(rows));
        } else {
            parser.rich_lines(&rows);
        }
        parser.collect::<Vec<_>>()
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn batching_matches_one_pass_between_and_across_inline_scopes() {
    for prefix in ["", "> "] {
        for nl in ["\n", "\r\n", "\r"] {
            let quoted = !prefix.is_empty();
            for n in [15, 16, 17, 31, 32, 33, 127] {
                let lines = (0..n)
                    .map(|i| {
                        format!(
                            "{prefix}  第 {i} 行{}{}",
                            ["", " ", "  ", "\t  "][i % 4],
                            nl
                        )
                    })
                    .collect::<String>();
                check_paragraph(&lines, quoted);
            }
            for (left, right) in [
                ("**未完", "末行**"),
                ("~~甲", "乙~~"),
                ("[甲", "乙](path.md)"),
                ("``a", "b``"),
                ("$x+", "y$"),
                ("[[路径|", "别名]]"),
                ("{ $a ", "}$b$"),
                ("![[图|", "别名]]"),
                ("*外 **内", "内** 外*"),
                ("plain", "unfinished ["),
            ] {
                let span =
                    format!("{prefix}**行内** [标题](a) 文字 $x$ [[书目|书]]{nl}").repeat(64);
                let inner = format!("{prefix}段落 *继续*{nl}").repeat(53);
                let block =
                    format!("{span}{prefix}正文 {left}{nl}{inner}{prefix}{right}{nl}{span}");
                check_paragraph(&block, quoted);
            }
        }
    }
}

#[test]
fn long_closed_spans_deliver_before_the_end_and_honour_cancellation() {
    let stop = std::cell::Cell::new(false);
    let cancelled = || stop.get();
    let text = "**已配对** [参考](a) 与 $x$。\n".repeat(512);
    let mut parser = Parser::new(Source::Str(&text), &cancelled);
    assert!(matches!(
        parser.next(),
        Some((Event::Start(Tag::Paragraph), _))
    ));
    assert!(parser.out.len() < 160);
    assert!(matches!(parser.tasks.last(), Some(Action::Inline(_))));
    stop.set(true);
    assert!(parser.by_ref().count() < 160);
    assert!(parser.cancelled);
}

#[test]
fn unbroken_spans_borrow_while_crossings_keep_removed_bytes_out() {
    let text = "> 甲 **乙** `第一行\n> 第二行` 丙\n";
    let tokens = events(text).collect::<Vec<_>>();
    assert!(
        tokens
            .iter()
            .any(|(e, _)| matches!(e,Event::Code(v) if v=="第一行 第二行"))
    );
    assert!(
        tokens
            .iter()
            .any(|(e, _)| matches!(e, Event::Text(Cow::Borrowed("乙"))))
    );
    let stream = "|a|\n|---|\n|**甲\\|乙** `a\\|b`|\n";
    let tokens = events(stream).collect::<Vec<_>>();
    assert!(
        tokens
            .iter()
            .any(|(e, _)| matches!(e,Event::Code(v) if v=="a|b"))
    );
    for (e, r) in tokens {
        if let Event::Text(text) = e {
            assert_eq!(&stream[r], text)
        }
    }
}

#[test]
fn no_future_closer_keeps_events_streaming_instead_of_buffering_a_paragraph() {
    for head in [
        "前言 [",
        "正文 ![",
        "段落 [[",
        "前言 _a",
        "开头 **甲",
        "开头 ~~甲",
        "开头 ",
    ] {
        let body = if head == "开头 " {
            "嵌套 **甲 *乙* 结尾** 与 $y$ 和 |a| \r\n"
        } else {
            "继续 | 分隔 值与 $x$ 和 `a`。  \n"
        };
        let src = format!("{head}\n{}终点", body.repeat(384));
        check_paragraph(&src, false);
        let mut parser = Parser::new(Source::Str(&src), &|| false);
        let _ = parser.next();
        assert!(
            matches!(parser.tasks.last(), Some(Action::Inline(_))),
            "{head}"
        );
        assert!(parser.out.len() < 160);
    }
}

#[test]
fn late_closure_preserves_clipped_aliases_raw_text_normalized_atoms_and_offsets() {
    for (start, finish) in [
        ("一个 **甲", "乙**"),
        ("未完 [说明", "结束](ref)"),
        ("图片 ![说明", "结束](ref)"),
        ("未完 [[说明", "| 结尾]]"),
        ("段落 _说明", "结束_"),
    ] {
        for atom in [
            " *局部强调* ` a ` ``x`` \\* 和 &acE; | &lt; | $$ab$$",
            " `第一行\n第二行` $a\nb$ <br/> <https://example.org/>",
            " [[`别|名`]] [[**别|名**]] [[目标|*斜体*]]",
            " [^k] 和 **a _bc_ d** ~~x~~ &NotEqualTilde; [其他](url)",
            " [**a**][XX] # 😀 \\\r\n\\_A\\_ &amp;",
        ] {
            let src = format!(
                "{start}\n{}{atom}\n{}{finish}",
                "内容 $x$ | 文字 `a`\n".repeat(90),
                "下一行\n".repeat(48)
            );
            check_paragraph(&src, false);
            let quote = src
                .lines()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join("\r\n");
            check_paragraph(&quote, true);
            let rope = Rope::from_str(&src);
            assert_eq!(
                events(&src).collect::<Vec<_>>(),
                rope_events(&rope, &|| false).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn a_far_closer_drains_in_small_cancelable_batches() {
    let requested = std::cell::Cell::new(false);
    let stop = || requested.get();
    let src = format!(
        "开始 **项目\n{}`x**` 结束**",
        "内联 `x`，文字 $y$。\n".repeat(4096)
    );
    let mut parser = Parser::new(Source::Str(&src), &stop);
    parser.next().unwrap();
    assert!(parser.replay.is_some());
    assert!(parser.out.len() < 160);
    assert!(parser.by_ref().take(170).count() == 170);
    requested.set(true);
    assert!(parser.by_ref().count() < 128);
    assert!(parser.cancelled);
}

#[test]
fn wide_atx_quote_and_plain_rows_deliver_before_siblings() {
    assert!(size_of::<brackets::Bracket>() <= 16);
    assert!(size_of::<emphasis::Run>() <= 16);
    for (head, tail) in [
        ("# ", TagEnd::Heading(1)),
        ("> ", TagEnd::BlockQuote),
        ("", TagEnd::Paragraph),
        ("- ", TagEnd::List(false)),
    ] {
        let src = format!(
            "{head}开头 **甲{}乙**\n\n## 后一节\n",
            "甲 `x` $y$ [Z](x) ".repeat(1200)
        );
        let mut parser = Parser::new(Source::Str(&src), &|| false);
        parser.next().unwrap();
        assert!(parser.out.len() < 4096);
        let mut last = None;
        let mut links = 0;
        let mut saw_next = false;
        for (event, range) in parser {
            if event == Event::Start(Tag::Heading { level: 2 }) {
                assert_eq!(last, Some(Event::End(tail)));
                saw_next = true;
            }
            if matches!(event, Event::Start(Tag::Link { .. })) {
                assert_eq!(&src[range], "[Z](x)");
                links += 1;
            }
            last = Some(event)
        }
        assert!(saw_next);
        assert_eq!(links, 1200);
    }
}

#[test]
fn a_certified_terminal_delivers_without_spooling_and_keeps_ranges() {
    let rows = "公式 $x$ 和 `world`，a | b   \r\n".repeat(307);
    for (open, end) in [
        ("**", "**"),
        ("*", "*"),
        ("_", "_"),
        ("__", "__"),
        ("~~", "~~"),
        ("~", "~"),
        ("[", "](folder/abc.md)"),
        ("![", "](img.png \"title\")"),
    ] {
        let body = format!("前文 {open}开头\n{rows}结束{end}");
        check_paragraph(&body, false);
        let quote = body
            .lines()
            .map(|s| format!("> {s}"))
            .collect::<Vec<_>>()
            .join("\r\n");
        check_paragraph(&quote, true);
        let mut parser = Parser::new(Source::Str(&body), &|| false);
        parser.next().unwrap();
        assert!(parser.replay.is_none(), "{open}");
        assert!(matches!(parser.tasks.last(), Some(Action::Inline(_))));
        let full = events(&body).collect::<Vec<_>>();
        let rope = Rope::from_str(&body);
        assert_eq!(full, rope_events(&rope, &|| false).collect::<Vec<_>>());
        assert!(
            matches!(&full[2],(Event::Start(_),span) if span.start=="前文 ".len() && span.end==body.len()),
            "{open}"
        );
    }
}

#[test]
fn oversized_probe_and_brace_walk_yield_to_cancellation() {
    let src = format!("正文 **开头\n{}结束**", "长段 ".repeat(50000));
    let mut scope = atoms::MathScope::default();
    assert!(!scope.advance(src.as_bytes(), src.len(), &|| true));
}

#[test]
fn ambiguous_terminal_never_changes_the_original_scan() {
    let rows = "中英 mixed `code` $x+y$ | 单元   \n".repeat(301);
    for (left, right) in [
        ("[", "结尾\\](a)"),
        ("[", "`末行](a`)"),
        ("![", "$末行](a$)"),
        ("[", "[内](a)结尾](b)"),
        ("[", "末行](a)省略"),
        ("[", "末行](b \"a)\")"),
        ("[", "末行](a(abc))"),
        ("[", "结尾](<t>)"),
        ("**", "结尾 **"),
        ("**", "结尾***"),
        ("*", "末 *甲* 末*"),
        ("__", "_ x __"),
        ("_", "结尾\\_"),
        ("**", "**x**尾**"),
        ("**", "`**` 末**"),
        ("~~", "a\\~~"),
        ("***", "结尾***"),
        ("[[路径|", "别名]]"),
        ("[", "末尾](a]b)"),
        ("[", "[a][x]词](b)"),
    ] {
        let body = format!("前文 {left}开始\n{rows}{right}");
        check_paragraph(&body, false);
    }
}
