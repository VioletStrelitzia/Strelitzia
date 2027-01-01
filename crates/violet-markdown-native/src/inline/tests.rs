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
