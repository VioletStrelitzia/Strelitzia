use super::*;
mod clients;

fn model(input: &str, id: &str, format: Format) -> Timeline {
    let text = Rope::from_str(input);
    let schema = Registry::default().detect(&text).expect("recognised");
    assert_eq!(schema.title, BUILTINS.0[id].title);
    let timeline = Timeline::parse(&text, format, &schema, &|| false).unwrap();
    for (i, event) in timeline.events.iter().enumerate() {
        assert_eq!(timeline.locate(event.range().start), i);
        if let Some(pair) = event.pair {
            let linked = &timeline.events[pair as usize];
            assert_eq!(linked.pair, Some(i as u32));
            assert_eq!(linked.id(&text), event.id(&text));
        }
    }
    timeline
}

#[test]
fn native_samples_metadata_and_source_order() {
    let atif = include_str!("../../../../docs/traces/trajectory.json");
    let trace = model(atif, "atif", Format::Json);
    assert_eq!(
        (trace.records, trace.turns, trace.calls, trace.pairs),
        (5, 2, 1, 1)
    );
    assert_eq!(
        trace.events.iter().map(|x| x.role).collect::<Vec<_>>(),
        [
            Role::User,
            Role::Assistant,
            Role::Call,
            Role::Result,
            Role::Assistant,
            Role::User,
            Role::Assistant
        ]
    );
    assert_eq!(
        trace.events[3].name(&Rope::from_str(atif)).as_deref(),
        Some("read_file")
    );
    let codex = include_str!("../../../../docs/traces/rollout.jsonl");
    let trace = model(codex, "codex", Format::JsonLines);
    assert_eq!(
        (trace.records, trace.turns, trace.calls, trace.pairs),
        (5, 1, 1, 1)
    );
    assert_eq!(trace.events[2].pair, Some(3));
    assert_eq!(trace.events[4].turn, 1);
}

#[test]
fn embedded_arrays_parallel_calls_and_unknown_events() {
    for (input, id, n, pairs) in [
        (
            r#"{"messages":[{"role":"user","content":[{"type":"text","text":"one"},{"type":"text","text":"two"}]},{"role":"assistant","content":null,"tool_calls":[{"id":"1","function":{"name":"f","arguments":"{}"}},{"id":"2","function":{"name":"g","arguments":"{}"}}]},{"role":"tool","tool_call_id":"2","content":"b"},{"role":"tool","tool_call_id":"1","content":"a"}]}"#,
            "messages",
            6,
            2,
        ),
        (
            r#"[{"role":"system","content":"Test"},{"role":"user","content":"问题"},{"role":"assistant","content":"答复"}]"#,
            "turns",
            3,
            0,
        ),
        (
            r#"{"conversations":[{"from":"human","value":"ok?"},{"from":"gpt","value":"yes"}]}"#,
            "sharegpt",
            2,
            0,
        ),
        (
            r#"{"output":[{"type":"function_call","name":"echo","call_id":"x","arguments":"{}"},{"type":"function_call_output","call_id":"x","output":"hi"}]}"#,
            "responses",
            2,
            1,
        ),
        (
            r#"[{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"hi"},{"type":"tool_use","name":"x","input":{},"id":"a"}]}},{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"a","content":"yes"}]}}]"#,
            "claude",
            3,
            1,
        ),
    ] {
        let m = model(input, id, Format::Json);
        assert_eq!((m.events.len(), m.pairs), (n, pairs));
        if id == "messages" {
            assert_eq!(m.events[2].pair, Some(5));
            assert_eq!(m.turns, 1)
        }
        if id == "claude" {
            assert_eq!(m.turns, 0)
        }
    }
}

