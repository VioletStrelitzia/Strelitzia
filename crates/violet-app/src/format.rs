//! Selection formatting has no file-writing privileges. Review the document
//! revision again when the worker returns, without stealing the user's focus.
use super::*;
use anyhow::{Result, ensure};
use std::process::Command;
use ws::utility::{executable, run_tool};

pub struct ResultText {
    pub path: PathBuf,
    version: ws::review::Version,
    range: Range<usize>,
    result: Result<String, String>,
}
fn pretty_json(input: &str) -> Result<String> {
    // Preserve numeric lexemes, duplicate keys, escape sequences and order.
    serde_json::from_str::<serde::de::IgnoredAny>(input)?;
    let mut s = String::with_capacity(input.len());
    let mut quote = false;
    let mut escape = false;
    let mut depth = 0usize;
    let mut prev = None;
    let mut chars = input.chars().peekable();
    let newline = |s: &mut String, d: usize| {
        s.push('\n');
        s.extend(std::iter::repeat_n(' ', d * 2));
    };
    while let Some(c) = chars.next() {
        if quote {
            s.push(c);
            if c == '"' && !escape {
                quote = false;
            }
            escape = c == '\\' && !escape;
            continue;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        match c {
            '"' => {
                quote = true;
                s.push(c)
            }
            '[' | '{' => {
                s.push(c);
                depth += 1;
                while chars.peek().is_some_and(char::is_ascii_whitespace) {
                    chars.next();
                }
                if !matches!(chars.peek(), Some(']' | '}')) {
                    newline(&mut s, depth)
                }
            }
            ']' | '}' => {
                depth -= 1;
                if !matches!(prev, Some('[' | '{')) {
                    newline(&mut s, depth)
                }
                s.push(c);
            }
            ',' => {
                s.push(',');
                newline(&mut s, depth)
            }
            ':' => s.push_str(": "),
            _ => s.push(c),
        }
        prev = Some(c);
        ensure!(s.len() <= 4 << 20, "Formatted text too large");
    }
    serde_json::from_str::<serde::de::IgnoredAny>(&s)?;
    Ok(s)
}

fn format_text(ext: &str, input: &str, nl: &str) -> Result<String> {
    let formatted = match ext {
        "json" => pretty_json(input)?,
        "rs" | "rust" | "py" | "python" | "c" | "cc" | "cpp" | "cxx" | "hpp" | "h" | "sh"
        | "bash" => {
            let (name, args): (&str, &[&str]) = match ext {
                "rs" | "rust" => ("rustfmt", &["--emit", "stdout", "--edition", "2024"]),
                "py" | "python" => ("ruff", &["format", "--isolated", "-"]),
                "sh" | "bash" => ("shfmt", &["-i", "4"]),
                _ => ("clang-format", &["--style=LLVM"]),
            };
            let mut cmd = Command::new(executable(name)?);
            cmd.args(args);
            let out = run_tool(cmd, Some(input.as_bytes()), 4 << 20, &Cancel::default())?;
            let formatted = String::from_utf8(out)?;
            ensure!(
                !formatted.contains('\0') && !formatted.trim().is_empty(),
                "Invalid formatter output"
            );
            formatted
        }
        _ => anyhow::bail!("No formatter for this file type"),
    };
    let mut s = formatted
        .trim_end_matches(['\r', '\n'])
        .replace("\r\n", "\n");
    if nl == "\r\n" {
        s = s.replace('\n', nl)
    }
    if input.ends_with('\n') {
        s.push_str(nl)
    }
    Ok(s)
}

impl Violet {
    pub(super) fn format_selection(&mut self) {
        if !self.writable() || self.pane().mode != Mode::Source || self.pane().sel.len() != 1 {
            self.message = "Use a single source selection".into();
            return;
        }
        let mut range = self.pane().sel[0].range();
        let file = self.current();
        if range.is_empty() {
            range = 0..file.buffer.text().len_bytes()
        }
        if range.len() > 1 << 20 {
            self.message = "Select up to 1 MiB".into();
            return;
        }
        let path = self.pane().path.clone();
        let version = file.version();
        let nl = file.buffer.newline();
        let text = file.buffer.text().clone();
        if !self.jobs.submit(false, move |tx| {
            let input = text.byte_slice(range.clone()).to_string();
            let result = format_text(&extension(&path), &input, nl).map_err(|e| e.to_string());
            let _ = tx.send_blocking(Event::Formatted(ResultText {
                path,
                version,
                range,
                result,
            }));
        }) {
            self.message = "File queue busy".into()
        }
    }
    pub(super) fn formatted(&mut self, answer: ResultText, cx: &mut Context<Self>) {
        if !self.writable()
            || self.pane().path != answer.path
            || self.current().version() != answer.version
            || self.pane().mode != Mode::Source
            || self.dialog.is_some()
            || self.palette.is_some()
            || self.ime.is_some()
        {
            self.message = "Document changed".into();
            return;
        }
        let output = match answer.result {
            Ok(text) => text,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        if self
            .current()
            .buffer
            .text()
            .byte_slice(answer.range.clone())
            == output.as_str()
        {
            return;
        }
        let p = &mut self.panes[self.active];
        let b = &mut self.docs.get_mut(&answer.path).unwrap().buffer;
        if let Ok(changes) = b.apply(
            &mut p.sel,
            violet_core::Transaction {
                base_revision: answer.version.revision,
                edits: vec![violet_core::Edit {
                    range: answer.range,
                    replacement: &output,
                }],
            },
        ) {
            self.after_edit(changes, cx)
        }
    }
}

#[test]
fn json_keeps_duplicate_keys_escapes_and_numbers() {
    let raw = r#"{"z":1.00,"z":[true,{},[],{"s":"a,\"b"}]}"#;
    let s = format_text("json", raw, "\r\n").unwrap();
    assert!(s.contains("1.00,\r\n  \"z\""));
    assert!(s.contains(r#""a,\"b""#));
    assert!(!s.ends_with('\n'));
    assert!(pretty_json("{").is_err());
}
