//! Lightweight buffer-local code actions. No workspace index or language server.
use super::*;
use commands::{Choice, Kind};
use violet_document::{
    code::{self, Language, LineAction},
    data::Format,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Completion {
    revision: u64,
    generation: u64,
    start: usize,
    caret: usize,
    end: usize,
}

impl FileDoc {
    pub(super) fn language(&self) -> Option<Language> {
        Some(match &self.analysis {
            Analysis::Code(ext) => Language::for_extension(ext)?,
            Analysis::Data(template) => match template.format {
                Format::Json | Format::JsonLines => Language::Json,
                Format::JsonComments => Language::JsonComments,
                Format::Toml => Language::Toml,
                Format::Yaml => Language::Yaml,
                _ => return None,
            },
            _ => return None,
        })
    }
    pub(super) fn parsed_source(&self) -> bool {
        matches!(self.parse, ParseState::Ready) && self.can_parse()
    }
}

impl Violet {
    fn code_language(&self) -> Option<Language> {
        if self.palette.is_some()
            || self.ime.is_some()
            || !self.writable()
            || self.pane().mode != Mode::Source
        {
            return None;
        }
        self.current().language()
    }

    fn code_buffers(&mut self) -> (&mut Buffer, &mut Vec<Selection>) {
        let p = &mut self.panes[self.active];
        (&mut self.docs.get_mut(&p.path).unwrap().buffer, &mut p.sel)
    }

    pub(super) fn pair_typed(&mut self, s: &str, cx: &mut Context<Self>) -> bool {
        if s.len() != 1
            || !b"()[]{}".contains(&s.as_bytes()[0])
            || self.config.auto_pairs == Some(false)
            || self.code_language().is_none()
        {
            return false;
        }
        let (buf, sel) = self.code_buffers();
        let Some(changes) = code::pair(buf, sel, s.as_bytes()[0]) else {
            return false;
        };
        self.pane_mut().view.follow = true;
        self.after_edit(changes, cx);
        cx.notify();
        true
    }

    pub(super) fn code_key(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        let Some(lang) = self.code_language() else {
            return false;
        };
        let auto_pairs = self.config.auto_pairs != Some(false);
        let (buf, sel) = self.code_buffers();
        let changes = match key {
            "backspace" if auto_pairs => code::erase_pair(buf, sel),
            "enter" => lang.enter(buf, sel),
            "tab" if !shift && sel.iter().all(|s| s.range().is_empty()) => {
                let indent = lang.indent(buf.text(), sel[0].head);
                Some(buf.replace(sel, indent))
            }
            "tab" | "comment" => {
                let action = if key == "comment" {
                    LineAction::Comment
                } else if shift {
                    LineAction::Outdent
                } else {
                    LineAction::Indent
                };
                match lang.lines(buf, sel, action) {
                    Ok(changes) => Some(changes),
                    Err(e) => {
                        self.message = e.into();
                        return true;
                    }
                }
            }
            _ => None,
        };
        let Some(changes) = changes else { return false };
        self.after_edit(changes, cx);
        true
    }

    pub(super) fn code_action(&mut self, id: &str, cx: &mut Context<Self>) {
        let file = self.current();
        let text = file.buffer.text();
        let at = self.pane().cursor();
        let parsed = file.parsed_source();
        let lang = file.language();
        match id {
            "symbols" if parsed => self.palette(Kind::Symbols, cx),
            "definition" if parsed && lang.is_some() => {
                let symbol = text.byte_slice(code::identifier_at(text, at));
                let line = text.byte_to_line(at);
                let best = file
                    .doc
                    .outline
                    .iter()
                    .filter(|(_, name)| symbol == name.as_str())
                    .min_by_key(|(n, _)| (n.abs_diff(line), *n > line))
                    .map(|(n, _)| *n + 1);
                if let Some(n) = best {
                    self.switch(self.pane().path.clone(), Some(n), false, true)
                } else {
                    self.message = "No matching declaration in this file".into()
                }
            }
            "syntax" if parsed => {
                if let Some(byte) = file.doc.syntax_problem() {
                    let n = text.byte_to_line(byte);
                    self.switch(self.pane().path.clone(), Some(n + 1), false, true);
                    self.pane_mut().sel = vec![Selection::at(byte)];
                    self.pane_mut().view.follow = true;
                } else {
                    self.message = "No syntax issue reported".into()
                }
            }
            "bracket" if self.pane().mode == Mode::Source => {
                if let Some([a, b]) = violet_core::bracket_pair(text, at) {
                    let pos = if at == a || (at != b && at == a + 1) {
                        b
                    } else {
                        a
                    };
                    let p = self.pane_mut();
                    p.sel = vec![Selection::at(pos)];
                    p.view.follow = true;
                }
            }
            "complete" if self.code_language().is_some() && self.pane().sel.len() == 1 => {
                let range = code::identifier_at(text, at);
                let target = Completion {
                    start: range.start,
                    end: range.end,
                    caret: at,
                    generation: file.generation,
                    revision: file.buffer.revision(),
                };
                self.palette(Kind::Complete(target), cx);
            }
            "comment" => {
                self.code_key("comment", false, cx);
            }
            _ => self.message = "Unavailable in this view".into(),
        }
    }

    pub(super) fn apply_completion(
        &mut self,
        target: Completion,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.dismiss();
        if self.code_language().is_none()
            || self.current().generation != target.generation
            || self.current().buffer.revision() != target.revision
            || self.pane().cursor() != target.caret
        {
            self.message = "Document changed".into();
        } else {
            let (buf, sel) = self.code_buffers();
            let tx = violet_core::Transaction {
                base_revision: target.revision,
                edits: vec![violet_core::Edit {
                    range: target.start..target.end,
                    replacement: &value,
                }],
            };
            if let Ok(changes) = buf.apply(sel, tx) {
                self.after_edit(changes, cx);
            }
        }
        cx.notify()
    }
}

impl Completion {
    pub(super) fn prefix(self, file: &FileDoc) -> String {
        file.buffer
            .text()
            .byte_slice(self.start..self.caret)
            .to_string()
    }
}

pub(super) fn choices(file: &FileDoc, path: &Path, kind: Kind, q: &str) -> Vec<Choice> {
    let hit = |name: String, line| {
        Choice::Open(Hit {
            path: path.to_owned(),
            line,
            label: name,
            score: 0,
        })
    };
    if !file.parsed_source() && kind == Kind::Symbols {
        return vec![];
    }
    let symbols = file.doc.outline.as_slice();
    if let Kind::Complete(target) = kind {
        if file.generation != target.generation || file.buffer.revision() != target.revision {
            return vec![];
        }
        return code::completions(file.buffer.text(), target.caret, q, symbols)
            .into_iter()
            .map(|s| hit(s, 0))
            .collect();
    }
    let q = q.to_lowercase();
    symbols
        .iter()
        .filter(|(_, name)| q.is_empty() || name.to_lowercase().contains(&q))
        .take(4096)
        .map(|(line, name)| hit(name.clone(), line + 1))
        .collect()
}