#[test]
fn custom_mapping_and_byte_exact_splices() {
    let config = toml::from_str::<Config>(
        r#"
[formats]
logdata = { template="jsonl", schema="local",view="data" }
[trajectories.local]
title="Team log"
records=["$"]
role=["actor"]
aliases={operator="user",planner="assistant"}
[[trajectories.local.parts]]
path="details"
body=["text"]
when="type"
values=["dialog"]
"#,
    )
    .unwrap();
    let input = r#"{"type":"dialog","actor":"operator","details":{"text":"\u4f60\u597d\n\"ok\"","a":0.0000},"x":1,"x":2}"#;
    let t = Rope::from_str(input);
    let path = Path::new("a.LOGDATA");
    let mut analysis = Analysis::for_path(path, &config);
    let schema = config.detect_trajectory(&mut analysis, path, &t).unwrap();
    let m = Timeline::parse(&t, Format::JsonLines, &schema, &|| false).unwrap();
    let e = &m.events[0];
    assert_eq!(e.role, Role::User);
    let decoded = e.value(&t).unwrap();
    assert_eq!(decoded, "你好\n\"ok\"");
    assert_eq!(
        e.replacement(&t, &decoded).unwrap(),
        t.byte_slice(e.range()).to_string()
    );
    let mut edited = input.to_string();
    edited.replace_range(e.range(), &e.replacement(&t, "new\n𠀀\\n").unwrap());
    assert_eq!(
        edited,
        input.replace(r#"\u4f60\u597d\n\"ok\""#, r#"new\n𠀀\\n"#)
    );
    assert_eq!(edited.lines().count(), 1);
    assert!(toml::from_str::<Config>("[trajectories.broken]\nrecords=[]").is_err());
    assert!(toml::from_str::<Config>("[formats.a]\ntemplate='csv'\nschema='atif'").is_err());
}

#[test]
fn ambiguity_cancellation_size_and_invalid_lines() {
    let input = r#"{"messages":[{"role":"assistant","tool_calls":[{"id":"a","function":{"arguments":"first"}},{"id":"a","function":{"arguments":"second"}}]},{"role":"tool","tool_call_id":"a","content":"ambiguous"},{"role":"tool","content":"no id"}]}"#;
    let m = model(input, "messages", Format::Json);
    assert_eq!((m.calls, m.pairs), (2, 0));
    let schema = &BUILTINS.0["turns"];
    for invalid in ["{", "{}\n{", r#"{"role":"user","content":"bad\z"}"#] {
        assert!(
            Timeline::parse(&Rope::from_str(invalid), Format::JsonLines, schema, &|| {
                false
            })
            .is_err()
        );
    }
    let entry = "{\"role\":\"user\",\"content\":\"☃\",\"tag\":42}\r\n";
    let t = Rope::from_str(&entry.repeat(33_000));
    assert!(Timeline::parse(&t, Format::JsonLines, schema, &|| true).is_err());
    let m = Timeline::parse(&t, Format::JsonLines, schema, &|| false).unwrap();
    assert_eq!(m.records, 33_000);
    assert!(m.storage_bytes() <= 64 * 33_000);
    assert_eq!(m.events.last().unwrap().value(&t).unwrap(), "☃");
    let t = Rope::from_str(&format!(
        "{{\"role\":\"user\",\"content\":\"{}\"}}",
        r#"\ud83d\ude80"#.repeat(24_000)
    ));
    let m = Timeline::parse(&t, Format::JsonLines, schema, &|| false).unwrap();
    assert!(m.events[0].editable(&t).is_none());
    assert!(m.events[0].preview(&t, 64).starts_with("🚀"));
}

#[test]
fn edited_lines_match_a_full_reparse_including_link_targets() {
    use violet_document::Pending;
    let source = include_str!("../../../../docs/traces/rollout.jsonl").replace('\n', "\r\n");
    let schema = &BUILTINS.0["codex"];
    let original = Rope::from_str(&source);
    let full =
        Document::for_trajectory(Format::JsonLines, &original, schema, None, false, || false);
    let Model::Timeline(trace) = &full.snapshot().unwrap().model else {
        panic!()
    };
    assert!(full.needs_trace_source());
    for i in 1..trace.events.len() {
        for value in ["", "新值", "line 1\nline 2\\next", "👉 \"ok\""] {
            let mut buf = Buffer::new(original.clone());
            let range = trace.events[i].range();
            let encoded = trace.events[i].replacement(&original, value).unwrap();
            let mut sel = vec![Selection {
                anchor: range.start,
                head: range.end,
            }];
            let changes = buf.replace(&mut sel, &encoded);
            let mut pending = Pending::default();
            pending.record(buf.text(), original.len_lines(), &changes);
            let doc = Document::for_trajectory(
                Format::JsonLines,
                buf.text(),
                schema,
                Some((&full, &pending)),
                true,
                || false,
            );
            let expected =
                Timeline::parse(buf.text(), Format::JsonLines, schema, &|| false).unwrap();
            let Model::Timeline(t) = &doc.snapshot().unwrap().model else {
                panic!()
            };
            assert_eq!(t, &expected);
            assert!(!doc.needs_trace_source());
            assert_eq!(t.events[i].value(buf.text()).unwrap(), value);
            let lines = buf.text().len_lines();
            let undo = buf.history(&mut sel, false);
            let mut pending = Pending::default();
            pending.record(buf.text(), lines, &undo);
            let restored = Document::for_trajectory(
                Format::JsonLines,
                buf.text(),
                schema,
                Some((&doc, &pending)),
                false,
                || false,
            );
            let Model::Timeline(after) = &restored.snapshot().unwrap().model else {
                panic!()
            };
            assert_eq!(after, trace);
        }
    }
    let mut body = Buffer::new(original.clone());
    let range = trace.events[2].range();
    let mut sel = vec![Selection {
        anchor: range.start,
        head: range.end,
    }];
    let changes = body.replace(&mut sel, "\"x\",\"extra\":false");
    let mut delta = Pending::default();
    delta.record(body.text(), original.len_lines(), &changes);
    let edited = Document::for_trajectory(
        Format::JsonLines,
        body.text(),
        schema,
        Some((&full, &delta)),
        false,
        || false,
    );
    let Model::Timeline(next) = &edited.snapshot().unwrap().model else {
        panic!()
    };
    assert_eq!(
        next,
        &Timeline::parse(body.text(), Format::JsonLines, schema, &|| false).unwrap()
    );
}

#[test]
fn long_named_array_streams_and_cancel_does_not_produce_partial_results() {
    use violet_document::data::Issue;
    let schema = &BUILTINS.0["messages"];
    let record = r#"{"role":"assistant","content":"测试","metadata":{"extra":true}}"#;
    let text = Rope::from_str(&format!(
        "{{\"messages\":[{}]}}",
        vec![record; 30_000].join(",")
    ));
    let trace = Timeline::parse(&text, Format::Json, schema, &|| false).unwrap();
    assert_eq!(trace.events.len(), 30_000);
    let count = std::cell::Cell::new(0);
    let result = Timeline::parse(&text, Format::Json, schema, &|| {
        count.set(count.get() + 1);
        count.get() > 400
    });
    assert_eq!(result.unwrap_err(), Issue::Cancelled);
    let mut damaged = text.clone();
    damaged.remove(damaged.len_chars() - 1..);
    assert!(matches!(
        Timeline::parse(&damaged, Format::Json, schema, &|| false),
        Err(Issue::Invalid(_))
    ));
    assert!(
        Registry::default()
            .detect(&Rope::from_str(r#"{"role":"owner","content":"user"}"#))
            .is_none()
    );
    assert!(
        Registry::default()
            .detect(&Rope::from_str(r#"{"actor":"human","content":"test"}"#))
            .is_none()
    );
}

#[test]
fn conditional_parts_keep_codex_metadata_out_of_conversation_turns() {
    let raw = r#"{"type":"event_msg","payload":{"type":"user_message","message":"hello"}}
{"type":"response_item","payload":{"role":"user","type":"message","content":[{"type":"input_text","text":"hello"}]}}
{"type":"response_item","payload":{"role":"assistant","type":"message","content":[{"type":"output_text","text":"hi"}]}}"#;
    let trace = model(raw, "codex", Format::JsonLines);
    assert_eq!(trace.events[0].role, Role::Event);
    assert_eq!(trace.turns, 1);
}
