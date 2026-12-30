use super::*;

#[test]
fn dsh_distinguishes_injected_context_and_duplicate_calls() {
    let raw = r#"{"type":"session","version":4}
{"type":"user/message","time":1,"seq":1,"data":{"source":{"kind":"user"},"content":[{"type":"text","text":"only turn"}]}}
{"type":"user/message","time":2,"seq":2,"data":{"source":{"kind":"time-context"},"role":"user","content":[{"type":"text","text":"clock"}]}}
{"type":"assistant/message","time":3,"seq":3,"data":{"message":{"role":"assistant","content":[{"type":"reasoning","text":"plan"},{"type":"tool-call","name":"r","id":"c","arguments":"{}"}]}}}
{"type":"tool/call","time":4,"seq":4,"data":{"callId":"c","name":"r","arguments":{"path":"a"}}}
{"type":"tool/result","time":5,"seq":5,"data":{"message":{"role":"tool","toolCallId":"c","content":[{"type":"text","text":"done"}]}}}"#;
    let t = model(raw, "dsh", Format::JsonLines);
    assert_eq!((t.turns, t.calls, t.pairs), (1, 1, 1));
    assert_eq!(t.events[2].role, Role::Event);
    assert_eq!(t.events[3].role, Role::Reasoning);
    assert_eq!(
        t.events[5].value(&Rope::from_str(raw)).as_deref(),
        Some("done")
    );
}

#[test]
fn agy_keeps_tool_results_unlinked_when_ids_are_absent() {
    let raw = r#"{"step_index":0,"type":"USER_INPUT","source":"USER_EXPLICIT","content":"start"}
{"step_index":1,"type":"PLANNER_RESPONSE","source":"MODEL","thinking":"plan","tool_calls":[{"name":"r","args":{"a":1}}]}
{"step_index":2,"type":"GENERIC","source":"MODEL","content":"unknown"}
{"step_index":3,"type":"PLANNER_RESPONSE","source":"MODEL","content":"ok"}
{"step_index":4,"type":"ERROR_MESSAGE","source":"SYSTEM","content":"stop"}"#;
    let t = model(raw, "agy", Format::JsonLines);
    assert_eq!((t.turns, t.calls, t.pairs), (1, 1, 0));
    assert_eq!(
        t.events.iter().map(|e| e.role).collect::<Vec<_>>(),
        [
            Role::User,
            Role::Reasoning,
            Role::Call,
            Role::Event,
            Role::Assistant,
            Role::Error
        ]
    );
}

#[test]
fn kimi_prefers_wire_over_messages_nested_in_context() {
    let raw = r#"{"type":"metadata","protocol_version":1,"created_at":1}
{"type":"turn.prompt","agentId":"a","input":[{"type":"text","text":"hi"}]}
{"type":"context.append_message","agentId":"a","message":{"role":"user","content":[{"type":"text","text":"hi"}]}}
{"type":"context.append_loop_event","agentId":"a","event":{"type":"content.part","part":{"type":"think","think":"plan"}}}
{"type":"context.append_loop_event","agentId":"a","event":{"type":"tool.call","name":"read","toolCallId":"a","args":{}}}
{"type":"context.append_loop_event","agentId":"a","event":{"type":"tool.result","toolCallId":"a","result":{"output":"ok"}}}
{"type":"context.append_loop_event","agentId":"a","event":{"type":"content.part","part":{"type":"text","text":"done"}}}"#;
    let t = model(raw, "kimi", Format::JsonLines);
    assert_eq!((t.turns, t.calls, t.pairs), (1, 1, 1));
    assert_eq!(t.events[3].role, Role::Reasoning);
    assert_eq!(t.events[6].role, Role::Assistant);
}

