use super::*;

#[test]
fn diagnostics_only_link_the_run_buffer() {
    for (line, file, want) in [
        (
            r#"  File "C:\work\试验.py", line 3, in main"#,
            "试验.py",
            Some(3),
        ),
        ("   --> /tmp/a b.rs:19:4", "a b.rs", Some(19)),
        ("    at main (/tmp/f.js:8:27)", "f.js", Some(8)),
        ("word.py:3", "d.py", None),
        ("x.c:0:10", "x.c", None),
        ("x.c:90a", "x.c", None),
        ("x.c:1: warning", "x.c", Some(1)),
    ] {
        assert_eq!(source_line(line, file), want);
    }
}

#[test]
fn split_utf8_crlf_stderr_and_output_bounds() {
    let bytes = "实验🍊\r\nnext".as_bytes();
    for n in 1..bytes.len() {
        let mut output = Output::default();
        output.append(false, &bytes[..n], false);
        output.append(false, &bytes[n..], true);
        output.append(true, b"issue", true);
        assert_eq!(
            output.lines,
            [
                (false, "实验🍊".into()),
                (false, "next".into()),
                (true, "issue".into())
            ]
        );
    }
    let mut output = Output::default();
    output.append(false, &vec![b'\n'; MAX_LINES + 5], true);
    assert!(output.clipped);
    assert_eq!(output.lines.len(), MAX_LINES);
}

#[cfg(target_os = "linux")]
#[test]
fn explicit_run_stdin_snapshot_stop_limit_and_changed_source() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    violet_modules::init(dir.path(), [None, None]);
    let path = dir.path().join("hello $中文; space.sh");
    let original = "printf 'ready\\n'; read -r x; printf '%s' \"$x\"; printf 'done' >&2; exit 7";
    fs::write(&path, original)?;
    let hash = ws::fingerprint(&path)?;
    let invoke = |text: Option<&str>| {
        Process::start(Source {
            path: path.clone(),
            hash,
            snapshot: text.map(Rope::from_str),
            runner: runners::for_extension("sh").unwrap(),
            install: true,
            tool: ws::utility::executable("bash")?,
        })
    };
    fn collect(process: Process) -> (Result<Option<i32>, String>, [Vec<u8>; 2]) {
        let mut data: [Vec<u8>; 2] = Default::default();
        loop {
            match process.events.recv_blocking().unwrap() {
                Notice::Compiling | Notice::Executing => {}
                Notice::Output(chunk) => {
                    for (a, b) in data.iter_mut().zip(chunk) {
                        a.extend(b);
                    }
                }
                Notice::End(status) => return (status, data),
            }
        }
    }
    let child = invoke(None)?;
    child
        .input
        .as_ref()
        .unwrap()
        .try_send("世界".into())
        .unwrap();
    let (result, streams) = collect(child);
    assert_eq!(result, Ok(Some(7)));
    assert_eq!(streams[0], "ready\n世界".as_bytes());
    assert_eq!(streams[1], b"done");
    for _ in 0..6 {
        let (code, buffers) = collect(invoke(Some("printf tail"))?);
        assert_eq!(code, Ok(Some(0)));
        assert_eq!(buffers[0], b"tail");
    }
    let mut waiting = invoke(Some("echo started; sleep 60"))?;
    while let Ok(event) = waiting.events.recv_blocking() {
        if matches!(event, Notice::Output(_)) {
            break;
        }
    }
    waiting.stop();
    assert_eq!(collect(waiting).0.unwrap_err(), "Stopped");
    let (limited, contents) = collect(invoke(Some("yes x"))?);
    assert!(limited.unwrap_err().contains("limit"));
    assert_eq!(contents[0].len(), 256 << 10);
    assert_eq!(fs::read_to_string(&path)?, original);
    fs::write(&path, "echo changed")?;
    assert!(collect(invoke(None)?).0.unwrap_err().contains("changed"));
    Ok(())
}
