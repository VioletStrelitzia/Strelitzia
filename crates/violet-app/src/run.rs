//! Explicit, local single-file runs. No commands are discovered in a project.
mod process;
#[cfg(test)]
mod tests;
use super::*;
use process::{Notice, Process, Source};
use violet_modules::{
    Status,
    runners::{self, Runner},
};
use ws::review::Version;

pub(crate) const INPUT_LIMIT: usize = process::INPUT_BYTES;
const MAX_LINES: usize = 4096;
const LINE_BYTES: usize = 4096;

#[derive(Default)]
pub(super) struct Output {
    pub lines: Vec<(bool, String)>,
    pending: [Vec<u8>; 2],
    last: Option<bool>,
    pub clipped: bool,
}

impl Output {
    fn append(&mut self, error: bool, data: &[u8], flush: bool) {
        let mut pending = std::mem::take(&mut self.pending[error as usize]);
        if !pending.is_empty() {
            pending.extend_from_slice(data);
        }
        let input = if pending.is_empty() { data } else { &pending };
        let mut len = input.len();
        if !flush {
            // Leave a partial UTF-8 scalar for the next chunk from this pipe.
            let tail = &input[len.saturating_sub(4)..];
            if let Some(n) = tail.iter().rposition(|b| b & 0xc0 != 0x80)
                && let Err(e) = std::str::from_utf8(&tail[n..])
                && e.error_len().is_none()
            {
                self.pending[error as usize].extend_from_slice(&tail[n..]);
                len -= tail.len() - n;
            }
        }
        for c in String::from_utf8_lossy(&input[..len]).chars() {
            if self.clipped {
                break;
            }
            if c == '\r' {
                continue;
            }
            if self.last != Some(error)
                || self.lines.last().is_some_and(|s| s.1.len() >= LINE_BYTES)
            {
                if self.lines.len() >= MAX_LINES {
                    self.clipped = true;
                    break;
                }
                self.lines.push((error, String::new()));
                self.last = Some(error);
            }
            if c == '\n' {
                self.last = None;
            } else {
                self.lines
                    .last_mut()
                    .unwrap()
                    .1
                    .push(if c.is_control() && c != '\t' {
                        '�'
                    } else {
                        c
                    });
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Check {
    pub path: PathBuf,
    pub version: Version,
    pub module: violet_modules::Kind,
    pub tool: Option<PathBuf>,
    pub install: bool,
    pub snapshot: bool,
}

pub(super) struct Console {
    pub check: Check,
    pub source_name: String,
    pub started: bool,
    pub title: String,
    pub command: String,
    pub expanded: bool,
    pub output: Output,
    pub scroll: UniformListScrollHandle,
    pub stage: &'static str,
    pub failed: bool,
    pub exit: Option<i32>,
    process: Option<Process>,
}

/// Accept a line number only. A child cannot choose what path we open or
/// provide a command. Resolve the line against the original buffer/version.
fn source_line(text: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let (prefix, suffix) = text.rsplit_once(name)?;
    if !prefix.is_empty() && !prefix.ends_with(['/', '\\', '"', ' ', '(']) {
        return None;
    }
    let tail = suffix
        .strip_prefix("\", line ")
        .or_else(|| suffix.strip_prefix(": line "))
        .or_else(|| suffix.strip_prefix(':'))?;
    let n = tail.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=9).contains(&n)
        || !matches!(
            tail.as_bytes().get(n),
            None | Some(b':' | b',' | b')' | b' ')
        )
    {
        return None;
    }
    tail[..n].parse().ok().filter(|n| *n > 0)
}

impl Console {
    pub fn diagnostic(&self, text: &str) -> Option<usize> {
        source_line(text, &self.source_name)
    }
    fn receive(&mut self, message: Notice, zh: bool) {
        match message {
            Notice::Compiling | Notice::Executing => {
                self.started = true;
                self.stage = if matches!(message, Notice::Compiling) {
                    "Compiling…"
                } else {
                    "Running"
                };
            }
            Notice::Output(parts) => {
                self.output.append(false, &parts[0], false);
                self.output.append(true, &parts[1], false);
            }
            Notice::End(result) => {
                self.process = None;
                self.output.append(false, &[], true);
                self.output.append(true, &[], true);
                self.failed =
                    !matches!(result, Ok(Some(0))) && !matches!(&result, Err(e) if e == "Stopped");
                match result {
                    Ok(Some(code)) => {
                        self.exit = Some(code);
                        self.stage = "Exit code";
                    }
                    Ok(None) => self.stage = "Process terminated",
                    Err(msg) => {
                        self.stage = if msg == "Stopped" {
                            "Stopped"
                        } else {
                            "Run failed"
                        };
                        if msg != "Stopped" {
                            self.output.last = None;
                            let note = if zh { language::chinese(&msg) } else { &msg };
                            self.output.append(true, note.as_bytes(), true);
                        }
                    }
                }
            }
        }
        if let Some(index) = self.output.lines.len().checked_sub(1) {
            self.scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Bottom);
        }
    }
    pub fn running(&self) -> bool {
        self.process.is_some()
    }
    pub fn accepts_input(&self) -> bool {
        self.stage == "Running" && self.process.as_ref().is_some_and(|p| p.input.is_some())
    }
}

impl Violet {
    pub(super) fn runner(&self) -> Option<&'static Runner> {
        let path = &self.panes.get(self.active)?.path;
        let doc = self.docs.get(path)?;
        let example = untitled(path) && doc.suggestion.is_some();
        if (!path.is_absolute() && !example)
            || ws::remote(path)
            || doc.pages.is_some()
            || doc.log.is_some()
            || doc.comparison.is_some()
            || doc.readonly
            || doc.buffer.text().len_bytes() > 8 << 20
        {
            return None;
        }
        let ext = path.extension()?.to_str()?;
        if ext == "C" {
            return runners::for_extension("cpp");
        }
        if ext.bytes().any(|c| c.is_ascii_uppercase()) {
            return runners::for_extension(&ext.to_ascii_lowercase());
        }
        runners::for_extension(ext)
    }
    pub(super) fn running(&self) -> bool {
        self.console.as_deref().is_some_and(Console::running)
    }
    pub(super) fn offer_run(&mut self) {
        if self.running() {
            self.console.as_mut().unwrap().expanded = true;
            return;
        }
        let Some(runner) = self.runner() else {
            self.message = "Choose a local source file up to 8 MiB".into();
            return;
        };
        let doc = self.current();
        if doc.conflict || doc.unknown.is_some() || doc.save.is_some() {
            self.message = "Finish saving or resolve conflicts first".into();
            return;
        }
        let path = self.pane().path.clone();
        let version = doc.version();
        let snapshot = doc.unsaved() || untitled(&path);
        if !self.jobs.submit(true, move |tx| {
            let check = Check {
                path,
                version,
                module: runner.kind,
                install: violet_modules::status(runner.kind) != Status::Installed,
                snapshot,
                tool: modules::tool(runner),
            };
            let _ = tx.send_blocking(Event::RunCheck(Box::new(check)));
        }) {
            self.message = "File queue busy".into()
        }
    }

    pub(crate) fn confirm_run(&mut self, check: Check) {
        if self.dialog.is_none()
            && self.ime.is_none()
            && self.palette.is_none()
            && self.settings.row.is_none()
            && self.remote.attempt.is_none()
            && !self.running()
            && self.same_run(&check)
        {
            self.open_dialog(Dialog::Run(Box::new(check)));
        }
    }

    pub(crate) fn run_line(&mut self, line: usize) {
        let Some(console) = &self.console else { return };
        let run = &console.check;
        if !self
            .docs
            .get(&run.path)
            .is_some_and(|d| d.version() == run.version && line <= d.buffer.text().len_lines())
        {
            self.message = "Document changed. Run again.".into();
            return;
        }
        self.open_at(run.path.clone(), Some(line).into(), false, false);
    }

    pub(crate) fn same_run(&self, check: &Check) -> bool {
        self.runner().is_some_and(|r| r.kind == check.module)
            && self.pane().path == check.path
            && self.current().version() == check.version
            && (self.current().unsaved() || untitled(&check.path)) == check.snapshot
    }

    pub(crate) fn start_run(&mut self, mut check: Check, cx: &mut Context<Self>) {
        let Some(runner) = self.runner() else { return };
        let Some(tool) = check.tool.clone() else {
            return;
        };
        let doc = self.current();
        if self.running()
            || !self.same_run(&check)
            || doc.conflict
            || doc.unknown.is_some()
            || doc.save.is_some()
        {
            self.message = "Document changed. Run again.".into();
            return;
        }
        let path = check.path.clone();
        let install = std::mem::take(&mut check.install);
        let snapshot = (doc.unsaved() || untitled(&path)).then(|| doc.buffer.text().clone());
        let title = format!("{}   ·   {}", runner.label, self.tab_title(&path));
        let path = if untitled(&path) {
            PathBuf::from(doc.suggestion.unwrap())
        } else {
            path
        };
        let command = format!("{}   ·   {}", runner.tools, ws::display_path(&path));
        let source_name = filename(&path);
        let source = Source {
            path,
            tool,
            snapshot,
            runner,
            hash: doc.hash,
            install,
        };
        let process = match Process::start(source) {
            Ok(p) => p,
            Err(e) => {
                self.message = e.to_string();
                return;
            }
        };
        let rx = process.events.clone();
        self.preview = None;
        self.console = Some(Box::new(Console {
            check,
            source_name,
            started: false,
            title,
            command,
            expanded: true,
            scroll: Default::default(),
            output: Default::default(),
            stage: "Starting…",
            exit: None,
            failed: false,
            process: Some(process),
        }));
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let finished = matches!(event, Notice::End(_));
                if this
                    .update(cx, |app, cx| {
                        let zh = app.chinese();
                        if app.docks.side == Side::Modules
                            && app.docks.open
                            && (finished || matches!(event, Notice::Executing | Notice::Compiling))
                        {
                            app.scan_tools();
                        }
                        if let Some(console) = &mut app.console {
                            console.receive(event, zh);
                            if finished
                                && app
                                    .palette
                                    .as_ref()
                                    .is_some_and(|p| p.kind == commands::Kind::RunInput)
                            {
                                if app.ime.is_none()
                                    && app.palette.as_ref().unwrap().fields[0].text().len_bytes()
                                        == 0
                                {
                                    app.dismiss();
                                } else if let Some(p) = &mut app.palette {
                                    p.note = "Program ended · Esc to close".into();
                                }
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                    || finished
                {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn console_command(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(c) = &mut self.console else { return };
        match id {
            "rerun" if !c.running() && c.started => {
                let check = c.check.clone();
                self.start_run(check, cx);
            }
            "stop-run" => {
                if let Some(p) = &mut c.process {
                    p.stop();
                    c.stage = "Stopping…";
                }
            }
            "run-input" if c.accepts_input() => {
                c.expanded = true;
                self.palette(commands::Kind::RunInput, cx)
            }
            "run-eof" => {
                if let Some(p) = &mut c.process {
                    p.input.take();
                }
            }
            "run-copy" => {
                let mut text = String::new();
                for (_, line) in &c.output.lines {
                    text.push_str(line);
                    text.push('\n');
                }
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                self.message = "Output copied".into();
            }
            "run-clear" => c.output = Default::default(),
            "run-output" => c.expanded ^= true,
            "run-close" if !c.running() => self.console = None,
            _ => {}
        }
    }
    pub(super) fn send_input(&mut self, line: String) {
        if line.len() <= process::INPUT_BYTES
            && self
                .console
                .as_mut()
                .and_then(|c| c.process.as_ref())
                .and_then(|p| p.input.as_ref())
                .is_some_and(|s| s.try_send(line).is_ok())
        {
            if let Some(p) = &mut self.palette {
                p.fields[0] = Buffer::new(Rope::new());
                p.sel[0] = Selection::at(0);
                p.note.clear();
            }
        } else if let Some(p) = &mut self.palette {
            p.note = "Cannot send input. Check the running program and line length.".into();
        }
    }
}