#[test]
fn zcode_reads_tail_discriminator_and_only_new_request_messages() {
    let raw = r#"{"requestId":"a","request":{"body":"PADDING","messages":[{"role":"user","content":"question"}]},"response":{"text":"","toolCalls":[{"id":"b","name":"f","input":{}},{"id":"c","name":"g","input":{}}]},"type":"model_io"}
{"requestId":"b","request":{"messages":[{"role":"user","content":"question"},{"role":"assistant","content":"old"},{"role":"tool","toolCallId":"c","content":"two"},{"role":"tool","toolCallId":"b","content":"one"}]},"response":{"text":"ok"},"type":"model_io"}"#.replace("PADDING",&"甲🪶".repeat(4500));
    let t = model(&raw, "zcode", Format::JsonLines);
    let unicode = raw.replacen('甲', "\u{2028}", 1);
    let other = model(&unicode, "zcode", Format::JsonLines);
    assert_eq!(t.events.len(), other.events.len());
    assert_eq!((t.turns, t.calls, t.pairs, t.events.len()), (1, 2, 2, 6));
    assert_eq!(t.events[1].pair, Some(4));
    assert_eq!(t.events[2].pair, Some(3));
    assert_eq!(t.events[5].role, Role::Assistant);
    assert!(Schema::probe(&Rope::from_str(&raw)).len() <= 20 * 1024 + 4);
}

#[test]
fn zcode_session_links_both_halves_of_the_same_part() {
    let raw = r#"{"type":"zcode_message","role":"user","parts":[{"type":"text","text":"start"}]}
{"type":"zcode_message","role":"assistant","parts":[{"type":"tool","tool":"read","callID":"c","state":{"input":{},"output":"done"}},{"type":"text","text":"ok"}]}"#;
    let t = model(raw, "zcode_session", Format::JsonLines);
    assert_eq!((t.events.len(), t.turns, t.calls, t.pairs), (4, 1, 1, 1));
    assert_eq!(t.events[1].pair, Some(2));
}

#[test]
fn multi_part_jsonl_edits_preserve_sibling_time_and_inherited_names() {
    let raw = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"before"},{"type":"tool_use","id":"c","input":"{}","name":"f"},{"type":"text","text":"after"}]},"timestamp":"t1"}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"c","content":"done"}]},"timestamp":"t2"}"#;
    let text = Rope::from_str(raw);
    let schema = &BUILTINS.0["claude"];
    let full = Document::for_trajectory(Format::JsonLines, &text, schema, None, false, || false);
    let Model::Timeline(initial) = &full.snapshot().unwrap().model else {
        panic!()
    };
    for e in &initial.events {
        for value in ["", "改动\n\"escaped\" 🪶"] {
            let range = e.range();
            let mut buf = Buffer::new(text.clone());
            let mut sel = vec![Selection {
                anchor: range.start,
                head: range.end,
            }];
            let changes = buf.replace(&mut sel, &e.replacement(&text, value).unwrap());
            let mut pending = violet_document::Pending::default();
            pending.record(buf.text(), text.len_lines(), &changes);
            let edited = Document::for_trajectory(
                Format::JsonLines,
                buf.text(),
                schema,
                Some((&full, &pending)),
                false,
                || false,
            );
            let Model::Timeline(actual) = &edited.snapshot().unwrap().model else {
                panic!()
            };
            assert_eq!(
                actual,
                &Timeline::parse(buf.text(), Format::JsonLines, schema, &|| false).unwrap()
            );
            assert_eq!(
                actual.events.last().unwrap().name(buf.text()).as_deref(),
                Some("f")
            );
        }
    }
}

#[test]
fn attachments_subtasks_and_failed_tools_do_not_become_new_turns() {
    for (id, raw) in [
        (
            "claude",
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"x","input":{}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","is_error":true,"tool_use_id":"x","content":"error"}]}}"#,
        ),
        (
            "dsh",
            r#"{"type":"tool/call","time":1,"seq":1,"data":{"callId":"x","arguments":{}}}
{"type":"tool/result","time":2,"seq":2,"data":{"message":{"isError":true,"toolCallId":"x","content":[{"type":"text","text":"error"}]}}}"#,
        ),
        (
            "kimi",
            r#"{"type":"metadata","protocol_version":1,"created_at":1}
{"type":"turn.prompt","agentId":"b","input":[{"type":"text","text":"task"}],"origin":{"kind":"task"}}
{"type":"context.append_loop_event","event":{"type":"tool.call","toolCallId":"x","args":{}}}
{"type":"context.append_loop_event","event":{"type":"tool.result","toolCallId":"x","result":{"isError":true,"output":"error"}}}"#,
        ),
        (
            "zcode",
            r#"{"type":"model_io","requestId":"r","request":{"messages":[]},"response":{"toolCalls":[{"id":"x","input":{}}]}}
{"type":"model_io","requestId":"s","request":{"messages":[{"role":"tool","isError":true,"toolCallId":"x","content":"error"}]}}"#,
        ),
    ] {
        let t = model(raw, id, Format::JsonLines);
        assert_eq!((t.turns, t.pairs), (0, 1), "{id}");
        assert_eq!(t.events.last().unwrap().role, Role::Error, "{id}");
    }
    let raw = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_image","image_url":"opaque"}]}}"#;
    let t = model(raw, "codex", Format::JsonLines);
    assert_eq!(t.events[0].role, Role::Event);
    assert_eq!(t.turns, 0);
}

#[test]
fn large_files_only_opt_in_when_the_template_selects_a_trace() {
    let config: Config = toml::from_str(
        r#"
        [formats]
        rawdata = {template = "jsonl",schema = "json"}
        runlog = {template = "jsonl",schema = "dsh"}
    "#,
    )
    .unwrap();
    let probe = config.trace_probe();
    let t = Rope::from_str(r#"{"role":"user","content":"example"}"#);
    assert!(probe(Path::new("data.jsonl"), &t));
    assert!(!probe(Path::new("data.txt"), &t));
    assert!(!probe(Path::new("data.rawdata"), &t));
    assert!(probe(Path::new("data.runlog"), &Rope::from_str("{}")));
    assert!(!probe(Path::new("data.jsonl"), &Rope::from_str("{}")));
}

#[test]
fn short_previews_share_the_same_scalar_limit_across_escapes_and_chunks() {
    let schema = &BUILTINS.0["turns"];
    for pad in [0, 970, 984, 2021] {
        let input = format!(
            "{{\"pad\":\"{}\",\"role\":\"user\",\"content\":\"甲\\u0085乙\"}}\r\n\
             {{\"role\":\"assistant\",\"content\":\"甲乙𠀀\\n丙\"}}\r\n\
             {{\"role\":\"assistant\",\"content\":\"甲乙𠀀\"}}\n",
            "x".repeat(pad)
        );
        let t = Rope::from_str(&input);
        let trace = Timeline::parse(&t, Format::JsonLines, schema, &|| false).unwrap();
        assert_eq!(trace.events[0].preview(&t, 3), "甲 乙");
        assert_eq!(trace.events[1].preview(&t, 3), "甲乙𠀀…");
        assert_eq!(trace.events[1].detail_preview(&t), "甲乙𠀀\n丙");
        assert_eq!(trace.events[2].preview(&t, 3), "甲乙𠀀");
        assert_eq!(trace.events[2].preview(&t, 0), "…");
    }
}

#[test]
fn long_result_preview_is_bounded_but_source_and_copy_are_complete() {
    let raw = format!(
        r#"{{"role":"tool","content":"first\nsecond\ndata:image/png;base64,{}"}}"#,
        "a".repeat(300_000)
    );
    let text = Rope::from_str(&raw);
    let timeline = model(&raw, "turns", Format::JsonLines);
    let item = &timeline.events[0];
    assert_eq!(
        item.detail_preview(&text),
        "first\nsecond\ndata:image/png;base64,…"
    );
    assert!(!item.preview(&text, 60).contains('\n'));
    assert!(item.editable(&text).is_none());
    assert!(item.value(&text).unwrap().ends_with(&"a".repeat(300_000)));
}
